use std::thread;
use std::time::Duration;
use crate::terminal::{BaudRate, ReadableTerminal, WriteableTerminal};
use crate::Error;
use teletel_protocol::codes::*;

macro_rules! count_args {
    ($item:pat) => { 1 };
    ($item:pat, $($rest:pat),*) => {
        1 + count_args!($($rest),*)
    }
}

macro_rules! expect_sequence {
    ($self:ident, [$($item:pat),+ $(,)?]) => {
        expect_sequence!($self, [$($item),+] => Ok(()))
    };
    ($self:ident, [$($item:pat),+ $(,)?] $(if $guard:expr)? => $then:expr) => {{
        let mut buffer = vec![0; count_args!($($item),+)];
        $self.read_exact(&mut buffer)?;

        match buffer.as_slice() {
            [$($item),+] $(if $guard)? => $then,
            _ => Err(Error::UnexpectedSequence(buffer))
        }
    }};
}

pub enum PageMode {
    Page,
    Scroll,
}

/// The modules a Minitel is made of. Each one has a sender and a receiver code
/// used by the routing commands.
///
/// Documented on page 134.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum Module {
    Screen,
    Keyboard,
    Modem,
    Socket,
    /// Only present on the Minitel models with a built-in phone dialer
    Phone,
}

impl Module {
    pub fn sender(&self) -> u8 {
        match self {
            Module::Screen => module::SCREEN_SENDER,
            Module::Keyboard => module::KEYBOARD_SENDER,
            Module::Modem => module::MODEM_SENDER,
            Module::Socket => module::SOCKET_SENDER,
            Module::Phone => module::PHONE_SENDER,
        }
    }

    pub fn receiver(&self) -> u8 {
        match self {
            Module::Screen => module::SCREEN_RECEIVER,
            Module::Keyboard => module::KEYBOARD_RECEIVER,
            Module::Modem => module::MODEM_RECEIVER,
            Module::Socket => module::SOCKET_RECEIVER,
            Module::Phone => module::PHONE_RECEIVER,
        }
    }
}

/// Working modes of the modules, switched on and off with
/// [`ProtocolExtension::set_working_mode`].
///
/// Documented on page 143.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum WorkingMode {
    /// Scrolling mode, called "rouleau" by the Minitel. Switching it off goes
    /// back to page mode.
    Scroll,
    /// Error correction procedure, which only concerns the link between the
    /// videotex network and the terminal
    ErrorCorrection,
    /// Lowercase keyboard, uppercase when off
    Lowercase,
}

impl WorkingMode {
    fn code(&self) -> u8 {
        match self {
            WorkingMode::Scroll => SCROLL,
            WorkingMode::ErrorCorrection => PROCEDURE,
            WorkingMode::Lowercase => LOWERCASE,
        }
    }
}

/// State of the working modes of the modules, as reported by the Minitel.
///
/// Documented on page 143.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub struct FunctionalStatus {
    pub lowercase: bool,
    pub error_correction: bool,
    pub scroll: bool,
    pub eighty_columns: bool,
}

impl From<u8> for FunctionalStatus {
    fn from(status: u8) -> Self {
        Self {
            lowercase: status & STATUS_LOWERCASE != 0,
            error_correction: status & STATUS_PCE != 0,
            scroll: status & STATUS_SCROLL != 0,
            eighty_columns: status & STATUS_EIGHTY_COLUMNS != 0,
        }
    }
}

/// Working modes of the keyboard, switched on and off with
/// [`ProtocolExtension::set_keyboard_mode`].
///
/// Documented on pages 110, 111 and 141.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum KeyboardMode {
    /// Extended keyboard: cursor and editing keys, C0 codes through the "Ctrl"
    /// and "Esc" keys and automatic key repetition become available. The cursor
    /// keys then send CSI sequences.
    Extended,
    /// Makes the cursor keys send the BS, HT, LF and VT codes instead of CSI
    /// sequences. The keyboard must be extended first.
    CursorKeysC0,
}

impl KeyboardMode {
    fn code(&self) -> u8 {
        match self {
            KeyboardMode::Extended => ETEN,
            KeyboardMode::CursorKeysC0 => C0,
        }
    }
}

/// State of the keyboard working modes, as reported by the Minitel.
///
/// Documented on page 142.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub struct KeyboardStatus {
    pub extended: bool,
    pub cursor_keys_c0: bool,
}

impl From<u8> for KeyboardStatus {
    fn from(status: u8) -> Self {
        Self {
            extended: status & 0b0000_0001 != 0,
            cursor_keys_c0: status & 0b0000_0100 != 0,
        }
    }
}

/// Physical state of the terminal at the exact moment of the request.
///
/// Documented on page 146.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub struct TerminalStatus {
    /// State of the PT wire of the socket, set when the Minitel network is active
    pub socket_active: bool,
    /// Carrier detection, set when connected
    pub carrier_detected: bool,
    /// Set when the modem runs at 1200 bauds from the network to the terminal
    pub modem_speed_1200: bool,
    /// Set when the terminal is in the opposite state at connection time
    pub opposite_mode: bool,
}

impl From<u8> for TerminalStatus {
    fn from(status: u8) -> Self {
        Self {
            socket_active: status & 0b0000_0001 != 0,
            carrier_detected: status & 0b0000_0010 != 0,
            modem_speed_1200: status & 0b0000_0100 != 0,
            opposite_mode: status & 0b0000_1000 != 0,
        }
    }
}

/// Identification of the Minitel, read from the ROM block of its microprocessor.
///
/// Documented on page 138.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub struct Identification {
    pub manufacturer: u8,
    pub model: u8,
    pub software_version: u8,
}

/// Character set a screen copy is encoded in.
///
/// Documented on page 142.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum CopyCharacterSet {
    French,
    American,
}

/// The standards and modes a Minitel can switch to.
///
/// Documented on page 144.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum Standard {
    /// Télétel, Videotex mode: 40 columns, the default
    Videotex,
    /// Télétel, mixed mode: 80 columns and an extended keyboard. This mode does
    /// not exist on the Minitel 1B (p143), so it is not available with the
    /// `minitel1b` feature.
    #[cfg(not(feature = "minitel1b"))]
    Mixed,
    /// Téléinformatique, the ASCII terminal standard
    Teleinformatique,
}

pub trait SpeedAwareTerminal {
    fn match_connector_speed(&mut self) -> Result<(), Error>;
    fn set_connector_speed(&mut self, baud_rate: BaudRate) -> Result<(), Error>;
}

pub trait ProtocolExtension: ReadableTerminal + WriteableTerminal {
    fn reset(&mut self) -> Result<(), Error> {
        //p145
        self.discard()?;
        self.write(&[ESC, PRO1, RESET])?;
        self.flush()?;

        //p143
        thread::sleep(Duration::from_millis(500));

        expect_sequence!(self, [SEP, 0x5E])
    }

    #[cfg(feature = "minitel2")]
    fn sleep(&mut self) -> Result<(), Error> {
        self.discard()?;
        self.write(&[ESC, PRO3, START, SCREEN, 0x41])?;
        self.flush()?;

        expect_sequence!(self, [SEP, 0x72])
    }

    #[cfg(feature = "minitel2")]
    fn wake(&mut self) -> Result<(), Error> {
        self.discard()?;
        self.write(&[ESC, PRO3, STOP, SCREEN, 0x41])?;
        self.flush()?;

        expect_sequence!(self, [SEP, 0x72])
    }

    fn get_connector_speed(&mut self) -> Result<BaudRate, Error> {
        self.discard()?;
        self.write(&[ESC, PRO1, REQ_SPEED])?;
        self.flush()?;

        expect_sequence!(self, [ESC, PRO2, RESP_SPEED, speed] => {
            BaudRate::try_from(*speed)
        })
    }

    fn set_page_mode(&mut self, mode: PageMode) -> Result<(), Error> {
        let enabled = matches!(mode, PageMode::Scroll);
        let status = self.set_working_mode(WorkingMode::Scroll, enabled)?;

        if status.scroll == enabled {
            Ok(())
        } else {
            Err(Error::UnexpectedSequence(vec![STATE_RESPONSE]))
        }
    }

    /// Switches a working mode of the modules on or off and returns the state
    /// of every working mode as the Minitel reports it.
    ///
    /// Documented on page 143.
    fn set_working_mode(
        &mut self,
        mode: WorkingMode,
        enabled: bool,
    ) -> Result<FunctionalStatus, Error> {
        self.discard()?;
        self.write(&[
            ESC,
            PRO2,
            if enabled { START } else { STOP },
            mode.code(),
        ])?;
        self.flush()?;

        self.read_functional_status()
    }

    /// Asks the Minitel for the state of the working modes of its modules.
    ///
    /// Documented on page 143.
    fn functional_status(&mut self) -> Result<FunctionalStatus, Error> {
        self.discard()?;
        self.write(&[ESC, PRO1, STATE_REQUEST])?;
        self.flush()?;

        self.read_functional_status()
    }

    fn read_functional_status(&mut self) -> Result<FunctionalStatus, Error> {
        expect_sequence!(self, [ESC, PRO2, STATE_RESPONSE, status] => {
            Ok(FunctionalStatus::from(*status))
        })
    }

    /// Switches a keyboard working mode on or off and returns the state of the
    /// keyboard as the Minitel reports it.
    ///
    /// Documented on pages 141 and 142.
    fn set_keyboard_mode(
        &mut self,
        mode: KeyboardMode,
        enabled: bool,
    ) -> Result<KeyboardStatus, Error> {
        self.discard()?;
        self.write(&[
            ESC,
            PRO3,
            if enabled { START } else { STOP },
            module::KEYBOARD_RECEIVER,
            mode.code(),
        ])?;
        self.flush()?;

        self.read_keyboard_status()
    }

    /// Asks the Minitel for the working modes of its keyboard.
    ///
    /// Documented on page 142.
    fn keyboard_status(&mut self) -> Result<KeyboardStatus, Error> {
        self.discard()?;
        self.write(&[ESC, PRO2, STATE_REQUEST, module::KEYBOARD_RECEIVER])?;
        self.flush()?;

        self.read_keyboard_status()
    }

    fn read_keyboard_status(&mut self) -> Result<KeyboardStatus, Error> {
        expect_sequence!(
            self,
            [ESC, PRO3, STATE_RESPONSE, receiver, status] if *receiver == module::KEYBOARD_RECEIVER => {
                Ok(KeyboardStatus::from(*status))
            }
        )
    }

    /// Asks the Minitel for its physical state.
    ///
    /// Documented on page 146.
    fn terminal_status(&mut self) -> Result<TerminalStatus, Error> {
        self.discard()?;
        self.write(&[ESC, PRO1, REQ_STATUS_TERMINAL])?;
        self.flush()?;

        expect_sequence!(self, [ESC, PRO2, RESP_STATUS_TERMINAL, status] => {
            Ok(TerminalStatus::from(*status))
        })
    }

    /// Reads the identification data held in the ROM block of the Minitel.
    ///
    /// Documented on page 138.
    fn identification(&mut self) -> Result<Identification, Error> {
        self.discard()?;
        self.write(&[ESC, PRO1, ENQROM])?;
        self.flush()?;

        expect_sequence!(self, [SOH, manufacturer, model, version, EOT] => {
            Ok(Identification {
                manufacturer: *manufacturer,
                model: *model,
                software_version: *version,
            })
        })
    }

    /// Connects or disconnects the modem, the same way the "Connexion/Fin" key
    /// does. The command has no effect if the terminal already is in the
    /// requested state.
    ///
    /// Documented on page 139.
    fn set_connected(&mut self, connected: bool) -> Result<(), Error> {
        self.write(&[ESC, PRO1, if connected { CONNECT } else { DISCONNECT }])?;
        self.flush()
    }

    /// Connects a sender module to a receiver module, or cuts an existing link
    /// between them.
    ///
    /// Documented on pages 135 and 136.
    fn set_routing(&mut self, from: Module, to: Module, enabled: bool) -> Result<(), Error> {
        self.write(&[
            ESC,
            PRO3,
            if enabled { ROUTING_ON } else { ROUTING_OFF },
            to.receiver(),
            from.sender(),
        ])?;
        self.flush()
    }

    /// Asks the Minitel to copy its screen towards a printer connected to the
    /// socket, encoding the characters in the given set.
    ///
    /// Documented on page 142.
    fn screen_copy(&mut self, character_set: CopyCharacterSet) -> Result<(), Error> {
        self.write(&[
            ESC,
            PRO2,
            COPY,
            match character_set {
                CopyCharacterSet::French => COPY_FRENCH,
                CopyCharacterSet::American => COPY_AMERICAN,
            },
        ])?;
        self.flush()
    }

    /// Switches the terminal to another standard or mode. Going back to
    /// Télétel from Téléinformatique is not a Protocole command since the
    /// Protocole is blocked in that standard, it is the CSI sequence
    /// `CSI 3/F 7/B` instead.
    ///
    /// Documented on page 144.
    fn set_standard(&mut self, standard: Standard) -> Result<(), Error> {
        match standard {
            #[cfg(not(feature = "minitel1b"))]
            Standard::Mixed => {
                self.write(&[ESC, PRO2, MIXTE1[0], MIXTE1[1]])?;
                self.flush()?;
                expect_sequence!(self, [SEP, 0x70])
            }
            Standard::Videotex => {
                self.write(&[ESC, PRO2, MIXTE2[0], MIXTE2[1]])?;
                self.flush()?;
                expect_sequence!(self, [SEP, 0x71])
            }
            Standard::Teleinformatique => {
                self.write(&[ESC, PRO2, TELINFO[0], TELINFO[1]])?;
                self.flush()?;
                //the transition blocks the Protocole so the acknowledgement is
                //a CSI sequence instead of a Protocole one
                expect_sequence!(self, [ESC, CSI, 0x3F, 0x7A])
            }
        }
    }

    /// Leaves the Téléinformatique standard and goes back to Télétel. The
    /// Protocole is blocked in that standard so the command is a CSI sequence.
    ///
    /// Documented on pages 144 and 146.
    fn leave_teleinformatique(&mut self) -> Result<(), Error> {
        self.discard()?;
        self.write(&[ESC, CSI, 0x3F, 0x7B])?;
        self.flush()?;

        expect_sequence!(self, [SEP, 0x5E])
    }
}

impl<T: ReadableTerminal + WriteableTerminal> ProtocolExtension for T {}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::ToTerminal;
    use std::cmp;

    /// Terminal double replaying a canned answer and recording what was written
    struct MockTerminal {
        written: Vec<u8>,
        answer: Vec<u8>,
    }

    impl MockTerminal {
        fn new(answer: Vec<u8>) -> Self {
            Self {
                written: Vec::new(),
                answer,
            }
        }
    }

    impl WriteableTerminal for MockTerminal {
        fn write(&mut self, data: &[u8]) -> Result<(), Error> {
            self.written.extend_from_slice(data);
            Ok(())
        }

        fn flush(&mut self) -> Result<(), Error> {
            Ok(())
        }
    }

    impl ReadableTerminal for MockTerminal {
        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
            //the Minitel only answers once the command has been sent, which also
            //makes the discard calls preceding each command a no-op
            if self.written.is_empty() {
                return Ok(0);
            }

            let count = cmp::min(buffer.len(), self.answer.len());
            let read = self.answer.drain(..count).collect::<Vec<u8>>();
            buffer[..count].copy_from_slice(&read);

            Ok(count)
        }
    }

    #[test]
    fn test_set_working_mode() {
        //PRO2 START ROULEAU, acknowledged by PRO2 REP STATUS FONCTIONNEMENT (p143)
        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x73, 0b0000_0010]);
        let status = term.set_working_mode(WorkingMode::Scroll, true).unwrap();

        assert_eq!(term.written, [0x1B, 0x3A, 0x69, 0x43]);
        assert!(status.scroll);
        assert!(!status.lowercase);
        assert!(!status.error_correction);
        assert!(!status.eighty_columns);

        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x73, 0b0000_1000]);
        let status = term
            .set_working_mode(WorkingMode::Lowercase, true)
            .unwrap();

        assert_eq!(term.written, [0x1B, 0x3A, 0x69, 0x45]);
        assert!(status.lowercase);
        assert!(!status.scroll);

        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x73, 0x00]);
        term.set_working_mode(WorkingMode::ErrorCorrection, false)
            .unwrap();

        assert_eq!(term.written, [0x1B, 0x3A, 0x6A, 0x44]);
    }

    #[test]
    fn test_page_mode_uses_the_scroll_working_mode() {
        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x73, 0x00]);
        term.set_page_mode(PageMode::Page).unwrap();

        assert_eq!(term.written, [0x1B, 0x3A, 0x6A, 0x43]);

        //the Minitel answering that scrolling is still on is an error
        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x73, 0b0000_0010]);
        assert!(term.set_page_mode(PageMode::Page).is_err());
    }

    #[test]
    fn test_functional_status_request() {
        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x73, 0b0000_1111]);
        let status = term.functional_status().unwrap();

        assert_eq!(term.written, [0x1B, 0x39, 0x72]);
        assert_eq!(
            status,
            FunctionalStatus {
                lowercase: true,
                error_correction: true,
                scroll: true,
                eighty_columns: true,
            }
        );
    }

    #[test]
    fn test_keyboard_modes() {
        //PRO3 START, keyboard receiver 5/9, ETEN (p141)
        let mut term = MockTerminal::new(vec![0x1B, 0x3B, 0x73, 0x59, 0b0000_0001]);
        let status = term.set_keyboard_mode(KeyboardMode::Extended, true).unwrap();

        assert_eq!(term.written, [0x1B, 0x3B, 0x69, 0x59, 0x41]);
        assert!(status.extended);
        assert!(!status.cursor_keys_c0);

        let mut term = MockTerminal::new(vec![0x1B, 0x3B, 0x73, 0x59, 0b0000_0101]);
        let status = term
            .set_keyboard_mode(KeyboardMode::CursorKeysC0, true)
            .unwrap();

        assert_eq!(term.written, [0x1B, 0x3B, 0x69, 0x59, 0x43]);
        assert!(status.cursor_keys_c0);

        let mut term = MockTerminal::new(vec![0x1B, 0x3B, 0x73, 0x59, 0x00]);
        term.keyboard_status().unwrap();

        assert_eq!(term.written, [0x1B, 0x3A, 0x72, 0x59]);
    }

    #[test]
    fn test_terminal_status() {
        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x71, 0b0000_0011]);
        let status = term.terminal_status().unwrap();

        assert_eq!(term.written, [0x1B, 0x39, 0x70]);
        assert!(status.socket_active);
        assert!(status.carrier_detected);
        assert!(!status.modem_speed_1200);
        assert!(!status.opposite_mode);
    }

    #[test]
    fn test_identification() {
        //SOH, manufacturer, model, software version, EOT (p138)
        let mut term = MockTerminal::new(vec![0x01, b'B', b'v', b'1', 0x04]);
        let identification = term.identification().unwrap();

        assert_eq!(term.written, [0x1B, 0x39, 0x7B]);
        assert_eq!(
            identification,
            Identification {
                manufacturer: b'B',
                model: b'v',
                software_version: b'1',
            }
        );
    }

    #[test]
    fn test_routing_and_connection() {
        //PRO3 OFF, screen receiver, modem sender (p134 and p136)
        let mut term = MockTerminal::new(vec![]);
        term.set_routing(Module::Modem, Module::Screen, false)
            .unwrap();

        assert_eq!(term.written, [0x1B, 0x3B, 0x60, 0x58, 0x52]);

        let mut term = MockTerminal::new(vec![]);
        term.set_routing(Module::Socket, Module::Modem, true)
            .unwrap();

        assert_eq!(term.written, [0x1B, 0x3B, 0x61, 0x5A, 0x53]);

        let mut term = MockTerminal::new(vec![]);
        term.set_connected(true).unwrap();
        assert_eq!(term.written, [0x1B, 0x39, 0x68]);

        let mut term = MockTerminal::new(vec![]);
        term.set_connected(false).unwrap();
        assert_eq!(term.written, [0x1B, 0x39, 0x67]);
    }

    #[test]
    fn test_screen_copy_and_standards() {
        let mut term = MockTerminal::new(vec![]);
        term.screen_copy(CopyCharacterSet::French).unwrap();
        assert_eq!(term.written, [0x1B, 0x3A, 0x7C, 0x6A]);

        //PRO2 MIXTE1 acknowledged by SEP 7/0 (p144)
        #[cfg(not(feature = "minitel1b"))]
        {
            let mut term = MockTerminal::new(vec![0x13, 0x70]);
            term.set_standard(Standard::Mixed).unwrap();
            assert_eq!(term.written, [0x1B, 0x3A, 0x32, 0x7D]);
        }

        let mut term = MockTerminal::new(vec![0x13, 0x71]);
        term.set_standard(Standard::Videotex).unwrap();
        assert_eq!(term.written, [0x1B, 0x3A, 0x32, 0x7E]);

        let mut term = MockTerminal::new(vec![0x1B, 0x5B, 0x3F, 0x7A]);
        term.set_standard(Standard::Teleinformatique).unwrap();
        assert_eq!(term.written, [0x1B, 0x3A, 0x31, 0x7D]);

        let mut term = MockTerminal::new(vec![0x13, 0x5E]);
        term.leave_teleinformatique().unwrap();
        assert_eq!(term.written, [0x1B, 0x5B, 0x3F, 0x7B]);
    }

    #[test]
    fn test_reset_and_speed_request() {
        let mut term = MockTerminal::new(vec![0x13, 0x5E]);
        term.reset().unwrap();
        assert_eq!(term.written, [0x1B, 0x39, 0x7F]);

        let mut term = MockTerminal::new(vec![0x1B, 0x3A, 0x75, 0x76]);
        assert_eq!(term.get_connector_speed().unwrap(), BaudRate::B4800);
        assert_eq!(term.written, [0x1B, 0x39, 0x74]);

        let mut term = MockTerminal::new(vec![]);
        BaudRate::B1200.to_terminal(&mut term).unwrap();
        assert_eq!(term.written, [0x1B, 0x3A, 0x6B, 0x64]);
    }

    #[cfg(feature = "minitel2")]
    #[test]
    fn test_sleep_and_wake() {
        //PRO3 START VEILLE and PRO3 STOP VEILLE, acknowledged by SEP 7/2
        let mut term = MockTerminal::new(vec![0x13, 0x72]);
        term.sleep().unwrap();
        assert_eq!(term.written, [0x1B, 0x3B, 0x69, 0x58, 0x41]);

        let mut term = MockTerminal::new(vec![0x13, 0x72]);
        term.wake().unwrap();
        assert_eq!(term.written, [0x1B, 0x3B, 0x6A, 0x58, 0x41]);
    }
}

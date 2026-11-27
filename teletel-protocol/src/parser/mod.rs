use crate::codes::*;
use std::fmt::{Debug, Formatter, Result as FmtResult, Write};
use std::mem;
use thiserror::Error as ThisError;

macro_rules! err {
    ($($arg:tt)*) => {
        return Err(Error::new(format!($($arg)*)))
    }
}

/// - If G2 character set is requested but the following code does not exist in G2 a
///   lower horizontal line will be displayed instead except if it's contained in C0 then
///   the C0 character is displayed and SS2 is ignored (??? end of p90).
/// - While G1 is active, any attempt to switch to G2 is ignored
/// - Attempting to use an accent on a character that does not support it will result
///   in displaying the character without the accent. VGP5 supports àâäéèêëîïöôùûüç and
///   VGP2 supports àâéèêëîïôùûç. No uppercase characters are supported.
/// - ß and § are only supported on VGP5
/// - Double size and double height are ignored in line 0 and 1
/// - Size and inverted are not ignored when in semi-graphic mode and are cleared when
///   switching to semi-graphic mode
/// - An attribute stops being applied and reset to their default value when starting
///   or exiting a section or a subsection
/// - Double height, width or size characters are displayed from the bottom left corner

#[derive(Eq, PartialEq, Debug, ThisError)]
#[error("{msg}")]
pub struct Error {
    msg: String,
}

impl Error {
    fn new<S: Into<String>>(msg: S) -> Error {
        Error { msg: msg.into() }
    }
}

#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum DisplayComponent {
    VGP2,
    VGP5,
}

#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum PageMode {
    Page,
    Scroll,
}

/// The modules a Minitel is made of. The Protocole routes the data flowing
/// between them, and each one answers to a sender and a receiver code.
///
/// Documented on page 134.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum Module {
    Screen,
    Keyboard,
    Modem,
    Socket,
    /// Only present on the models with a built-in phone dialer
    Phone,
}

impl Module {
    const ALL: [Module; 5] = [
        Module::Screen,
        Module::Keyboard,
        Module::Modem,
        Module::Socket,
        Module::Phone,
    ];

    pub fn from_sender(code: u8) -> Option<Module> {
        Module::ALL
            .into_iter()
            .find(|module| module.sender() == code)
    }

    pub fn from_receiver(code: u8) -> Option<Module> {
        Module::ALL
            .into_iter()
            .find(|module| module.receiver() == code)
    }

    pub fn sender(&self) -> u8 {
        module::SCREEN_SENDER + self.index() as u8
    }

    pub fn receiver(&self) -> u8 {
        module::SCREEN_RECEIVER + self.index() as u8
    }

    /// Position of the module in a routing status byte, where b0 is the
    /// screen, b1 the keyboard, b2 the modem, b3 the socket and b4 the phone
    /// (p136)
    fn index(&self) -> usize {
        match self {
            Module::Screen => 0,
            Module::Keyboard => 1,
            Module::Modem => 2,
            Module::Socket => 3,
            Module::Phone => 4,
        }
    }
}

/// Which module sends its data to which, and which modules are blocked.
///
/// A link goes from a sender to a receiver, and a command naming the same
/// module on both sides blocks or unblocks it instead.
///
/// Documented on pages 80, 134 and 137.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub struct Routing {
    /// One entry per receiver, holding a bit per sender it is linked to. The
    /// bit a module has in its own entry says whether it is unblocked.
    links: [u8; 5],
}

impl Routing {
    /// Routing of the local state: what is typed reaches the socket and the
    /// modem, which is looped back on itself and so echoes to the screen
    /// (p80 and schéma 1.2)
    pub fn standard_local() -> Routing {
        Routing::with_links(&[
            (Module::Modem, Module::Keyboard),
            (Module::Screen, Module::Modem),
            (Module::Socket, Module::Keyboard),
            (Module::Screen, Module::Socket),
        ])
    }

    /// Routing of the connected state, where the server is the one echoing
    /// what is typed (p80 and schéma 1.3)
    pub fn standard_connected() -> Routing {
        Routing::with_links(&[
            (Module::Modem, Module::Keyboard),
            (Module::Screen, Module::Modem),
            (Module::Socket, Module::Modem),
            (Module::Modem, Module::Socket),
        ])
    }

    fn with_links(links: &[(Module, Module)]) -> Routing {
        //every module starts unblocked, which is its own bit in its entry
        let mut routing = Routing {
            links: [0; 5],
        };

        for module in Module::ALL {
            routing.set_blocked(module, false);
        }

        for (to, from) in links {
            routing.set_link(*to, *from, true);
        }

        routing
    }

    pub fn is_linked(&self, to: Module, from: Module) -> bool {
        to != from && self.links[to.index()] & (1 << from.index()) != 0
    }

    pub fn is_blocked(&self, module: Module) -> bool {
        self.links[module.index()] & (1 << module.index()) == 0
    }

    pub fn set_link(&mut self, to: Module, from: Module, linked: bool) {
        if to == from {
            return;
        }

        self.set_bit(to, from, linked);
    }

    pub fn set_blocked(&mut self, module: Module, blocked: bool) {
        self.set_bit(module, module, !blocked);
    }

    fn set_bit(&mut self, to: Module, from: Module, set: bool) {
        let mask = 1 << from.index();

        if set {
            self.links[to.index()] |= mask;
        } else {
            self.links[to.index()] &= !mask;
        }
    }

    /// Status byte of everything routed towards that module, bit b6 always set
    /// (p136)
    pub fn receiver_status(&self, module: Module) -> u8 {
        0b0100_0000 | self.links[module.index()]
    }

    /// Status byte of everything that module sends to, bit b6 always set (p136)
    pub fn sender_status(&self, module: Module) -> u8 {
        let mut status = 0b0100_0000;

        for receiver in Module::ALL {
            let set = if receiver == module {
                !self.is_blocked(module)
            } else {
                self.is_linked(receiver, module)
            };

            if set {
                status |= 1 << receiver.index();
            }
        }

        status
    }
}

trait ToCharacter {
    fn to_character(&self) -> Result<char, Error>;
}

trait Parsable: Sized {
    fn new(ctx: &Context, byte: u8) -> Result<Self, Error>;
    fn supports(ctx: &Context, byte: u8) -> bool;
    fn consume(&mut self, ctx: &Context, byte: u8) -> Result<Self, Error>;
    fn is_complete(&self) -> bool;
}

#[derive(Eq, PartialEq, Copy, Clone, Debug)]
#[repr(u8)]
pub enum CharacterSet {
    G0,
    G1,
}

/// One of the two downloadable character sets of the Minitel 2. `G0` is
/// displayed with the attributes of the alphanumeric set and `G1` with those of
/// the semi-graphic set.
///
/// Documented in the Minitel 2 specification, page 34.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
pub enum DrcsSet {
    G0,
    G1,
}

/// The 94 shapes of a downloadable character set, each one an 8 by 10 pixel
/// matrix stored as ten rows of eight bits, the most significant bit being the
/// leftmost pixel.
#[derive(Copy, Clone)]
pub struct DrcsShapes([[u8; drcs::SHAPE_HEIGHT]; 94]);

impl DrcsShapes {
    fn index(code: u8) -> Option<usize> {
        if (drcs::FIRST_CODE..=drcs::LAST_CODE).contains(&code) {
            Some((code - drcs::FIRST_CODE) as usize)
        } else {
            None
        }
    }

    /// Rows of the shape downloaded for the given character code, if any.
    pub fn shape(&self, code: u8) -> Option<&[u8; drcs::SHAPE_HEIGHT]> {
        Self::index(code).map(|index| &self.0[index])
    }

    fn set(&mut self, code: u8, rows: [u8; drcs::SHAPE_HEIGHT]) {
        if let Some(index) = Self::index(code) {
            self.0[index] = rows;
        }
    }
}

impl Default for DrcsShapes {
    fn default() -> Self {
        Self([[0; drcs::SHAPE_HEIGHT]; 94])
    }
}

impl Debug for DrcsShapes {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str("DrcsShapes")
    }
}

/// Collects the shapes of a download in progress, started by `US 2/3 Y` and
/// ended by the next `US X`.
///
/// Documented in the Minitel 2 specification, pages 36 and 37.
#[derive(Debug)]
struct DrcsDownload {
    set: DrcsSet,
    /// character code the shape being read is downloaded to
    code: u8,
    /// pixel rows of the shape being read
    rows: [u8; drcs::SHAPE_HEIGHT],
    /// number of pixels already written in the shape being read
    pixels: usize,
    /// a shape delimiter has been received and the shape is being filled
    started: bool,
}

impl DrcsDownload {
    fn new(set: DrcsSet, code: u8) -> Self {
        Self {
            set,
            code,
            rows: [0; drcs::SHAPE_HEIGHT],
            pixels: 0,
            started: false,
        }
    }

    fn consume(&mut self, byte: u8, shapes: &mut DrcsShapes) {
        match byte {
            //NUL does nothing at all during a download
            NUL => {}
            //the delimiter closes the shape being read and starts the next one
            drcs::SHAPE_DELIMITER => {
                self.flush(shapes);
                self.started = true;
            }
            //only the six low bits of the data bytes are used, the shape is
            //filled from its top left corner
            _ if self.started => {
                let bits = if (0x40..=0x7F).contains(&byte) {
                    byte & 0b0011_1111
                } else {
                    //any other code fills the matching pixels with the
                    //background colour and does not resynchronise
                    0
                };

                for offset in (0..6).rev() {
                    self.push_pixel(bits >> offset & 1);
                }
            }
            //bytes received while waiting for a delimiter are filtered out
            _ => {}
        }
    }

    fn push_pixel(&mut self, pixel: u8) {
        let row = self.pixels / drcs::SHAPE_WIDTH;
        let column = self.pixels % drcs::SHAPE_WIDTH;

        //the four extra bits of the fourteenth byte are not used
        if row >= drcs::SHAPE_HEIGHT {
            return;
        }

        self.rows[row] |= pixel << (drcs::SHAPE_WIDTH - 1 - column);
        self.pixels += 1;
    }

    /// Stores the shape being read, the pixels that are missing staying in the
    /// background colour, and moves on to the next character code.
    fn flush(&mut self, shapes: &mut DrcsShapes) {
        if !self.started {
            return;
        }

        shapes.set(self.code, self.rows);

        self.code = self.code.saturating_add(1);
        self.rows = [0; drcs::SHAPE_HEIGHT];
        self.pixels = 0;
        self.started = false;
    }
}

impl Parsable for CharacterSet {
    fn new(_ctx: &Context, byte: u8) -> Result<Self, Error> {
        match byte {
            SI => Ok(CharacterSet::G0),
            SO => Ok(CharacterSet::G1),
            invalid => err!("Invalid character set {:#04X}", invalid),
        }
    }

    fn supports(_ctx: &Context, byte: u8) -> bool {
        byte == SI || byte == SO
    }

    fn consume(&mut self, _ctx: &Context, byte: u8) -> Result<Self, Error> {
        err!(
            "Character set {:?} does not support more bytes ({:#04X})",
            self,
            byte
        );
    }

    fn is_complete(&self) -> bool {
        true
    }
}

//fully implemented
#[derive(Eq, PartialEq, Debug)]
struct SimpleCharacter(u8);

impl Parsable for SimpleCharacter {
    fn new(ctx: &Context, byte: u8) -> Result<Self, Error> {
        if !Self::supports(ctx, byte) {
            err!("Invalid simple character {:#04X}", byte);
        }

        Ok(SimpleCharacter(byte))
    }

    fn supports(ctx: &Context, byte: u8) -> bool {
        ctx.attributes.character_set == CharacterSet::G0 && (0x20..=0x7F).contains(&byte)
    }

    fn consume(&mut self, _ctx: &Context, byte: u8) -> Result<Self, Error> {
        err!(
            "Simple character {:?} does not support more bytes ({:#04X})",
            self,
            byte
        );
    }

    fn is_complete(&self) -> bool {
        true
    }
}

impl ToCharacter for SimpleCharacter {
    fn to_character(&self) -> Result<char, Error> {
        Ok(self.0 as char)
    }
}

//fully implemented
#[derive(Eq, PartialEq)]
struct SemiGraphicCharacter(u8);

impl Parsable for SemiGraphicCharacter {
    fn new(ctx: &Context, mut byte: u8) -> Result<Self, Error> {
        if !Self::supports(ctx, byte) {
            err!("Invalid semi-graphic character {:#04X}", byte);
        }

        //with a downloaded set associated the byte names one of its shapes,
        //the mosaic table does not apply to it (Minitel 2, p36)
        if !ctx.drcs_g1_associated {
            if byte == 0x7F {
                byte = 0x5F; //p98
            } else if (0x40..=0x5E).contains(&byte) {
                //characters from 0x40 to 0x5E are not documented and are left empty in
                //the table p101, but they correspond to characters from 0x60 to 0x7E
                byte += 0x20;
            }
        }

        Ok(SemiGraphicCharacter(byte))
    }

    fn supports(ctx: &Context, byte: u8) -> bool {
        ctx.attributes.character_set == CharacterSet::G1 && (0x20..=0x7F).contains(&byte)
    }

    fn consume(&mut self, _ctx: &Context, byte: u8) -> Result<Self, Error> {
        err!(
            "Semi-graphic character {:?} does not support more bytes ({:#04X})",
            self,
            byte
        );
    }

    fn is_complete(&self) -> bool {
        true
    }
}

impl Debug for SemiGraphicCharacter {
    fn fmt(&self, f: &mut Formatter) -> FmtResult {
        write!(f, "SemiGraphicCharacter({:#04X})", self.0)
    }
}

//fully implemented
#[derive(Eq, PartialEq, Debug)]
enum SpecialCharacter {
    Incomplete,
    Grave(Option<u8>),
    Acute(Option<u8>),
    Circumflex(Option<u8>),
    Diaeresis(Option<u8>),
    Cedilla(Option<u8>),
    LowerOE,
    UpperOE,
    Eszett,
    Pound,
    Dollar,
    NumberSign,
    ArrowLeft,
    ArrowUp,
    ArrowRight,
    ArrowDown,
    Paragraph,
    Degree,
    PlusOrMinus,
    Obelus,
    OneQuarter,
    OneHalf,
    ThreeQuarters,
}

impl Parsable for SpecialCharacter {
    fn new(ctx: &Context, byte: u8) -> Result<Self, Error> {
        if !Self::supports(ctx, byte) {
            err!("Invalid special character {:#04X}", byte);
        }

        if ctx.attributes.character_set == CharacterSet::G1 {
            err!("Special characters are not supported in G1");
        }

        Ok(SpecialCharacter::Incomplete)
    }

    fn supports(_ctx: &Context, byte: u8) -> bool {
        byte == SS2
    }

    fn consume(&mut self, ctx: &Context, byte: u8) -> Result<Self, Error> {
        let result = match self {
            SpecialCharacter::Incomplete => match byte {
                GRAVE => SpecialCharacter::Grave(None),
                ACUTE => SpecialCharacter::Acute(None),
                CIRCUMFLEX => SpecialCharacter::Circumflex(None),
                DIAERESIS => SpecialCharacter::Diaeresis(None),
                CEDILLA => SpecialCharacter::Cedilla(None),
                LOWER_OE => SpecialCharacter::LowerOE,
                UPPER_OE => SpecialCharacter::UpperOE,
                ESZETT if ctx.display_component == DisplayComponent::VGP5 => {
                    SpecialCharacter::Eszett
                }
                POUND => SpecialCharacter::Pound,
                DOLLAR => SpecialCharacter::Dollar,
                NUMBER_SIGN => SpecialCharacter::NumberSign,
                ARROW_LEFT => SpecialCharacter::ArrowLeft,
                ARROW_UP => SpecialCharacter::ArrowUp,
                ARROW_RIGHT => SpecialCharacter::ArrowRight,
                ARROW_DOWN => SpecialCharacter::ArrowDown,
                PARAGRAPH if ctx.display_component == DisplayComponent::VGP5 => {
                    SpecialCharacter::Paragraph
                }
                DEGREE => SpecialCharacter::Degree,
                PLUS_OR_MINUS => SpecialCharacter::PlusOrMinus,
                OBELUS => SpecialCharacter::Obelus,
                ONE_QUARTER => SpecialCharacter::OneQuarter,
                ONE_HALF => SpecialCharacter::OneHalf,
                THREE_QUARTERS => SpecialCharacter::ThreeQuarters,
                _ => err!("Invalid special character {:#04X}", byte),
            },
            SpecialCharacter::Grave(None) => match byte {
                b'a' | b'e' | b'u' => SpecialCharacter::Grave(Some(byte)),
                _ => err!("Invalid character for grave accent {:#04X}", byte),
            },
            SpecialCharacter::Acute(None) => match byte {
                b'e' => SpecialCharacter::Acute(Some(byte)),
                _ => err!("Invalid character for acute accent {:#04X}", byte),
            },
            SpecialCharacter::Circumflex(None) => match byte {
                b'a' | b'e' | b'i' | b'o' | b'u' => SpecialCharacter::Circumflex(Some(byte)),
                _ => err!("Invalid character for circumflex accent {:#04X}", byte),
            },
            SpecialCharacter::Diaeresis(None) => match byte {
                b'e' | b'i' => SpecialCharacter::Diaeresis(Some(byte)),
                b'a' | b'o' | b'u' if ctx.display_component == DisplayComponent::VGP5 => {
                    SpecialCharacter::Diaeresis(Some(byte))
                }
                _ => err!("Invalid character for diaeresis {:#04X}", byte),
            },
            SpecialCharacter::Cedilla(None) => match byte {
                b'c' => SpecialCharacter::Cedilla(Some(byte)),
                _ => err!("Invalid character for cedilla {:#04X}", byte),
            },
            _ => err!(
                "Escaped sequence {:?} does not support more bytes ({:#04X})",
                self,
                byte
            ),
        };

        Ok(result)
    }

    fn is_complete(&self) -> bool {
        !matches!(
            self,
            SpecialCharacter::Incomplete
                | SpecialCharacter::Grave(None)
                | SpecialCharacter::Acute(None)
                | SpecialCharacter::Circumflex(None)
                | SpecialCharacter::Diaeresis(None)
                | SpecialCharacter::Cedilla(None)
        )
    }
}

impl ToCharacter for SpecialCharacter {
    fn to_character(&self) -> Result<char, Error> {
        let char = match self {
            SpecialCharacter::Grave(Some(byte)) => match byte {
                b'a' => 'à',
                b'e' => 'è',
                b'u' => 'ù',
                _ => err!("Invalid character for grave accent {:#04X}", byte),
            },
            SpecialCharacter::Acute(Some(byte)) => match byte {
                b'e' => 'é',
                _ => err!("Invalid character for acute accent {:#04X}", byte),
            },
            SpecialCharacter::Circumflex(Some(byte)) => match byte {
                b'a' => 'â',
                b'e' => 'ê',
                b'i' => 'î',
                b'o' => 'ô',
                b'u' => 'û',
                _ => err!("Invalid character for circumflex accent {:#04X}", byte),
            },
            SpecialCharacter::Diaeresis(Some(byte)) => match byte {
                b'a' => 'ä',
                b'e' => 'ë',
                b'i' => 'ï',
                b'o' => 'ö',
                b'u' => 'ü',
                _ => err!("Invalid character for diaeresis {:#04X}", byte),
            },
            SpecialCharacter::Cedilla(Some(byte)) => match byte {
                b'c' => 'ç',
                _ => err!("Invalid character for cedilla {:#04X}", byte),
            },
            SpecialCharacter::LowerOE => 'œ',
            SpecialCharacter::UpperOE => 'Œ',
            SpecialCharacter::Eszett => 'ß',
            SpecialCharacter::Pound => '£',
            SpecialCharacter::Dollar => '$',
            SpecialCharacter::NumberSign => '#',
            SpecialCharacter::ArrowLeft => '←',
            SpecialCharacter::ArrowUp => '↑',
            SpecialCharacter::ArrowRight => '→',
            SpecialCharacter::ArrowDown => '↓',
            SpecialCharacter::Paragraph => '§',
            SpecialCharacter::Degree => '°',
            SpecialCharacter::PlusOrMinus => '±',
            SpecialCharacter::Obelus => '÷',
            SpecialCharacter::OneQuarter => '¼',
            SpecialCharacter::OneHalf => '½',
            SpecialCharacter::ThreeQuarters => '¾',
            _ => err!("Special character {:?} is not complete", self),
        };

        Ok(char)
    }
}

/// A command of the Protocole language. `PRO1`, `PRO2` and `PRO3` only differ by
/// the number of bytes that follow them, so they are collected the same way and
/// only the commands concerning the screen module are acted upon.
///
/// Documented on page 134.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
struct Protocol {
    expected: u8,
    received: u8,
    bytes: [u8; 3],
}

impl Protocol {
    fn matches(&self, command: &[u8]) -> bool {
        self.received as usize == command.len() && &self.bytes[..command.len()] == command
    }

    /// The bytes of a command of that length, so the ones carrying a module
    /// code can be read without listing every code
    fn arguments(&self, length: u8) -> Option<&[u8]> {
        (self.received == length).then(|| &self.bytes[..length as usize])
    }
}

impl Parsable for Protocol {
    fn new(_ctx: &Context, byte: u8) -> Result<Self, Error> {
        let expected = match byte {
            PRO1 => 1,
            PRO2 => 2,
            PRO3 => 3,
            _ => err!("Invalid protocol sequence starting with {:#04X}", byte),
        };

        Ok(Protocol {
            expected,
            received: 0,
            bytes: [0; 3],
        })
    }

    fn supports(_ctx: &Context, byte: u8) -> bool {
        byte == PRO1 || byte == PRO2 || byte == PRO3
    }

    fn consume(&mut self, _ctx: &Context, byte: u8) -> Result<Self, Error> {
        if self.received >= self.expected {
            err!(
                "Protocol sequence {:?} does not support additional bytes ({:#04X})",
                self,
                byte
            );
        }

        let mut next = *self;
        next.bytes[next.received as usize] = byte;
        next.received += 1;

        Ok(next)
    }

    fn is_complete(&self) -> bool {
        self.received == self.expected
    }
}

#[derive(Eq, PartialEq, Debug)]
enum Csi {
    Incomplete,
    Quantified(u8),
    MoveUp(u8),
    MoveDown(u8),
    MoveRight(u8),
    MoveLeft(u8),
    IncompleteSetCursor(Option<u8>, Option<u8>),
    SetCursor(u8, u8),
    ClearFromCursorToEos,
    ClearFromSosToCursor,
    ClearScreenKeepCursorPos,
    ClearFromCursorToEol,
    ClearFromSolToCursor,
    ClearRow,
    ClearAfterCursor(u8),
    InsertFromCursor(u8), //rtic only
    StartInsert,
    EndInsert,
    EraseRowsFromCursor(u8),
    InsertRowsFromCursor(u8),
}

impl Parsable for Csi {
    fn new(ctx: &Context, byte: u8) -> Result<Self, Error> {
        if !Self::supports(ctx, byte) {
            err!(
                "Unsupported or invalid CSI sequence starting with {:#04X}",
                byte
            );
        }

        Ok(Csi::Incomplete)
    }

    fn supports(_ctx: &Context, byte: u8) -> bool {
        byte == CSI
    }

    fn consume(&mut self, ctx: &Context, byte: u8) -> Result<Self, Error> {
        let result = match self {
            Csi::Incomplete => match byte {
                0x30..=0x39 => Csi::Quantified(byte - 0x30),
                0x4A => Csi::ClearFromCursorToEos,
                0x4B => Csi::ClearFromCursorToEol,
                _ => err!(
                    "Unsupported or invalid CSI sequence starting with {:#04X}",
                    byte
                ),
            },
            Csi::Quantified(value) => match byte {
                0x30..=0x39 => Csi::Quantified(value.saturating_mul(10).saturating_add(byte - 0x30)),
                0x3B => Csi::IncompleteSetCursor(None, Some(*value)),
                0x41 => Csi::MoveUp(*value),
                0x42 => Csi::MoveDown(*value),
                0x43 => Csi::MoveRight(*value),
                0x44 => Csi::MoveLeft(*value),
                0x4A if *value == 0x00 => Csi::ClearFromCursorToEos,
                0x4A if *value == 0x01 => Csi::ClearFromSosToCursor,
                0x4A if *value == 0x02 => Csi::ClearScreenKeepCursorPos,
                0x4B if *value == 0x00 => Csi::ClearFromCursorToEol,
                0x4B if *value == 0x01 => Csi::ClearFromSolToCursor,
                0x4B if *value == 0x02 => Csi::ClearRow,
                0x50 => Csi::ClearAfterCursor(*value),
                0x40 => Csi::InsertFromCursor(*value),
                0x68 if *value == 0x04 => Csi::StartInsert,
                0x6C if *value == 0x04 => Csi::EndInsert,
                0x4D => Csi::EraseRowsFromCursor(*value),
                0x4C => Csi::InsertRowsFromCursor(*value),
                _ => err!(
                    "Unsupported or invalid byte {:#04X} for quantified CSI sequence",
                    byte
                ),
            },
            Csi::IncompleteSetCursor(x, Some(y)) if (0x30..=0x39).contains(&byte) => {
                Csi::IncompleteSetCursor(
                    Some(x.unwrap_or(0).saturating_mul(10).saturating_add(byte - 0x30)),
                    Some(*y),
                )
            }
            Csi::IncompleteSetCursor(Some(x), Some(y)) if byte == 0x48 => {
                if (1..=ctx.screen_width).contains(x) && (1..=ctx.screen_height).contains(y) {
                    Csi::SetCursor(*x, *y)
                } else {
                    err!(
                        "Invalid cursor position ({}, {}) for screen size ({}, {})",
                        x,
                        y,
                        ctx.screen_width,
                        ctx.screen_height
                    )
                }
            }

            //TODO: implement other CSI sequences
            //TODO: implement end-of-page 95 recommendations but not here
            _ => err!(
                "Unsupported or invalid byte {:#04X} for sequence {:?}",
                byte,
                self
            ),
        };

        Ok(result)
    }

    fn is_complete(&self) -> bool {
        !matches!(
            self,
            Csi::Incomplete | Csi::Quantified(_) | Csi::IncompleteSetCursor(_, _)
        )
    }
}

//fully implemented
#[derive(Eq, PartialEq, Debug)]
enum EscapedSequence {
    Incomplete,
    Protocol(Protocol),
    Csi(Csi),
    Background(u8),
    Foreground(u8),
    Blink(bool),
    Invert(bool),
    NormalSize,
    DoubleHeight,
    DoubleWidth,
    DoubleSize,
    Underline(bool),
    Mask(bool),
    GetCursorPosition,
    IncompleteStopTransparency,
    /// `ESC 2/5` puts the screen module in transparent mode, `ESC 2/F 3/F` leaves it
    StartTransparency,
    StopTransparency,
    IncompleteScreenMasking(u8),
    ScreenMasking(bool),
    Filtered(Filter),
    /// `ESC 2/8 ...` and `ESC 2/9 ...`, which associate either the base set or
    /// the downloaded set to G0 and G1
    IncompleteAssociate(CharacterSet),
    IncompleteAssociateDrcs(CharacterSet),
    Associate(CharacterSet, bool),
}

impl Parsable for EscapedSequence {
    fn new(ctx: &Context, byte: u8) -> Result<Self, Error> {
        if !Self::supports(ctx, byte) {
            err!(
                "Unsupported or invalid escaped sequence starting with {:#04X}",
                byte
            );
        }

        Ok(EscapedSequence::Incomplete)
    }

    fn supports(_ctx: &Context, byte: u8) -> bool {
        byte == ESC
    }

    fn consume(&mut self, ctx: &Context, byte: u8) -> Result<Self, Error> {
        let result = match self {
            EscapedSequence::Incomplete => match byte {
                0x40..=0x47 => EscapedSequence::Foreground(byte ^ FOREGROUND),
                0x50..=0x57 => EscapedSequence::Background(byte ^ BACKGROUND),
                BLINK => EscapedSequence::Blink(true),
                STILL => EscapedSequence::Blink(false),
                START_INVERT => EscapedSequence::Invert(true),
                STOP_INVERT => EscapedSequence::Invert(false),
                NORMAL_SIZE => EscapedSequence::NormalSize,
                DOUBLE_HEIGHT => EscapedSequence::DoubleHeight,
                DOUBLE_WIDTH => EscapedSequence::DoubleWidth,
                DOUBLE_SIZE => EscapedSequence::DoubleSize,
                START_UNDERLINE => EscapedSequence::Underline(true),
                STOP_UNDERLINE => EscapedSequence::Underline(false),
                MASK => EscapedSequence::Mask(true),
                UNMASK => EscapedSequence::Mask(false),
                //the Minitel gives protocol sequences priority and is able to extract one
                //from inside any other sequence (p134), which is not implemented here: a
                //protocol sequence is only recognised on a sequence boundary
                PRO1 | PRO2 | PRO3 => EscapedSequence::Protocol(Protocol::new(ctx, byte)?),
                CSI => EscapedSequence::Csi(Csi::new(ctx, byte)?),
                0x61 => EscapedSequence::GetCursorPosition,
                0x25 => EscapedSequence::StartTransparency,
                0x2F => EscapedSequence::IncompleteStopTransparency,
                0x23 => EscapedSequence::IncompleteScreenMasking(1),
                //dropped by the screen module (p99)
                0x35 | 0x36 | 0x37 => EscapedSequence::Filtered(Filter::Parameter),
                //character set association, Minitel 2 only
                drcs::ASSOCIATE_G0 => EscapedSequence::IncompleteAssociate(CharacterSet::G0),
                drcs::ASSOCIATE_G1 => EscapedSequence::IncompleteAssociate(CharacterSet::G1),
                //ISO 2022 announcement sequences, also dropped (p99)
                0x20..=0x2F => EscapedSequence::Filtered(Filter::Iso2022),
                _ => err!("Invalid escaped sequence starting with {:#04X}", byte),
            },
            EscapedSequence::IncompleteStopTransparency if byte == 0x3F => {
                EscapedSequence::StopTransparency
            }
            //ESC 2/8 4/0 and ESC 2/9 6/3 go back to the base sets, while
            //ESC 2/8 2/0 4/2 and ESC 2/9 2/0 4/3 associate the DRCS sets
            EscapedSequence::IncompleteAssociate(CharacterSet::G0) if byte == drcs::BASE_G0 => {
                EscapedSequence::Associate(CharacterSet::G0, false)
            }
            EscapedSequence::IncompleteAssociate(CharacterSet::G1) if byte == drcs::BASE_G1 => {
                EscapedSequence::Associate(CharacterSet::G1, false)
            }
            EscapedSequence::IncompleteAssociate(set) if byte == drcs::HEADER_PADDING => {
                EscapedSequence::IncompleteAssociateDrcs(*set)
            }
            EscapedSequence::IncompleteAssociateDrcs(CharacterSet::G0)
                if byte == drcs::HEADER_G0 =>
            {
                EscapedSequence::Associate(CharacterSet::G0, true)
            }
            EscapedSequence::IncompleteAssociateDrcs(CharacterSet::G1)
                if byte == drcs::HEADER_G1 =>
            {
                EscapedSequence::Associate(CharacterSet::G1, true)
            }
            EscapedSequence::Filtered(filter) => {
                EscapedSequence::Filtered(filter.consume(ctx, byte)?)
            }
            EscapedSequence::Csi(csi) => EscapedSequence::Csi(csi.consume(ctx, byte)?),
            EscapedSequence::Protocol(pro) => EscapedSequence::Protocol(pro.consume(ctx, byte)?),
            EscapedSequence::IncompleteScreenMasking(1) if byte == 0x20 => {
                EscapedSequence::IncompleteScreenMasking(2)
            }
            EscapedSequence::IncompleteScreenMasking(2) => match byte {
                MASK => EscapedSequence::ScreenMasking(true),
                UNMASK => EscapedSequence::ScreenMasking(false),
                _ => err!(
                    "Invalid screen masking byte ({:#04X}), expected 0x58 or 0x5F",
                    byte
                ),
            },
            _ => err!(
                "Escaped sequence {:?} does not support additional bytes ({:#04X})",
                self,
                byte
            ),
        };

        Ok(result)
    }

    fn is_complete(&self) -> bool {
        match self {
            EscapedSequence::Incomplete => false,
            EscapedSequence::Csi(csi) => csi.is_complete(),
            EscapedSequence::Protocol(pro) => pro.is_complete(),
            EscapedSequence::IncompleteStopTransparency => false,
            EscapedSequence::IncompleteAssociate(_) => false,
            EscapedSequence::IncompleteAssociateDrcs(_) => false,
            EscapedSequence::Filtered(filter) => filter.is_complete(),
            EscapedSequence::IncompleteScreenMasking(_) => false,
            _ => true,
        }
    }
}

/// The two commands introduced by `US 2/3`: the header choosing which set the
/// next shapes are downloaded to, and the transfer itself which names the
/// character code of its first shape.
///
/// Documented in the Minitel 2 specification, pages 36 and 37.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
enum Drcs {
    Incomplete,
    /// `US 2/3 2/0 ...`, with the number of padding bytes already received
    Header(u8),
    /// the set has been read, only `4/9` is still expected
    IncompleteSetHeader(DrcsSet),
    SetHeader(DrcsSet),
    /// `US 2/3 Y`, the shapes that follow go to code `Y` and the ones after it
    Transfer(u8),
}

impl Parsable for Drcs {
    fn new(_ctx: &Context, _byte: u8) -> Result<Self, Error> {
        Ok(Drcs::Incomplete)
    }

    fn supports(_ctx: &Context, byte: u8) -> bool {
        byte == drcs::DOWNLOAD
    }

    fn consume(&mut self, _ctx: &Context, byte: u8) -> Result<Self, Error> {
        let result = match self {
            //the header starts with three padding bytes, anything else in the
            //downloadable range is the first character code of a transfer
            Drcs::Incomplete if byte == drcs::HEADER_PADDING => Drcs::Header(1),
            Drcs::Incomplete if (drcs::FIRST_CODE..=drcs::LAST_CODE).contains(&byte) => {
                Drcs::Transfer(byte)
            }
            Drcs::Header(count) if byte == drcs::HEADER_PADDING && *count < 3 => {
                Drcs::Header(*count + 1)
            }
            Drcs::Header(3) => match byte {
                drcs::HEADER_G0 => Drcs::IncompleteSetHeader(DrcsSet::G0),
                drcs::HEADER_G1 => Drcs::IncompleteSetHeader(DrcsSet::G1),
                _ => err!("Invalid DRCS header set {:#04X}", byte),
            },
            Drcs::IncompleteSetHeader(set) if byte == drcs::HEADER_END => Drcs::SetHeader(*set),
            _ => err!(
                "DRCS command {:?} does not accept the byte {:#04X}",
                self,
                byte
            ),
        };

        Ok(result)
    }

    fn is_complete(&self) -> bool {
        matches!(self, Drcs::SetHeader(_) | Drcs::Transfer(_))
    }
}

#[derive(Eq, PartialEq, Debug)]
enum Direction {
    Up,
    Down,
    Right,
    Left,
}

/// Sequences the screen module drops without acting on them: `SEP X`, `SS3 X`,
/// `ESC 3/5 X`, `ESC 3/6 X`, `ESC 3/7 X` and the ISO 2022 announcement sequences
/// `ESC 2/X 2/Y ... F`. `X` is a visible character from columns 2 to 7; a C0 code
/// instead resynchronises the parser, which [`Parser::consume`] takes care of.
///
/// Documented on page 99.
#[derive(Eq, PartialEq, Debug)]
enum Filter {
    /// Waiting for the single visible character closing the sequence.
    Parameter,
    /// `ESC 2/X ...`: intermediate bytes in column 2, closed by columns 3 to 7.
    Iso2022,
    Complete,
}

impl Parsable for Filter {
    fn new(ctx: &Context, byte: u8) -> Result<Self, Error> {
        if !Self::supports(ctx, byte) {
            err!("Byte {:#04X} does not start a filtered sequence", byte);
        }

        Ok(Filter::Parameter)
    }

    fn supports(_ctx: &Context, byte: u8) -> bool {
        byte == SEP || byte == SS3
    }

    fn consume(&mut self, _ctx: &Context, byte: u8) -> Result<Self, Error> {
        match self {
            Filter::Parameter if (0x20..=0x7F).contains(&byte) => Ok(Filter::Complete),
            Filter::Iso2022 if (0x20..=0x2F).contains(&byte) => Ok(Filter::Iso2022),
            Filter::Iso2022 if (0x30..=0x7F).contains(&byte) => Ok(Filter::Complete),
            _ => err!(
                "Filtered sequence {:?} does not accept the byte {:#04X}",
                self,
                byte
            ),
        }
    }

    fn is_complete(&self) -> bool {
        matches!(self, Filter::Complete)
    }
}

#[derive(Eq, PartialEq, Debug)]
enum Sequence {
    Incomplete,
    Escaped(EscapedSequence),
    SetCharacterSet(CharacterSet),
    SpecialCharacter(SpecialCharacter),
    SemiGraphicCharacter(SemiGraphicCharacter),
    SimpleCharacter(SimpleCharacter),
    MoveCursor(Direction),
    CarriageReturn,
    RecordSeparator,
    ClearScreen,
    SubSection(Option<u8>, Option<u8>),
    /// `US 2/3 ...`, either a DRCS header or the start of a shape transfer
    Drcs(Drcs),
    Repeat(Option<u8>),
    Beep,
    VisibleCursor(bool),
    ErrorCharacter,
    /// `CAN`, fills the rest of the row with spaces without moving the cursor
    CancelRow,
    Filtered(Filter),
}

impl Parsable for Sequence {
    fn new(_ctx: &Context, _byte: u8) -> Result<Self, Error> {
        Ok(Sequence::Incomplete)
    }

    fn supports(_ctx: &Context, _byte: u8) -> bool {
        true
    }

    fn consume(&mut self, ctx: &Context, byte: u8) -> Result<Self, Error> {
        let result = match self {
            Sequence::Incomplete => {
                if EscapedSequence::supports(ctx, byte) {
                    Sequence::Escaped(EscapedSequence::new(ctx, byte)?)
                } else if CharacterSet::supports(ctx, byte) {
                    Sequence::SetCharacterSet(CharacterSet::new(ctx, byte)?)
                } else if SpecialCharacter::supports(ctx, byte) {
                    Sequence::SpecialCharacter(SpecialCharacter::new(ctx, byte)?)
                } else if SemiGraphicCharacter::supports(ctx, byte) {
                    Sequence::SemiGraphicCharacter(SemiGraphicCharacter::new(ctx, byte)?)
                } else if SimpleCharacter::supports(ctx, byte) {
                    Sequence::SimpleCharacter(SimpleCharacter::new(ctx, byte)?)
                } else if (BS..=VT).contains(&byte) {
                    match byte {
                        BS => Sequence::MoveCursor(Direction::Left),
                        HT => Sequence::MoveCursor(Direction::Right),
                        LF => Sequence::MoveCursor(Direction::Down),
                        VT => Sequence::MoveCursor(Direction::Up),
                        _ => unreachable!(),
                    }
                } else if byte == CR {
                    Sequence::CarriageReturn
                } else if byte == RS {
                    Sequence::RecordSeparator
                } else if byte == FF {
                    Sequence::ClearScreen
                } else if byte == US {
                    Sequence::SubSection(None, None)
                } else if byte == REP {
                    Sequence::Repeat(None)
                } else if byte == CAN {
                    // fills the row from the cursor with spaces (p96)
                    Sequence::CancelRow
                } else if Filter::supports(ctx, byte) {
                    // SEP X and SS3 X are dropped by the screen module (p99)
                    Sequence::Filtered(Filter::new(ctx, byte)?)
                } else if byte == NUL {
                    // NUL is a padding character, no action (p98)
                    Sequence::Incomplete
                } else if byte == SUB {
                    // SUB displays the error symbol (p99)
                    Sequence::ErrorCharacter
                } else if byte == BEEP {
                    Sequence::Beep
                } else if byte == CURSOR_ON {
                    Sequence::VisibleCursor(true)
                } else if byte == CURSOR_OFF {
                    Sequence::VisibleCursor(false)
                } else {
                    err!(
                        "Unsupported or invalid sequence starting with {:#04X}",
                        byte
                    )
                }
            }
            Sequence::Escaped(escaped_sequence) => {
                Sequence::Escaped(escaped_sequence.consume(ctx, byte)?)
            }
            Sequence::SetCharacterSet(character_set) => {
                Sequence::SetCharacterSet(character_set.consume(ctx, byte)?)
            }
            Sequence::SpecialCharacter(special_character) => {
                Sequence::SpecialCharacter(special_character.consume(ctx, byte)?)
            }
            Sequence::SemiGraphicCharacter(semi_graphic_character) => {
                Sequence::SemiGraphicCharacter(semi_graphic_character.consume(ctx, byte)?)
            }
            Sequence::SimpleCharacter(simple_character) => {
                Sequence::SimpleCharacter(simple_character.consume(ctx, byte)?)
            }
            Sequence::SubSection(None, None) if byte == drcs::DOWNLOAD => {
                Sequence::Drcs(Drcs::Incomplete)
            }
            Sequence::Drcs(command) => Sequence::Drcs(command.consume(ctx, byte)?),
            Sequence::SubSection(None, None) if (0x40..=0x7F).contains(&byte) => {
                Sequence::SubSection(Some(byte - 0x40), None)
            }
            Sequence::SubSection(Some(x), None) if (0x40..=0x7F).contains(&byte) => {
                Sequence::SubSection(Some(*x), Some(byte - 0x40))
            }
            Sequence::Filtered(filter) => Sequence::Filtered(filter.consume(ctx, byte)?),
            Sequence::Repeat(None) => {
                if (0x40..=0x7F).contains(&byte) {
                    Sequence::Repeat(Some(byte - 0x40))
                } else {
                    err!(
                        "Repeat sequence expects a number between 0x40 and 0x7F, got {:#04X}",
                        byte
                    )
                }
            }
            _ => err!(
                "Sequence {:?} does not support additional bytes ({:#04X})",
                self,
                byte
            ),
        };

        Ok(result)
    }

    fn is_complete(&self) -> bool {
        match self {
            Sequence::Incomplete => false,
            Sequence::Escaped(escaped_sequence) => escaped_sequence.is_complete(),
            Sequence::SetCharacterSet(character_set) => character_set.is_complete(),
            Sequence::SpecialCharacter(special_character) => special_character.is_complete(),
            Sequence::SemiGraphicCharacter(semi_graphic_character) => {
                semi_graphic_character.is_complete()
            }
            Sequence::SimpleCharacter(simple_character) => simple_character.is_complete(),
            Sequence::SubSection(Some(_), Some(_)) => true,
            Sequence::SubSection(_, _) => false,
            Sequence::Drcs(command) => command.is_complete(),
            Sequence::Repeat(None) => false,
            Sequence::Filtered(filter) => filter.is_complete(),
            _ => true,
        }
    }
}

#[derive(Default, Debug, Copy, Clone)]
pub struct PendingAttributes {
    apply_on_delimiter: bool,
    background: Option<u8>,
    underline: Option<bool>, //+ caractère disjoint en mode semi-graphique
    mask: Option<bool>,
}

impl PendingAttributes {
    fn set_background(&mut self, background: u8) {
        self.background = Some(background);
        self.apply_on_delimiter = true;
    }

    fn set_underline(&mut self, underline: bool) {
        self.underline = Some(underline);
        self.apply_on_delimiter = true;
    }

    fn set_mask(&mut self, mask: bool) {
        self.mask = Some(mask);
        self.apply_on_delimiter = true;
    }

    fn should_apply(&self) -> bool {
        self.apply_on_delimiter
    }

    fn mark_applied(&mut self) {
        self.apply_on_delimiter = false;
    }

    fn reset(&mut self) {
        *self = PendingAttributes::default();
    }
}

#[derive(Copy, Clone)]
pub struct Attributes {
    pub character_set: CharacterSet,
    /// set when the invoked character set was associated with its DRCS set at
    /// the time the cell was written, the content then being a character code
    /// to look up in [`Context::drcs`]
    pub drcs: bool,
    pub background: u8,
    pub foreground: u8,
    pub underline: bool, //+ caractère disjoint en mode semi-graphique
    pub blinking: bool,
    pub double_height: bool,
    pub double_width: bool,
    pub invert: bool,
    pub mask: bool,
}

impl Default for Attributes {
    fn default() -> Self {
        Self {
            character_set: CharacterSet::G0,
            drcs: false,
            background: BLACK,
            foreground: WHITE,
            underline: false,
            blinking: false,
            double_height: false,
            double_width: false,
            invert: false,
            mask: false,
        }
    }
}

impl Attributes {
    /// Returns true if the provided character is considered as a delimiter
    fn apply_pending(&mut self, character: char, pending: &mut PendingAttributes) -> bool {
        if self.character_set == CharacterSet::G1 {
            self.background = pending.background.unwrap_or(self.background);
            self.underline = pending.underline.unwrap_or(self.underline);
        }

        let mut anything_applied = false;

        if character == ' ' && pending.should_apply() {
            if let Some(background) = pending.background {
                self.background = background;
                anything_applied = true;
            }

            if let Some(underline) = pending.underline {
                self.underline = underline;
                anything_applied = true;
            }

            if let Some(mask) = pending.mask {
                self.mask = mask;
                anything_applied = true;
            }
        }

        if anything_applied {
            pending.mark_applied();
        }

        anything_applied
    }
    //todo: check when in semi-graphic mode, zone attributs are not the same
    fn copy_zone_attributes(&mut self, other: &Attributes) {
        self.background = other.background;
        self.mask = other.mask;
        self.underline = self.character_set == other.character_set && other.underline;
    }

    fn reset_zone_attributes(&mut self) {
        if self.character_set == CharacterSet::G0 {
            self.background = BLACK;
            self.underline = false;
        }

        self.mask = false;
    }

    fn reset(&mut self) {
        *self = Attributes::default();
    }
}

impl Debug for Attributes {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(
            f,
            "Attr({:?}, Background({}), Foreground({})",
            self.character_set, self.background, self.foreground
        )?;

        if self.underline {
            f.write_str(", underline")?;
        }

        if self.blinking {
            f.write_str(", blinking")?;
        }

        if self.double_height {
            f.write_str(", double height")?;
        }

        if self.double_width {
            f.write_str(", double width")?;
        }

        if self.invert {
            f.write_str(", invert")?;
        }

        if self.mask {
            f.write_str(", mask")?;
        }

        f.write_char(')')
    }
}

#[derive(Default, Copy, Clone)]
pub struct Cell {
    pub content: char,
    pub is_delimiter: bool,
    pub attributes: Attributes,
}

impl Cell {
    fn set_content(&mut self, content: char) {
        self.content = content;
    }

    fn set_delimiter(&mut self, is_delimiter: bool) {
        self.is_delimiter = is_delimiter;
    }

    fn set_attributes(&mut self, attributes: Attributes) {
        self.attributes = attributes;
    }

    fn reset(&mut self) {
        self.set_content('\0');
        self.set_delimiter(false);
        self.set_attributes(Attributes::default());
    }

    fn delimiter(background: u8) -> Self {
        let mut cell = Cell::default();
        cell.set_content(' ');
        cell.set_delimiter(true);
        cell.set_attributes(Attributes {
            character_set: CharacterSet::G1,
            background,
            foreground: BLACK,
            ..Attributes::default()
        });

        cell
    }

    fn space(attributes: Attributes, is_delimiter: bool) -> Self {
        let mut cell = Cell::default();
        cell.set_content(' ');
        cell.set_delimiter(is_delimiter);
        cell.set_attributes(attributes);

        cell
    }
}

impl Debug for Cell {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let name = if self.is_delimiter { "Delim" } else { "Cell" };

        if self.attributes.character_set == CharacterSet::G1 {
            write!(
                f,
                "{}({:#04X}, {:?})",
                name, self.content as u8, self.attributes
            )
        } else {
            write!(f, "{}('{}', {:?})", name, self.content, self.attributes)
        }
    }
}

#[derive(Debug)]
pub struct Grid {
    width: usize,
    height: usize,
    data: Vec<Cell>,
    /// The service row 0 is not part of the page memory: it never scrolls, the
    /// page functions do not reach it and clearing the screen leaves it alone.
    ///
    /// Documented on pages 32, 33 and 95.
    service_row: Vec<Cell>,
}

impl Grid {
    pub fn new(width: u8, height: u8) -> Self {
        let width = width as usize;
        let height = height as usize;

        Self {
            width,
            height,
            data: vec![Cell::delimiter(BLACK); width * height],
            service_row: vec![Cell::delimiter(BLACK); width],
        }
    }

    /// Cells of the row the given coordinate belongs to, the service row 0
    /// being held separately from the page memory
    fn row(&self, y: u8) -> &[Cell] {
        if y == 0 {
            &self.service_row
        } else {
            let start = (y as usize - 1) * self.width;
            &self.data[start..start + self.width]
        }
    }

    fn row_mut(&mut self, y: u8) -> &mut [Cell] {
        if y == 0 {
            &mut self.service_row
        } else {
            let start = (y as usize - 1) * self.width;
            &mut self.data[start..start + self.width]
        }
    }

    /// Cell at the given coordinate, row 0 being the service row.
    pub fn cell(&self, x: u8, y: u8) -> &Cell {
        self.check_coordinates(x, y);

        &self.row(y)[x as usize - 1]
    }

    /// Cell written just before the given coordinate, used by the repetition
    /// code. There is none at the very beginning of a row 0 or of the page.
    pub fn previous_cell(&self, x: u8, y: u8) -> Option<&Cell> {
        self.check_coordinates(x, y);

        if x > 1 {
            return Some(&self.row(y)[x as usize - 2]);
        }

        //the service row is not continuous with the page
        if y <= 1 {
            None
        } else {
            Some(&self.row(y - 1)[self.width - 1])
        }
    }

    pub fn cell_opt(&self, x: u8, y: u8) -> Option<&Cell> {
        if x == 0 || x > self.width as u8 || y > self.height as u8 {
            return None;
        }

        self.row(y).get(x as usize - 1)
    }

    fn cell_mut(&mut self, x: u8, y: u8) -> &mut Cell {
        self.check_coordinates(x, y);

        &mut self.row_mut(y)[x as usize - 1]
    }

    fn check_coordinates(&self, x: u8, y: u8) {
        assert!(
            x >= 1 && x <= self.width as u8,
            "Invalid x coordinate {}",
            x
        );
        assert!(y <= self.height as u8, "Invalid y coordinate {}", y);
    }

    fn reset(&mut self) {
        self.data
            .iter_mut()
            .for_each(|cell| *cell = Cell::delimiter(BLACK));
    }

    /// Moves the page by that many rows, down the screen for a negative count
    /// and up for a positive one, filling what it leaves behind with blanks.
    fn scroll(&mut self, count: i16) {
        if count == 0 {
            return;
        }

        //scrolling by more rows than the page holds only empties it
        let cells_to_scroll = (count.unsigned_abs() as usize * self.width).min(self.data.len());

        if count > 0 {
            self.data.splice(0..cells_to_scroll, vec![]);
            self.data.splice(
                self.data.len()..,
                vec![Cell::delimiter(BLACK); cells_to_scroll],
            );
        } else {
            self.data
                .splice((self.data.len() - cells_to_scroll).., vec![]);
            self.data
                .splice(0..0, vec![Cell::delimiter(BLACK); cells_to_scroll]);
        }
    }

    fn clear_before(&mut self, x: u8, y: u8) {
        self.clear_range((1, 1), (x, y));
    }

    fn clear_after(&mut self, x: u8, y: u8) {
        self.clear_range((x, y), (self.width as u8, self.height as u8));
    }

    fn clear_row(&mut self, y: u8) {
        self.clear_range((1, y), (self.width as u8, y));
    }

    fn clear_in_row_before(&mut self, x: u8, y: u8) {
        self.clear_range((1, y), (x, y));
    }

    fn clear_in_row_after(&mut self, x: u8, y: u8) {
        self.clear_range((x, y), (self.width as u8, y));
    }

    fn insert_after(&mut self, count: u8, x: u8, y: u8, attributes: Attributes) {
        let row_start = (y as usize - 1) * self.width;
        let row_end = row_start + self.width;
        let max_insert = self.width as u8 - (x - 1);
        let count = count.min(max_insert);

        if count == 0 {
            return;
        }

        let mut row = self.data[row_start..row_end].to_vec();
        let insert_at = x as usize - 1;
        row.splice(
            insert_at..insert_at,
            vec![Cell::space(attributes, false); count as usize],
        );
        row.truncate(self.width);

        self.data.splice(row_start..row_end, row);
    }

    fn delete_after(&mut self, count: u8, x: u8, y: u8, attributes: Attributes) {
        let row_start = (y as usize - 1) * self.width;
        let row_end = row_start + self.width;
        let max_delete = self.width as u8 - (x - 1);
        let count = count.min(max_delete);

        if count == 0 {
            return;
        }

        let mut row = self.data[row_start..row_end].to_vec();
        let delete_from = x as usize - 1;
        row.drain(delete_from..delete_from + count as usize);
        row.extend(std::iter::repeat_n(
            Cell::space(attributes, false),
            count as usize,
        ));
        row.truncate(self.width);

        self.data.splice(row_start..row_end, row);
    }

    fn insert_rows_after(&mut self, count: u8, y: u8) {
        //don't -1 to y because we're inserting after the given row
        let start = (y as usize) * self.width;
        self.data.splice(
            start..start,
            vec![Cell::delimiter(BLACK); count as usize * self.width],
        );
        self.data.truncate(self.width * self.height);
    }

    fn delete_rows_after(&mut self, count: u8, y: u8) {
        //don't -1 to y because we're deleting after the given row
        let start = (y as usize) * self.width;
        let end = start + count as usize * self.width;
        self.data.splice(start..end, vec![]);
        self.data
            .resize(self.width * self.height, Cell::delimiter(BLACK));
    }

    fn recalculate_row_attributes(&mut self, x: u8, y: u8) {
        let start = x as usize - 1;

        let mut attributes = if let Some(previous) = self.cell_opt(x - 1, y) {
            previous.attributes
        } else {
            //at the beginning of a row there is no zone to inherit from: a
            //delimiter carries the serial attributes it has just validated,
            //anything else starts with the default ones (p93)
            let cell = self.cell_mut(x, y);

            if !cell.is_delimiter {
                cell.attributes.reset_zone_attributes();
            }

            cell.attributes
        };

        for cell in &mut self.row_mut(y)[start..] {
            if cell.content == '\0' {
                cell.reset();
                attributes.reset_zone_attributes();
            } else if cell.is_delimiter || cell.attributes.character_set == CharacterSet::G1 {
                attributes.copy_zone_attributes(&cell.attributes);
            } else {
                cell.attributes.copy_zone_attributes(&attributes);
            }
        }
    }

    /// Clears all cells between the inclusive given coordinates
    fn clear_range(&mut self, (x1, y1): (u8, u8), (x2, y2): (u8, u8)) {
        self.apply_range((x1, y1), (x2, y2), |cell| *cell = Cell::delimiter(BLACK));
    }

    fn apply_range(&mut self, (x1, y1): (u8, u8), (x2, y2): (u8, u8), f: impl Fn(&mut Cell)) {
        self.range_mut((x1, y1), (x2, y2)).for_each(f);
    }

    fn range_mut(
        &mut self,
        (x1, y1): (u8, u8),
        (x2, y2): (u8, u8),
    ) -> impl Iterator<Item = &mut Cell> {
        let start = (y1 - 1) as usize * self.width + (x1 - 1) as usize;
        let end = (y2 - 1) as usize * self.width + (x2 - 1) as usize;

        self.data[start..=end].iter_mut()
    }
}

#[derive(Debug)]
pub struct Context {
    pub display_component: DisplayComponent,
    pub screen_width: u8,
    pub screen_height: u8,

    pub attributes: Attributes,
    pub page_mode: PageMode,
    pub cursor_x: u8,
    pub cursor_y: u8,
    pub visible_cursor: bool,
    pub ignore_sequences: bool,
    pub screen_mask: bool,
    pub insert: bool,

    /// Working modes of the keyboard, all off in the standard state the
    /// terminal powers up in (p110 and p141)
    pub keyboard_extended: bool,
    pub keyboard_cursor_keys_c0: bool,
    /// Lowercase keyboard, uppercase when off (p143)
    pub keyboard_lowercase: bool,

    /// Which module sends its data to which, in the standard local state
    /// until the server or a command says otherwise (p80 and p134)
    pub routing: Routing,

    pub grid: Grid,
    pub pending_attributes: PendingAttributes,

    /// Shapes downloaded in the G'0 and G'1 character sets
    pub drcs_g0: DrcsShapes,
    pub drcs_g1: DrcsShapes,
    /// Whether G0 and G1 are currently associated with their DRCS set instead
    /// of the base alphanumeric and semi-graphic sets
    pub drcs_g0_associated: bool,
    pub drcs_g1_associated: bool,
    /// Set the next downloaded shapes go to, G'0 by default
    drcs_header: DrcsSet,

    saved_state_for_row_zero: Option<SavedState>,

    response: Vec<u8>,
    beep: bool,
}

#[derive(Copy, Clone, Debug)]
struct SavedState {
    cursor_x: u8,
    cursor_y: u8,
    attributes: Attributes,
    pending_attributes: PendingAttributes,
}

impl Context {
    pub fn new(display_component: DisplayComponent) -> Self {
        Self {
            display_component,
            screen_width: 40,
            screen_height: 24,

            //defaults are documented page 87 and 88
            attributes: Attributes::default(),
            page_mode: PageMode::Page,
            cursor_x: 1,
            cursor_y: 1,
            visible_cursor: false,
            ignore_sequences: false,
            screen_mask: true,
            insert: false,

            keyboard_extended: false,
            keyboard_cursor_keys_c0: false,
            keyboard_lowercase: false,

            routing: Routing::standard_local(),

            grid: Grid::new(40, 24),
            pending_attributes: PendingAttributes::default(),

            drcs_g0: DrcsShapes::default(),
            drcs_g1: DrcsShapes::default(),
            drcs_g0_associated: false,
            drcs_g1_associated: false,
            drcs_header: DrcsSet::G0,

            saved_state_for_row_zero: None,

            response: Vec::new(),
            beep: false,
        }
    }

    fn consume(&mut self, sequence: &Sequence) -> Result<(), Error> {
        match sequence {
            Sequence::Incomplete => {}
            Sequence::Filtered(_) => {}
            Sequence::CancelRow => self.fill_with_spaces_to_eol(),
            //the header only selects the set the next shapes go to, the
            //transfer itself is driven by the parser
            Sequence::Drcs(Drcs::SetHeader(set)) => self.drcs_header = *set,
            Sequence::Drcs(_) => {}
            Sequence::Escaped(esc) => match esc {
                EscapedSequence::Background(color) => {
                    self.pending_attributes.set_background(*color)
                }
                EscapedSequence::Foreground(color) => self.attributes.foreground = *color,
                //CSI functions are not available in row 0, the sequence is simply
                //consumed and has no effect (p95)
                EscapedSequence::Csi(_) if self.cursor_y == 0 => {}
                EscapedSequence::Csi(csi) => match csi {
                    //these four sequences do not support wrapping and the cursor will just
                    //stop moving when it reaches the border of the screen (p94 and 95)
                    //todo: check if we need to copy zone attributes as well ? probably need to copy on all operations ?
                    Csi::MoveUp(offset) => self.move_cursor_y(-(*offset as i8), false)?,
                    Csi::MoveDown(offset) => self.move_cursor_y(*offset as i8, false)?,
                    Csi::MoveRight(offset) => self.move_cursor_x(*offset as i8, false)?,
                    Csi::MoveLeft(offset) => self.move_cursor_x(-(*offset as i8), false)?,

                    Csi::SetCursor(x, y) => {
                        self.set_cursor(*x, *y, false)?;
                    }
                    Csi::InsertRowsFromCursor(count) => {
                        self.grid.insert_rows_after(*count, self.cursor_y)
                    }
                    Csi::EraseRowsFromCursor(count) => {
                        self.grid.delete_rows_after(*count, self.cursor_y)
                    }
                    //todo: check if attributes and pending attributes are reset?
                    Csi::ClearRow => self.grid.clear_row(self.cursor_y),
                    Csi::ClearFromCursorToEos => {
                        self.grid.clear_after(self.cursor_x, self.cursor_y)
                    }
                    Csi::ClearFromSosToCursor => {
                        self.grid.clear_before(self.cursor_x, self.cursor_y)
                    }
                    Csi::ClearScreenKeepCursorPos => self.grid.reset(),
                    Csi::ClearFromCursorToEol => {
                        self.grid.clear_in_row_after(self.cursor_x, self.cursor_y)
                    }
                    Csi::ClearFromSolToCursor => {
                        self.grid.clear_in_row_before(self.cursor_x, self.cursor_y)
                    }
                    Csi::ClearAfterCursor(count) => {
                        self.grid.delete_after(
                            *count,
                            self.cursor_x,
                            self.cursor_y,
                            self.attributes,
                        );
                        self.grid.recalculate_row_attributes(1, self.cursor_y);
                    }
                    Csi::InsertFromCursor(count) => {
                        self.grid.insert_after(
                            *count,
                            self.cursor_x,
                            self.cursor_y,
                            self.attributes,
                        );
                        self.grid.recalculate_row_attributes(1, self.cursor_y);
                    }
                    Csi::StartInsert => self.insert = true,
                    Csi::EndInsert => self.insert = false,
                    _ => err!("Received incomplete CSI sequence {:?}", csi),
                },
                //size and background inversion are unusable in semi-graphic mode and the
                //terminal does not take their sequences into account (p91)
                EscapedSequence::NormalSize
                | EscapedSequence::DoubleSize
                | EscapedSequence::DoubleHeight
                | EscapedSequence::DoubleWidth
                | EscapedSequence::Invert(_)
                    if self.attributes.character_set == CharacterSet::G1 => {}
                EscapedSequence::Blink(blink) => self.attributes.blinking = *blink,
                EscapedSequence::Invert(invert) => self.attributes.invert = *invert,
                EscapedSequence::NormalSize => {
                    self.attributes.double_height = false;
                    self.attributes.double_width = false;
                }
                //the Minitel does not take double size and double height sequences into
                //account while the current position is in row 0 or 1 (p93)
                EscapedSequence::DoubleHeight | EscapedSequence::DoubleSize
                    if self.cursor_y <= 1 => {}
                EscapedSequence::DoubleHeight => self.attributes.double_height = true,
                EscapedSequence::DoubleWidth => self.attributes.double_width = true,
                EscapedSequence::DoubleSize => {
                    self.attributes.double_height = true;
                    self.attributes.double_width = true;
                }
                EscapedSequence::Underline(underline) => {
                    self.pending_attributes.set_underline(*underline)
                }
                EscapedSequence::Mask(mask) => self.pending_attributes.set_mask(*mask),
                //associating a set keeps the active attributes
                EscapedSequence::Associate(CharacterSet::G0, drcs) => {
                    self.drcs_g0_associated = *drcs
                }
                EscapedSequence::Associate(CharacterSet::G1, drcs) => {
                    self.drcs_g1_associated = *drcs
                }
                EscapedSequence::StartTransparency => self.ignore_sequences = true,
                EscapedSequence::StopTransparency => self.ignore_sequences = false,
                EscapedSequence::Filtered(_) => {}
                //only the commands affecting the screen module are acted upon, the
                //others drive the modem, the socket or the keyboard and are left
                //to the terminal (p134)
                EscapedSequence::Protocol(pro) if pro.matches(&[RESET]) => {
                    let display_component = self.display_component;
                    *self = Self::new(display_component);

                    //the reset is acknowledged towards every module (p145)
                    self.response.extend_from_slice(&[SEP, 0x5E]);
                }
                //status requests are answered by the terminal itself (p143 and p146)
                EscapedSequence::Protocol(pro) if pro.matches(&[STATE_REQUEST]) => {
                    self.answer_functional_status()
                }
                EscapedSequence::Protocol(pro) if pro.matches(&[REQ_STATUS_TERMINAL]) => {
                    self.response
                        .extend_from_slice(&[ESC, PRO2, RESP_STATUS_TERMINAL, 0]);
                }
                //keyboard working modes and their status (p141 and p142)
                EscapedSequence::Protocol(pro)
                    if pro.matches(&[START, module::KEYBOARD_RECEIVER, ETEN])
                        || pro.matches(&[STOP, module::KEYBOARD_RECEIVER, ETEN]) =>
                {
                    self.keyboard_extended = pro.matches(&[START, module::KEYBOARD_RECEIVER, ETEN]);
                    self.answer_keyboard_status();
                }
                EscapedSequence::Protocol(pro)
                    if pro.matches(&[START, module::KEYBOARD_RECEIVER, C0])
                        || pro.matches(&[STOP, module::KEYBOARD_RECEIVER, C0]) =>
                {
                    self.keyboard_cursor_keys_c0 =
                        pro.matches(&[START, module::KEYBOARD_RECEIVER, C0]);
                    self.answer_keyboard_status();
                }
                EscapedSequence::Protocol(pro)
                    if pro.matches(&[STATE_REQUEST, module::KEYBOARD_RECEIVER]) =>
                {
                    self.answer_keyboard_status();
                }
                //a routing command naming the same module on both sides blocks
                //or unblocks it instead of linking it (p135 and p136)
                EscapedSequence::Protocol(pro)
                    if matches!(pro.arguments(3), Some([ROUTING_ON | ROUTING_OFF, _, _])) =>
                {
                    let [command, receiver, sender] = pro.bytes;
                    let enabled = command == ROUTING_ON;

                    let (Some(to), Some(from)) = (
                        Module::from_receiver(receiver),
                        Module::from_sender(sender),
                    ) else {
                        err!(
                            "Unknown module in a routing command, {receiver:#04X} and {sender:#04X}"
                        );
                    };

                    if to == from {
                        self.routing.set_blocked(to, !enabled);
                    } else {
                        self.routing.set_link(to, from, enabled);
                    }

                    //the acknowledgement is the new receiver status (p136)
                    self.answer_routing_status(to, true);
                }
                EscapedSequence::Protocol(pro)
                    if matches!(pro.arguments(2), Some([ROUTING_TO, _])) =>
                {
                    let code = pro.bytes[1];

                    if let Some(module) = Module::from_receiver(code) {
                        self.answer_routing_status(module, true);
                    } else if let Some(module) = Module::from_sender(code) {
                        self.answer_routing_status(module, false);
                    } else {
                        err!("Unknown module {code:#04X} in a routing status request");
                    }
                }
                EscapedSequence::Protocol(pro)
                    if pro.matches(&[START, LOWERCASE]) || pro.matches(&[STOP, LOWERCASE]) =>
                {
                    self.keyboard_lowercase = pro.matches(&[START, LOWERCASE]);
                    self.answer_functional_status();
                }
                EscapedSequence::Protocol(pro)
                    if pro.matches(&[START, SCROLL]) || pro.matches(&[STOP, SCROLL]) =>
                {
                    self.page_mode = if pro.matches(&[START, SCROLL]) {
                        PageMode::Scroll
                    } else {
                        PageMode::Page
                    };

                    //working mode commands are acknowledged by the status of
                    //every working mode (p143)
                    self.answer_functional_status();
                }
                //switching to the mixed mode goes to 80 columns and to scrolling
                //mode, switching back to videotex returns to 40 columns (p143, p144)
                EscapedSequence::Protocol(pro) if pro.matches(&MIXTE1) => {
                    self.set_screen_format(80);
                    self.page_mode = PageMode::Scroll;
                }
                EscapedSequence::Protocol(pro) if pro.matches(&MIXTE2) => {
                    self.set_screen_format(40);
                    self.page_mode = PageMode::Page;
                }
                EscapedSequence::Protocol(_) => {}
                EscapedSequence::GetCursorPosition => {
                    self.response.push(US);
                    self.response.push(0x40 + self.cursor_y);
                    self.response.push(0x40 + self.cursor_x);
                }
                EscapedSequence::ScreenMasking(mask) => self.screen_mask = *mask,
                _ => err!("Received incomplete escaped sequence {:?}", esc),
            },
            Sequence::SetCharacterSet(set) => {
                self.attributes.character_set = *set;
                self.attributes.underline = false; //p94 todo: on peut supprimer?
                self.pending_attributes.underline = None; //p94

                //documented p91
                if self.attributes.character_set == CharacterSet::G1 {
                    self.attributes.invert = false;
                    self.attributes.double_height = false;
                    self.attributes.double_width = false;
                }
            }
            Sequence::SpecialCharacter(character) => self.print(character.to_character()?)?,
            Sequence::SimpleCharacter(character) => self.print(character.to_character()?)?,
            Sequence::SemiGraphicCharacter(character) => self.print(character.0 as char)?,
            Sequence::MoveCursor(direction) => match direction {
                Direction::Up => self.move_cursor_y(-1, true)?,
                Direction::Down => self.move_cursor_y(1, true)?,
                Direction::Right => self.move_cursor_x(1, true)?,
                Direction::Left => self.move_cursor_x(-1, true)?,
            },
            //todo: check if we should reset attributes or not
            Sequence::CarriageReturn => self.cursor_x = 1,
            Sequence::RecordSeparator => {
                self.set_cursor(1, 1, false)?;
                self.reset_attributes();
            }
            Sequence::ClearScreen => {
                self.set_cursor(1, 1, false)?;
                self.reset_screen();
            }
            Sequence::SubSection(row, column) => {
                //the only way to access row 0 documented p97
                let row = row.unwrap();
                let column = column.unwrap();

                if row == 0 && self.cursor_y != 0 {
                    self.saved_state_for_row_zero = Some(SavedState {
                        cursor_x: self.cursor_x,
                        cursor_y: self.cursor_y,
                        attributes: self.attributes,
                        pending_attributes: self.pending_attributes,
                    });
                }

                self.set_cursor(column, row, true)?;
                self.reset_attributes();
            }
            Sequence::Repeat(value) => {
                if let Some(previous_char) = self
                    .grid
                    .previous_cell(self.cursor_x, self.cursor_y)
                    .map(|cell| cell.content)
                {
                    if previous_char == '\0' {
                        err!("Tried to repeat a character but no character was present");
                    }

                    for _ in 0..value.unwrap() {
                        self.print(previous_char)?;
                    }
                } else {
                    err!("Tried to repeat a character at the beginning of the screen");
                }
            }
            Sequence::VisibleCursor(value) => self.visible_cursor = *value,
            Sequence::ErrorCharacter => self.print('\u{7F}')?,
            Sequence::Beep => self.beep = true,
        };

        Ok(())
    }

    fn set_cursor(&mut self, x: u8, y: u8, allow_row_zero: bool) -> Result<(), Error> {
        let minimum_y = if allow_row_zero { 0 } else { 1 };

        if x > self.screen_width || x < 1 || y > self.screen_height || y < minimum_y {
            err!("Tried to move cursor outside of screen ({}, {})", x, y);
        }

        self.cursor_x = x;
        self.cursor_y = y;

        //copy new position's zone attributes
        if let Some(cell) = self.grid.cell_opt(x - 1, y) {
            self.attributes.copy_zone_attributes(&cell.attributes);
        } else {
            self.attributes.reset_zone_attributes();
        }

        Ok(())
    }

    /// Moves the cursor horizontally by the given amount of characters.
    /// If the cursor reaches the end of the screen, it will wrap to the
    /// next line if `wrap` is set to `true` else it will stay at the border.
    /// This function does not allow moving in row 0 (not yet implemented, p97)
    fn move_cursor_x(&mut self, x: i8, wrap: bool) -> Result<(), Error> {
        if self.cursor_y == 0 {
            self.cursor_x = (self.cursor_x as i8 + x).clamp(1, self.screen_width as i8) as u8;
            return Ok(());
        }

        if !wrap {
            self.cursor_x = (self.cursor_x as i8 + x).clamp(1, self.screen_width as i8) as u8;
            return Ok(());
        }

        let x_translation_total = self.cursor_x as i16 + x as i16 - 1;
        let y_offset = x_translation_total.div_euclid(self.screen_width as i16);
        let new_x = x_translation_total.rem_euclid(self.screen_width as i16) + 1;
        let new_y = self.cursor_y as i16 + y_offset;

        self.cursor_x = new_x as u8;
        if self.page_mode == PageMode::Scroll {
            let to_scroll = if new_y < 1 {
                new_y - 1
            } else if new_y > self.screen_height as i16 {
                new_y - self.screen_height as i16
            } else {
                0
            };

            self.grid.scroll(to_scroll);
            self.cursor_y = new_y.clamp(1, self.screen_height as i16) as u8;
        } else {
            self.cursor_y = (new_y - 1).rem_euclid(self.screen_height as i16) as u8 + 1;
        }

        if y_offset != 0 {
            self.attributes.reset_zone_attributes();
        }

        Ok(())
    }

    /// Moves the cursor vertically by the given amount of characters.
    /// If the cursor reaches the end of the screen, it will wrap to the
    /// other side by staying in the same column if `wrap` is set to `true`
    /// else it will stay at the border.
    /// This function does not allow accessing row 0 however it should
    /// allow getting out of row 0 (not yet implemented, p97)
    fn move_cursor_y(&mut self, y: i8, wrap: bool) -> Result<(), Error> {
        if self.cursor_y == 0 {
            if y > 0 {
                self.exit_row_zero()?;
            }

            return Ok(());
        }

        if !wrap {
            self.cursor_y = (self.cursor_y as i8 + y).clamp(1, self.screen_height as i8) as u8;
            return Ok(());
        }

        let new_y = self.cursor_y as i16 + y as i16;

        if self.page_mode == PageMode::Scroll {
            //going above the first row pushes the page down, going below the
            //last one pushes it up (p34)
            let scroll_amount = if new_y < 1 {
                new_y - 1
            } else if new_y > self.screen_height as i16 {
                new_y - self.screen_height as i16
            } else {
                0
            };

            self.grid.scroll(scroll_amount);
            self.cursor_y = new_y.clamp(1, self.screen_height as i16) as u8;
        } else {
            //rows are numbered from 1, row 0 is only reachable through US
            self.cursor_y = (new_y - 1).rem_euclid(self.screen_height as i16) as u8 + 1;
        }

        self.attributes.reset_zone_attributes();

        Ok(())
    }

    fn fill_with_spaces_to_eol(&mut self) {
        let y = self.cursor_y;
        let x = self.cursor_x;
        let attributes = self.attributes;

        for column in x..=self.screen_width {
            let cell = self.grid.cell_mut(column, y);
            *cell = Cell::space(attributes, false);
        }
    }

    fn print(&mut self, character: char) -> Result<(), Error> {
        //record whether the invoked set is currently associated with its
        //downloaded set, so the cell can be rendered from the right shape
        self.attributes.drcs = match self.attributes.character_set {
            CharacterSet::G0 => self.drcs_g0_associated,
            CharacterSet::G1 => self.drcs_g1_associated,
        };

        //the page functions, insertion included, are not available in row 0 (p95)
        if self.insert && self.cursor_y > 0 {
            let width = if self.attributes.double_width { 2 } else { 1 };
            self.grid
                .insert_after(width, self.cursor_x, self.cursor_y, self.attributes);
        }

        let is_delimiter = self
            .attributes
            .apply_pending(character, &mut self.pending_attributes);

        // if self.attributes.double_width && self.cursor_x == self.screen_width {
        //     self.move_cursor_x(1, true);
        // }

        let cell = self.grid.cell_mut(self.cursor_x, self.cursor_y);
        cell.set_content(character);
        cell.set_delimiter(is_delimiter);
        cell.set_attributes(self.attributes);

        self.grid
            .recalculate_row_attributes(self.cursor_x, self.cursor_y);

        self.next(1)?;

        Ok(())
    }

    /// Moves the cursor to the right by the given amount of characters.
    /// If the cursor reaches the end of the screen, it will wrap to the next line.
    fn next(&mut self, amount: u8) -> Result<(), Error> {
        //todo: check how double width and height behave when multiline
        //todo: check zone attributes with double width and height
        let amount = if self.attributes.double_width {
            amount * 2
        } else {
            amount
        } as i8;

        self.move_cursor_x(amount, true)
    }

    /// Answers a working mode command or request with the status byte holding
    /// the state of every working mode of the modules (p143).
    fn answer_functional_status(&mut self) {
        let mut status = 0;

        if matches!(self.page_mode, PageMode::Scroll) {
            status |= STATUS_SCROLL;
        }

        if self.screen_width == 80 {
            status |= STATUS_EIGHTY_COLUMNS;
        }

        if self.keyboard_lowercase {
            status |= STATUS_LOWERCASE;
        }

        self.response
            .extend_from_slice(&[ESC, PRO2, STATE_RESPONSE, status]);
    }

    /// Answers a keyboard command or request with the keyboard status byte (p142).
    fn answer_keyboard_status(&mut self) {
        let mut status = 0;

        if self.keyboard_extended {
            status |= 0b0000_0001;
        }

        if self.keyboard_cursor_keys_c0 {
            status |= 0b0000_0100;
        }

        self.response.extend_from_slice(&[
            ESC,
            PRO3,
            STATE_RESPONSE,
            module::KEYBOARD_RECEIVER,
            status,
        ]);
    }

    /// Answers a routing command or status request with the routing status of
    /// the module, as a receiver or as a sender.
    ///
    /// Documented on page 136.
    fn answer_routing_status(&mut self, module: Module, as_receiver: bool) {
        let (code, status) = if as_receiver {
            (module.receiver(), self.routing.receiver_status(module))
        } else {
            (module.sender(), self.routing.sender_status(module))
        };

        self.response
            .extend_from_slice(&[ESC, PRO3, ROUTING_FROM, code, status]);
    }

    /// Switches between the 40 column videotex format and the 80 column mixed
    /// mode format. Changing the format clears the screen and brings the cursor
    /// back to the first position.
    ///
    /// Documented on pages 144 and 146.
    fn set_screen_format(&mut self, width: u8) {
        if self.screen_width == width {
            return;
        }

        self.screen_width = width;
        self.grid = Grid::new(width, self.screen_height);
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.saved_state_for_row_zero = None;
        self.reset_attributes();
    }

    fn reset_screen(&mut self) {
        self.grid.reset();
        self.attributes.reset();
        self.pending_attributes.reset();
        self.saved_state_for_row_zero = None;
    }

    fn reset_attributes(&mut self) {
        self.attributes.reset();
        self.pending_attributes.reset();
    }

    fn exit_row_zero(&mut self) -> Result<(), Error> {
        if let Some(saved_state) = self.saved_state_for_row_zero.take() {
            self.cursor_x = saved_state.cursor_x;
            self.cursor_y = saved_state.cursor_y;
            self.attributes = saved_state.attributes;
            self.pending_attributes = saved_state.pending_attributes;
        } else {
            self.set_cursor(1, 1, false)?;
            self.reset_attributes();
        }

        Ok(())
    }
}

/// Tracks how much of an end of transparency sequence has been received while
/// the screen module is in transparent mode.
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
enum Transparency {
    None,
    Escaped,
    /// `ESC 2/5` received, `4/0` ends transparency
    Percent,
    /// `ESC 2/F` received, `3/F` ends transparency
    Slash,
}

pub struct Parser {
    ctx: Context,
    sequence: Sequence,
    transparency: Transparency,
    download: Option<DrcsDownload>,
}

impl Parser {
    pub fn new(display_component: DisplayComponent) -> Self {
        Self {
            ctx: Context::new(display_component),
            sequence: Sequence::Incomplete,
            transparency: Transparency::None,
            download: None,
        }
    }

    pub fn ctx(&self) -> &Context {
        &self.ctx
    }

    /// Returns and clears any pending protocol response bytes.
    pub fn take_response(&mut self) -> Vec<u8> {
        mem::take(&mut self.ctx.response)
    }

    /// Returns true if there are pending protocol response bytes.
    pub fn has_response(&self) -> bool {
        !self.ctx.response.is_empty()
    }

    /// Returns true if a beep was triggered since the last call,
    /// and clears the flag.
    pub fn take_beep(&mut self) -> bool {
        mem::replace(&mut self.ctx.beep, false)
    }

    /// Consumes one byte of the stream sent to the terminal.
    ///
    /// Like the screen module of a real Minitel this never stops on a sequence it
    /// does not understand: it drops it and resynchronises (p99). The `strict`
    /// feature turns those diagnostics into errors to help debug a stream, the
    /// sequences documented as filtered out stay silent in both cases.
    pub fn consume(&mut self, byte: u8) -> Result<(), Error> {
        //no code is interpreted in transparent mode and there is no
        //resynchronisation on columns 0 and 1 either (p99)
        if self.ctx.ignore_sequences {
            self.consume_transparent(byte);
            return Ok(());
        }

        //a shape download only ends on the next US command, every other byte
        //belongs to the shapes being transferred (Minitel 2, p37)
        if self.download.is_some() {
            if byte != US {
                let shapes = match self.download.as_ref().expect("download in progress").set {
                    DrcsSet::G0 => &mut self.ctx.drcs_g0,
                    DrcsSet::G1 => &mut self.ctx.drcs_g1,
                };

                self.download
                    .as_mut()
                    .expect("download in progress")
                    .consume(byte, shapes);

                return Ok(());
            }

            self.end_download();
        }

        //NUL is a padding character that may appear at any moment, including in the
        //middle of an escape, single shot or repetition sequence (p98)
        if byte == NUL && self.sequence != Sequence::Incomplete {
            return Ok(());
        }

        //a C0 code received before the current sequence is complete makes the screen
        //module drop it and interpret that code normally (p99)
        if byte < 0x20 && byte != NUL && self.sequence != Sequence::Incomplete {
            self.sequence = Sequence::Incomplete;
        }

        let result = self.step(byte);

        if let Err(err) = result {
            self.sequence = Sequence::Incomplete;

            if cfg!(feature = "strict") {
                return Err(err);
            }

            //todo: use logging library
            eprintln!("{}", err);
        }

        Ok(())
    }

    fn step(&mut self, byte: u8) -> Result<(), Error> {
        self.sequence = self.sequence.consume(&self.ctx, byte)?;

        if self.sequence.is_complete() {
            let complete_sequence = mem::replace(&mut self.sequence, Sequence::Incomplete);
            self.ctx.consume(&complete_sequence)?;

            //US 2/3 Y hands the following bytes over to the shape downloader
            if let Sequence::Drcs(Drcs::Transfer(code)) = complete_sequence {
                self.download = Some(DrcsDownload::new(self.ctx.drcs_header, code));
            }
        }

        Ok(())
    }

    /// Ends a shape download, the shape being read staying filled with the
    /// background colour where its pixels are missing.
    fn end_download(&mut self) {
        let Some(mut download) = self.download.take() else {
            return;
        };

        let shapes = match download.set {
            DrcsSet::G0 => &mut self.ctx.drcs_g0,
            DrcsSet::G1 => &mut self.ctx.drcs_g1,
        };

        download.flush(shapes);
    }

    /// Looks for `ESC 2/5 4/0` or `ESC 2/F 3/F`, the only two sequences ending the
    /// screen transparency, and drops everything else (p99).
    fn consume_transparent(&mut self, byte: u8) {
        self.transparency = match (self.transparency, byte) {
            (Transparency::Escaped, 0x25) => Transparency::Percent,
            (Transparency::Escaped, 0x2F) => Transparency::Slash,
            (Transparency::Percent, 0x40) | (Transparency::Slash, 0x3F) => {
                self.ctx.ignore_sequences = false;
                Transparency::None
            }
            (_, ESC) => Transparency::Escaped,
            _ => Transparency::None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_character_set() {
        let ctx = Context::new(DisplayComponent::VGP2);

        assert!(!CharacterSet::supports(&ctx, 0x00));
        assert!(!CharacterSet::supports(&ctx, 0x7F));
        assert!(!CharacterSet::supports(&ctx, 0xFF));
        assert!(!CharacterSet::supports(&ctx, 0x1F));
        assert!(!CharacterSet::supports(&ctx, 0x1E));
        assert!(!CharacterSet::supports(&ctx, 0x0D));
        assert!(CharacterSet::supports(&ctx, 0x0F));
        assert!(CharacterSet::supports(&ctx, 0x0E));

        assert_eq!(CharacterSet::new(&ctx, 0x0F), Ok(CharacterSet::G0));
        assert_eq!(CharacterSet::new(&ctx, 0x0E), Ok(CharacterSet::G1));

        assert!(CharacterSet::G0.is_complete());
        assert!(CharacterSet::G1.is_complete());

        assert_eq!(
            CharacterSet::new(&ctx, SI).unwrap().consume(&ctx, 0x00),
            Err(Error::new(
                "Character set G0 does not support more bytes (0x00)"
            )),
        );

        assert_eq!(
            CharacterSet::new(&ctx, SI).unwrap().consume(&ctx, 0x0E),
            Err(Error::new(
                "Character set G0 does not support more bytes (0x0E)"
            )),
        );

        assert_eq!(
            CharacterSet::new(&ctx, SO).unwrap().consume(&ctx, 0x00),
            Err(Error::new(
                "Character set G1 does not support more bytes (0x00)"
            )),
        );

        assert_eq!(
            CharacterSet::new(&ctx, SO).unwrap().consume(&ctx, 0x0F),
            Err(Error::new(
                "Character set G1 does not support more bytes (0x0F)"
            )),
        );
    }

    #[test]
    fn test_simple_character() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.character_set = CharacterSet::G0;

        assert_eq!(SimpleCharacter::new(&ctx, 0x20), Ok(SimpleCharacter(0x20)));
        assert_eq!(SimpleCharacter::new(&ctx, 0x3F), Ok(SimpleCharacter(0x3F)));
        assert_eq!(SimpleCharacter::new(&ctx, 0x4A), Ok(SimpleCharacter(0x4A)));
        assert_eq!(SimpleCharacter::new(&ctx, 0x60), Ok(SimpleCharacter(0x60)));
        assert_eq!(SimpleCharacter::new(&ctx, 0x7F), Ok(SimpleCharacter(0x7F)));

        assert!(!SimpleCharacter::supports(&ctx, 0x00));
        assert!(!SimpleCharacter::supports(&ctx, 0x1F));
        assert!(!SimpleCharacter::supports(&ctx, 0x8A));
        assert!(SimpleCharacter::supports(&ctx, 0x20));
        assert!(SimpleCharacter::supports(&ctx, 0x7F));

        assert!(SimpleCharacter::new(&ctx, 0x20).unwrap().is_complete());
        assert!(SimpleCharacter::new(&ctx, 0x7F).unwrap().is_complete());
    }

    #[test]
    fn test_simple_character_wrong_set() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.character_set = CharacterSet::G1;

        assert!(!SimpleCharacter::supports(&ctx, 0x00));
        assert!(!SimpleCharacter::supports(&ctx, 0x1F));
        assert!(!SimpleCharacter::supports(&ctx, 0x20));
        assert!(!SimpleCharacter::supports(&ctx, 0x3F));

        assert_err!(
            SimpleCharacter::new(&ctx, 0x20),
            "Invalid simple character 0x20"
        );
        assert_err!(
            SimpleCharacter::new(&ctx, 0x7F),
            "Invalid simple character 0x7F"
        );
        assert_err!(
            SimpleCharacter::new(&ctx, 0x4A),
            "Invalid simple character 0x4A"
        );
        assert_err!(
            SimpleCharacter::new(&ctx, 0x60),
            "Invalid simple character 0x60"
        );
    }

    #[test]
    fn test_semigraphic_character() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.character_set = CharacterSet::G1;

        assert_eq!(
            SemiGraphicCharacter::new(&ctx, 0x20),
            Ok(SemiGraphicCharacter(0x20))
        );
        assert_eq!(
            SemiGraphicCharacter::new(&ctx, 0x3F),
            Ok(SemiGraphicCharacter(0x3F))
        );
        assert_eq!(
            SemiGraphicCharacter::new(&ctx, 0x60),
            Ok(SemiGraphicCharacter(0x60))
        );
        assert_eq!(
            SemiGraphicCharacter::new(&ctx, 0x5F),
            Ok(SemiGraphicCharacter(0x5F))
        );
        assert_eq!(
            SemiGraphicCharacter::new(&ctx, 0x40),
            Ok(SemiGraphicCharacter(0x60))
        );
        assert_eq!(
            SemiGraphicCharacter::new(&ctx, 0x55),
            Ok(SemiGraphicCharacter(0x75))
        );
        assert_eq!(
            SemiGraphicCharacter::new(&ctx, 0x7F),
            Ok(SemiGraphicCharacter(0x5F))
        );

        assert!(!SemiGraphicCharacter::supports(&ctx, 0x00));
        assert!(!SemiGraphicCharacter::supports(&ctx, 0x1F));
        assert!(!SemiGraphicCharacter::supports(&ctx, 0x8A));
        assert!(SemiGraphicCharacter::supports(&ctx, 0x5F));
        assert!(SemiGraphicCharacter::supports(&ctx, 0x60));
        assert!(SemiGraphicCharacter::supports(&ctx, 0x7F));

        assert!(SemiGraphicCharacter::new(&ctx, 0x20).unwrap().is_complete());
        assert!(SemiGraphicCharacter::new(&ctx, 0x7F).unwrap().is_complete());
    }

    #[test]
    fn test_semigraphic_character_wrong_set() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.character_set = CharacterSet::G0;

        assert!(!SemiGraphicCharacter::supports(&ctx, 0x00));
        assert!(!SemiGraphicCharacter::supports(&ctx, 0x1F));
        assert!(!SemiGraphicCharacter::supports(&ctx, 0x45));
        assert!(!SemiGraphicCharacter::supports(&ctx, 0x5F));
        assert!(!SemiGraphicCharacter::supports(&ctx, 0x20));
        assert!(!SemiGraphicCharacter::supports(&ctx, 0x3F));

        assert_err!(
            SemiGraphicCharacter::new(&ctx, 0x20),
            "Invalid semi-graphic character 0x20"
        );
        assert_err!(
            SemiGraphicCharacter::new(&ctx, 0x3F),
            "Invalid semi-graphic character 0x3F"
        );
        assert_err!(
            SemiGraphicCharacter::new(&ctx, 0x45),
            "Invalid semi-graphic character 0x45"
        );
        assert_err!(
            SemiGraphicCharacter::new(&ctx, 0x5F),
            "Invalid semi-graphic character 0x5F"
        );
        assert_err!(
            SemiGraphicCharacter::new(&ctx, 0x60),
            "Invalid semi-graphic character 0x60"
        );
        assert_err!(
            SemiGraphicCharacter::new(&ctx, 0x7F),
            "Invalid semi-graphic character 0x7F"
        );
    }

    #[test]
    fn test_special_character() {
        let ctx = Context::new(DisplayComponent::VGP2);

        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19),
            Ok(SpecialCharacter::Incomplete)
        );

        assert!(SpecialCharacter::supports(&ctx, 0x19));
        assert!(!SpecialCharacter::supports(&ctx, 0x1B));
        assert!(!SpecialCharacter::supports(&ctx, 0x00));
        assert!(!SpecialCharacter::supports(&ctx, 0x1F));
        assert!(!SpecialCharacter::supports(&ctx, 0x7F));

        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19),
            Ok(SpecialCharacter::Incomplete)
        );

        assert_err!(
            SpecialCharacter::new(&ctx, 0x00),
            "Invalid special character 0x00"
        );
        assert_err!(
            SpecialCharacter::new(&ctx, 0x1B),
            "Invalid special character 0x1B"
        );
        assert_err!(
            SpecialCharacter::new(&ctx, 0x1F),
            "Invalid special character 0x1F"
        );

        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, GRAVE),
            Ok(SpecialCharacter::Grave(None))
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ACUTE),
            Ok(SpecialCharacter::Acute(None))
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, CIRCUMFLEX),
            Ok(SpecialCharacter::Circumflex(None))
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, DIAERESIS),
            Ok(SpecialCharacter::Diaeresis(None))
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, CEDILLA),
            Ok(SpecialCharacter::Cedilla(None))
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, LOWER_OE),
            Ok(SpecialCharacter::LowerOE)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, UPPER_OE),
            Ok(SpecialCharacter::UpperOE)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, POUND),
            Ok(SpecialCharacter::Pound)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, DOLLAR),
            Ok(SpecialCharacter::Dollar)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, NUMBER_SIGN),
            Ok(SpecialCharacter::NumberSign)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ARROW_LEFT),
            Ok(SpecialCharacter::ArrowLeft)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ARROW_UP),
            Ok(SpecialCharacter::ArrowUp)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ARROW_RIGHT),
            Ok(SpecialCharacter::ArrowRight)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ARROW_DOWN),
            Ok(SpecialCharacter::ArrowDown)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, DEGREE),
            Ok(SpecialCharacter::Degree)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, PLUS_OR_MINUS),
            Ok(SpecialCharacter::PlusOrMinus)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, OBELUS),
            Ok(SpecialCharacter::Obelus)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ONE_QUARTER),
            Ok(SpecialCharacter::OneQuarter)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ONE_HALF),
            Ok(SpecialCharacter::OneHalf)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, THREE_QUARTERS),
            Ok(SpecialCharacter::ThreeQuarters)
        );

        assert!(!SpecialCharacter::Grave(None).is_complete());
        assert!(!SpecialCharacter::Acute(None).is_complete());
        assert!(!SpecialCharacter::Circumflex(None).is_complete());
        assert!(!SpecialCharacter::Diaeresis(None).is_complete());
        assert!(!SpecialCharacter::Cedilla(None).is_complete());
        assert!(SpecialCharacter::LowerOE.is_complete());
        assert!(SpecialCharacter::ThreeQuarters.is_complete());
    }

    #[test]
    fn test_special_character_vgp2_specific() {
        let ctx = Context::new(DisplayComponent::VGP2);
        assert_eq!(
            SpecialCharacter::Grave(None).consume(&ctx, b'a'),
            Ok(SpecialCharacter::Grave(Some(b'a')))
        );
        assert_eq!(
            SpecialCharacter::Acute(None).consume(&ctx, b'e'),
            Ok(SpecialCharacter::Acute(Some(b'e')))
        );
        assert_eq!(
            SpecialCharacter::Circumflex(None).consume(&ctx, b'o'),
            Ok(SpecialCharacter::Circumflex(Some(b'o')))
        );
        assert_eq!(
            SpecialCharacter::Diaeresis(None).consume(&ctx, b'i'),
            Ok(SpecialCharacter::Diaeresis(Some(b'i')))
        );
        assert_eq!(
            SpecialCharacter::Cedilla(None).consume(&ctx, b'c'),
            Ok(SpecialCharacter::Cedilla(Some(b'c')))
        );

        assert_err!(
            SpecialCharacter::Acute(None).consume(&ctx, b'a'),
            "Invalid character for acute accent 0x61",
        );

        assert_err!(
            SpecialCharacter::Acute(None).consume(&ctx, b'o'),
            "Invalid character for acute accent 0x6F",
        );

        assert_err!(
            SpecialCharacter::Grave(None).consume(&ctx, b'c'),
            "Invalid character for grave accent 0x63",
        );

        assert_err!(
            SpecialCharacter::Cedilla(None).consume(&ctx, b'i'),
            "Invalid character for cedilla 0x69",
        );

        assert_err!(
            SpecialCharacter::Diaeresis(None).consume(&ctx, b'a'),
            "Invalid character for diaeresis 0x61",
        );

        assert_err!(
            SpecialCharacter::Diaeresis(None).consume(&ctx, b'o'),
            "Invalid character for diaeresis 0x6F",
        );

        assert_err!(
            SpecialCharacter::Diaeresis(None).consume(&ctx, b'u'),
            "Invalid character for diaeresis 0x75",
        );

        //test characters not supported in VGP2 todo: better error message

        assert_err!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ESZETT),
            "Invalid special character 0x7B",
        );

        assert_err!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, PARAGRAPH),
            "Invalid special character 0x27",
        );
    }

    #[test]
    fn test_special_character_vgp5_specific() {
        let ctx = Context::new(DisplayComponent::VGP5);
        assert_eq!(
            SpecialCharacter::Diaeresis(None).consume(&ctx, b'a'),
            Ok(SpecialCharacter::Diaeresis(Some(b'a')))
        );
        assert_eq!(
            SpecialCharacter::Diaeresis(None).consume(&ctx, b'o'),
            Ok(SpecialCharacter::Diaeresis(Some(b'o')))
        );
        assert_eq!(
            SpecialCharacter::Diaeresis(None).consume(&ctx, b'u'),
            Ok(SpecialCharacter::Diaeresis(Some(b'u')))
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, ESZETT),
            Ok(SpecialCharacter::Eszett)
        );
        assert_eq!(
            SpecialCharacter::new(&ctx, 0x19)
                .unwrap()
                .consume(&ctx, PARAGRAPH),
            Ok(SpecialCharacter::Paragraph)
        );
    }

    #[test]
    fn test_csi() {
        let ctx = Context::new(DisplayComponent::VGP2);

        assert_eq!(Csi::new(&ctx, 0x5B), Ok(Csi::Incomplete));

        assert!(Csi::supports(&ctx, 0x5B));
        assert!(!Csi::supports(&ctx, 0x00));
        assert!(!Csi::supports(&ctx, 0x1F));

        assert!(!Csi::new(&ctx, 0x5B).unwrap().is_complete());

        assert_err!(
            Csi::new(&ctx, 0x00),
            "Unsupported or invalid CSI sequence starting with 0x00",
        );

        assert_err!(
            Csi::new(&ctx, 0x1F),
            "Unsupported or invalid CSI sequence starting with 0x1F",
        );

        assert_err!(
            Csi::new(&ctx, 0x5B).unwrap().consume(&ctx, 0x00),
            "Unsupported or invalid CSI sequence starting with 0x00",
        );

        assert_err!(
            Csi::new(&ctx, 0x5B).unwrap().consume(&ctx, 0x11),
            "Unsupported or invalid CSI sequence starting with 0x11",
        );
    }

    #[test]
    fn test_csi_move_cursor() {
        let ctx = Context::new(DisplayComponent::VGP2);

        let move_left_29 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x32)
            .unwrap()
            .consume(&ctx, 0x39)
            .unwrap()
            .consume(&ctx, 0x44)
            .unwrap();

        assert_eq!(move_left_29, Csi::MoveLeft(29));
        assert!(move_left_29.is_complete());

        let move_right_11 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x31)
            .unwrap()
            .consume(&ctx, 0x31)
            .unwrap()
            .consume(&ctx, 0x43)
            .unwrap();

        assert_eq!(move_right_11, Csi::MoveRight(11));
        assert!(move_right_11.is_complete());

        let move_up_7 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x37)
            .unwrap()
            .consume(&ctx, 0x41)
            .unwrap();

        assert_eq!(move_up_7, Csi::MoveUp(7));
        assert!(move_up_7.is_complete());

        let move_down_3 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x30)
            .unwrap()
            .consume(&ctx, 0x33)
            .unwrap()
            .consume(&ctx, 0x42)
            .unwrap();

        assert_eq!(move_down_3, Csi::MoveDown(3));
        assert!(move_down_3.is_complete());

        let move_right_1 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x31)
            .unwrap()
            .consume(&ctx, 0x43)
            .unwrap();

        assert_eq!(move_right_1, Csi::MoveRight(1));
        assert!(move_right_1.is_complete());

        let move_left_0 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x30)
            .unwrap()
            .consume(&ctx, 0x44)
            .unwrap();

        assert_eq!(move_left_0, Csi::MoveLeft(0));
        assert!(move_left_0.is_complete());

        assert_err!(
            Csi::new(&ctx, 0x5B).unwrap().consume(&ctx, 0x44),
            "Unsupported or invalid CSI sequence starting with 0x44",
        );

        assert_err!(
            Csi::new(&ctx, 0x5B).unwrap().consume(&ctx, 0x41),
            "Unsupported or invalid CSI sequence starting with 0x41",
        );
    }

    #[test]
    fn test_csi_set_cursor() {
        let ctx = Context::new(DisplayComponent::VGP2);

        let set_cursor_0_1 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x31)
            .unwrap()
            .consume(&ctx, 0x3B)
            .unwrap()
            .consume(&ctx, 0x31)
            .unwrap()
            .consume(&ctx, 0x48)
            .unwrap();

        assert_eq!(set_cursor_0_1, Csi::SetCursor(1, 1));
        assert!(set_cursor_0_1.is_complete());

        let set_cursor_1_2 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x32)
            .unwrap()
            .consume(&ctx, 0x3B)
            .unwrap()
            .consume(&ctx, 0x31)
            .unwrap()
            .consume(&ctx, 0x48)
            .unwrap();

        assert_eq!(set_cursor_1_2, Csi::SetCursor(1, 2));
        assert!(set_cursor_1_2.is_complete());

        let set_cursor_34_13 = Csi::new(&ctx, 0x5B)
            .unwrap()
            .consume(&ctx, 0x31)
            .unwrap()
            .consume(&ctx, 0x33)
            .unwrap()
            .consume(&ctx, 0x3B)
            .unwrap()
            .consume(&ctx, 0x33)
            .unwrap()
            .consume(&ctx, 0x34)
            .unwrap()
            .consume(&ctx, 0x48)
            .unwrap();

        assert_eq!(set_cursor_34_13, Csi::SetCursor(34, 13));
        assert!(set_cursor_34_13.is_complete());
    }

    #[test]
    fn test_invalid_set_cursor() {
        let ctx = Context::new(DisplayComponent::VGP2);

        assert_err!(
            Csi::new(&ctx, 0x5B)
                .unwrap()
                .consume(&ctx, 0x31)
                .unwrap()
                .consume(&ctx, 0x3B)
                .unwrap()
                .consume(&ctx, 0x48),
            "Unsupported or invalid byte 0x48 for sequence IncompleteSetCursor(None, Some(1))",
        );

        assert_err!(
            Csi::new(&ctx, 0x5B).unwrap().consume(&ctx, 0x3F),
            "Unsupported or invalid CSI sequence starting with 0x3F",
        );

        assert_err!(
            Csi::new(&ctx, 0x5B)
                .unwrap()
                .consume(&ctx, 0x31)
                .unwrap()
                .consume(&ctx, 0x3B)
                .unwrap()
                .consume(&ctx, 0x3B),
            "Unsupported or invalid byte 0x3B for sequence IncompleteSetCursor(None, Some(1))",
        );

        assert_err!(
            Csi::new(&ctx, 0x5B)
                .unwrap()
                .consume(&ctx, 0x31)
                .unwrap()
                .consume(&ctx, 0x3B)
                .unwrap()
                .consume(&ctx, 0x30)
                .unwrap()
                .consume(&ctx, 0x3B),
            "Unsupported or invalid byte 0x3B for sequence IncompleteSetCursor(Some(0), Some(1))",
        );

        assert_err!(
            Csi::new(&ctx, 0x5B)
                .unwrap()
                .consume(&ctx, 0x31)
                .unwrap()
                .consume(&ctx, 0x3B)
                .unwrap()
                .consume(&ctx, 0x31)
                .unwrap()
                .consume(&ctx, 0x48)
                .unwrap()
                .consume(&ctx, 0x48),
            "Unsupported or invalid byte 0x48 for sequence SetCursor(1, 1)",
        );
    }

    #[test]
    fn test_can_fills_line_without_moving_cursor() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        parser.ctx.cursor_x = 3;
        parser.ctx.attributes.background = BLUE;
        parser.ctx.attributes.foreground = GREEN;

        //CAN is a C0 code of its own, it is not introduced by CSI (p96)
        parser.consume(CAN).unwrap();

        assert_eq!(parser.ctx.cursor_x, 3);
        assert!(parser.ctx.grid.cell(2, 1).is_delimiter);

        for column in 3..=parser.ctx.screen_width {
            let cell = parser.ctx.grid.cell(column, 1);
            assert_eq!(cell.content, ' ');
            assert!(!cell.is_delimiter);
            assert_eq!(cell.attributes.background, parser.ctx.attributes.background);
            assert_eq!(cell.attributes.foreground, parser.ctx.attributes.foreground);
        }
    }

    #[test]
    fn test_clear_screen_uses_delimiters_and_resets_attributes() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        parser.ctx.attributes.background = BLUE;
        parser.ctx.attributes.foreground = RED;
        parser.ctx.visible_cursor = true;

        parser.consume(FF).unwrap();

        let cell = parser.ctx.grid.cell(1, 1);
        assert!(cell.is_delimiter);
        assert_eq!(cell.attributes.character_set, CharacterSet::G1);
        assert_eq!(cell.attributes.background, BLACK);
        assert_eq!(cell.attributes.foreground, BLACK);

        assert_eq!(parser.ctx.attributes.character_set, CharacterSet::G0);
        assert_eq!(parser.ctx.attributes.background, BLACK);
        assert_eq!(parser.ctx.attributes.foreground, WHITE);
        assert!(!parser.ctx.attributes.blinking);
        assert!(!parser.ctx.attributes.double_height);
        assert!(!parser.ctx.attributes.double_width);
        assert!(!parser.ctx.attributes.invert);
        assert!(!parser.ctx.attributes.mask);
        assert!(!parser.ctx.attributes.underline);
    }

    #[test]
    fn test_insert_mode_shifts_row_only() {
        let mut ctx = Context::new(DisplayComponent::VGP2);

        ctx.print('A').unwrap();
        ctx.print('B').unwrap();
        ctx.print('C').unwrap();

        ctx.set_cursor(1, 2, false).unwrap();
        ctx.print('Y').unwrap();

        ctx.set_cursor(2, 1, false).unwrap();
        ctx.insert = true;
        ctx.print('Z').unwrap();

        assert_eq!(ctx.grid.cell(1, 1).content, 'A');
        assert_eq!(ctx.grid.cell(2, 1).content, 'Z');
        assert_eq!(ctx.grid.cell(3, 1).content, 'B');
        assert_eq!(ctx.grid.cell(4, 1).content, 'C');
        assert_eq!(ctx.grid.cell(1, 2).content, 'Y');
    }

    #[test]
    fn test_delete_characters_keeps_attributes() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.foreground = RED;

        ctx.print('A').unwrap();
        ctx.print('B').unwrap();
        ctx.print('C').unwrap();
        ctx.print('D').unwrap();

        ctx.set_cursor(2, 1, false).unwrap();
        ctx.consume(&Sequence::Escaped(EscapedSequence::Csi(
            Csi::ClearAfterCursor(2),
        )))
        .unwrap();

        assert_eq!(ctx.grid.cell(1, 1).content, 'A');
        assert_eq!(ctx.grid.cell(2, 1).content, 'D');
        assert_eq!(ctx.grid.cell(ctx.screen_width - 1, 1).content, ' ');
        assert_eq!(ctx.grid.cell(ctx.screen_width, 1).content, ' ');
        assert_eq!(
            ctx.grid.cell(ctx.screen_width - 1, 1).attributes.foreground,
            RED
        );
        assert_eq!(
            ctx.grid.cell(ctx.screen_width, 1).attributes.foreground,
            RED
        );
    }

    #[test]
    fn test_move_cursor_y_wraps_in_page_mode() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.cursor_y = ctx.screen_height;

        ctx.move_cursor_y(1, true).unwrap();
        assert_eq!(ctx.cursor_y, 1);
    }

    #[test]
    fn test_record_separator_resets_attributes() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.blinking = true;
        ctx.attributes.foreground = RED;
        ctx.attributes.character_set = CharacterSet::G1;

        ctx.consume(&Sequence::RecordSeparator).unwrap();

        assert_eq!(ctx.cursor_x, 1);
        assert_eq!(ctx.cursor_y, 1);
        assert_eq!(ctx.attributes.character_set, CharacterSet::G0);
        assert_eq!(ctx.attributes.foreground, WHITE);
        assert!(!ctx.attributes.blinking);
    }

    #[test]
    fn test_ss2_in_g1_returns_error() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.character_set = CharacterSet::G1;

        assert_err!(
            SpecialCharacter::new(&ctx, SS2),
            "Special characters are not supported in G1"
        );
    }

    #[test]
    fn test_ss2_with_c0_resynchronizes() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        parser.consume(SS2).unwrap();
        parser.consume(RS).unwrap();

        assert_eq!(parser.ctx.cursor_x, 1);
        assert_eq!(parser.ctx.cursor_y, 1);
        assert_eq!(parser.ctx.attributes.character_set, CharacterSet::G0);
    }

    #[test]
    fn test_row_zero_entry_and_exit_restore_context() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        parser.ctx.cursor_x = 12;
        parser.ctx.cursor_y = 7;
        parser.ctx.attributes.foreground = RED;
        parser.ctx.attributes.background = BLUE;
        parser.ctx.pending_attributes.set_mask(true);

        parser.consume(US).unwrap();
        parser.consume(0x40).unwrap();
        parser.consume(0x45).unwrap();

        assert_eq!(parser.ctx.cursor_x, 5);
        assert_eq!(parser.ctx.cursor_y, 0);
        assert_eq!(parser.ctx.attributes.foreground, WHITE);
        assert_eq!(parser.ctx.attributes.background, BLACK);

        parser.consume(HT).unwrap();
        assert_eq!(parser.ctx.cursor_x, 6);
        assert_eq!(parser.ctx.cursor_y, 0);

        parser.consume(LF).unwrap();
        assert_eq!(parser.ctx.cursor_x, 12);
        assert_eq!(parser.ctx.cursor_y, 7);
        assert_eq!(parser.ctx.attributes.foreground, RED);
        assert_eq!(parser.ctx.attributes.background, BLUE);
        assert!(parser.ctx.pending_attributes.mask.unwrap());
    }

    #[test]
    fn test_g1_size_and_invert_sequences_are_ignored() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.attributes.character_set = CharacterSet::G1;

        for sequence in [
            EscapedSequence::DoubleWidth,
            EscapedSequence::DoubleHeight,
            EscapedSequence::DoubleSize,
            EscapedSequence::Invert(true),
        ] {
            assert_eq!(ctx.consume(&Sequence::Escaped(sequence)), Ok(()));
        }

        assert!(!ctx.attributes.double_width);
        assert!(!ctx.attributes.double_height);
        assert!(!ctx.attributes.invert);
    }

    #[test]
    fn test_repeat_without_previous_character_returns_errors() {
        let mut ctx = Context::new(DisplayComponent::VGP2);

        assert_err!(
            ctx.consume(&Sequence::Repeat(Some(3))),
            "Tried to repeat a character at the beginning of the screen"
        );
    }

    #[test]
    fn test_double_size_in_row_one_is_ignored() {
        let mut ctx = Context::new(DisplayComponent::VGP2);
        ctx.cursor_y = 1;

        assert_eq!(
            ctx.consume(&Sequence::Escaped(EscapedSequence::DoubleHeight)),
            Ok(())
        );
        assert_eq!(
            ctx.consume(&Sequence::Escaped(EscapedSequence::DoubleSize)),
            Ok(())
        );

        assert!(!ctx.attributes.double_height);
        assert!(!ctx.attributes.double_width);

        //but they apply from row 2 onwards
        ctx.cursor_y = 2;
        assert_eq!(
            ctx.consume(&Sequence::Escaped(EscapedSequence::DoubleSize)),
            Ok(())
        );
        assert!(ctx.attributes.double_height);
        assert!(ctx.attributes.double_width);
    }

    #[cfg(not(feature = "strict"))]
    #[test]
    fn test_parser_non_strict_logs_and_continues_after_invalid_sequence() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        //REP expects a count in columns 4 to 7 (p98)
        assert_eq!(parser.consume(REP), Ok(()));
        assert_eq!(parser.consume(0x20), Ok(()));
        assert_eq!(parser.consume(b'A'), Ok(()));

        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');
        assert_eq!(parser.ctx.cursor_x, 2);
    }

    #[cfg(feature = "strict")]
    #[test]
    fn test_parser_strict_returns_invalid_sequence_error() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        assert_eq!(parser.consume(REP), Ok(()));
        assert_err!(
            parser.consume(0x20),
            "Repeat sequence expects a number between 0x40 and 0x7F, got 0x20"
        );

        //sequences the specification documents as filtered out stay silent even
        //in strict mode
        assert_eq!(parser.consume(SEP), Ok(()));
        assert_eq!(parser.consume(0x41), Ok(()));
        assert_eq!(parser.consume(SS3), Ok(()));
        assert_eq!(parser.consume(0x41), Ok(()));
        assert_eq!(parser.ctx.cursor_x, 1);
    }

    #[test]
    fn test_get_cursor_position_emits_response() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        // Move cursor to a known position
        assert_eq!(parser.consume(ESC), Ok(()));
        assert_eq!(parser.consume(CSI), Ok(()));
        assert_eq!(parser.consume(0x30), Ok(())); // 0
        assert_eq!(parser.consume(0x35), Ok(())); // 5
        assert_eq!(parser.consume(0x3B), Ok(())); // ;
        assert_eq!(parser.consume(0x31), Ok(())); // 1
        assert_eq!(parser.consume(0x30), Ok(())); // 0
        assert_eq!(parser.consume(0x48), Ok(())); // H

        assert_eq!(parser.ctx().cursor_y, 5);
        assert_eq!(parser.ctx().cursor_x, 10);

        // Request cursor position (ESC 0x61)
        assert_eq!(parser.consume(ESC), Ok(()));
        assert_eq!(parser.consume(0x61), Ok(()));

        // Response should be US <row> <col>
        assert!(parser.has_response());
        let response = parser.take_response();
        assert_eq!(response, vec![US, 0x40 + 5, 0x40 + 10]);
        assert!(!parser.has_response());
    }

    #[test]
    fn test_beep_sets_flag() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        assert!(!parser.take_beep());

        assert_eq!(parser.consume(BEEP), Ok(()));
        assert!(parser.take_beep());

        // Flag should be cleared after take
        assert!(!parser.take_beep());
    }

    #[test]
    fn test_nul_is_ignored() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        assert_eq!(parser.consume(0x00), Ok(()));
        assert_eq!(parser.ctx().cursor_x, 1);
        assert_eq!(parser.ctx().cursor_y, 1);
    }

    #[test]
    fn test_sub_displays_error_character() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        assert_eq!(parser.consume(0x1A), Ok(()));

        // SUB should display the error symbol (0x7F) and advance cursor
        assert_eq!(parser.ctx().grid.cell(1, 1).content, '\u{7F}');
        assert_eq!(parser.ctx().cursor_x, 2);
    }

    #[test]
    fn test_nul_is_ignored_inside_sequences() {
        //NUL may appear at any moment, including inside an escape, single shot
        //or repetition sequence (p98)
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [ESC, NUL, FOREGROUND + RED, SS2, NUL, ACUTE, b'e'] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'é');
        assert_eq!(parser.ctx.grid.cell(1, 1).attributes.foreground, RED);

        for byte in [REP, NUL, 0x42] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.grid.cell(3, 1).content, 'é');
        assert_eq!(parser.ctx.cursor_x, 4);
    }

    #[test]
    fn test_sep_and_ss3_sequences_are_filtered() {
        //SEP X and SS3 X are ignored by the screen module (p99)
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [SEP, 0x41, SS3, 0x42, b'A'] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');
        assert_eq!(parser.ctx.cursor_x, 2);
    }

    #[test]
    fn test_filtered_escape_sequences_are_ignored() {
        //ESC 3/5 X, ESC 3/6 X, ESC 3/7 X and the ISO 2022 sequences are filtered (p99)
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [ESC, 0x35, 0x41, ESC, 0x36, 0x42, ESC, 0x37, 0x43] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        for byte in [ESC, 0x28, 0x20, 0x42] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.consume(b'A'), Ok(()));
        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');
        assert_eq!(parser.ctx.cursor_x, 2);
    }

    #[test]
    fn test_filtered_sequence_resynchronizes_on_c0() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        parser.ctx.cursor_x = 5;

        assert_eq!(parser.consume(SEP), Ok(()));
        assert_eq!(parser.consume(CR), Ok(()));

        assert_eq!(parser.ctx.cursor_x, 1);
    }

    #[test]
    fn test_screen_transparency_swallows_everything_until_the_end_sequence() {
        //ESC 2/5 starts the transparency, ESC 2/5 4/0 ends it (p99)
        let mut parser = Parser::new(DisplayComponent::VGP2);

        assert_eq!(parser.consume(ESC), Ok(()));
        assert_eq!(parser.consume(0x25), Ok(()));
        assert!(parser.ctx.ignore_sequences);

        for byte in [b'A', FF, ESC, CSI, 0x32, 0x4A, SS2, 0x41] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(parser.ctx.grid.cell(1, 1).is_delimiter);
        assert_eq!(parser.ctx.cursor_x, 1);

        assert_eq!(parser.consume(ESC), Ok(()));
        assert_eq!(parser.consume(0x25), Ok(()));
        assert_eq!(parser.consume(0x40), Ok(()));
        assert!(!parser.ctx.ignore_sequences);

        assert_eq!(parser.consume(b'A'), Ok(()));
        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');
    }

    #[test]
    fn test_screen_transparency_alternative_end_sequence() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [ESC, 0x25, b'B', ESC, 0x2F, 0x3F] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(!parser.ctx.ignore_sequences);
        assert!(parser.ctx.grid.cell(1, 1).is_delimiter);
        assert_eq!(parser.ctx.cursor_x, 1);
    }

    #[test]
    fn test_zone_attributes_survive_at_the_beginning_of_a_row() {
        //the serial attributes are validated by the space following their
        //sequence, and that delimiter defines the zone for what comes after
        //it, including when it sits in the first column (p93)
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [ESC, START_UNDERLINE, b' ', b'A', b'B'] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(parser.ctx.grid.cell(1, 1).is_delimiter);

        for column in 1..=3 {
            assert!(
                parser.ctx.grid.cell(column, 1).attributes.underline,
                "column {} should be underlined",
                column
            );
        }

        //the same holds for the background colour
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [ESC, BACKGROUND + BLUE, b' ', b'A'] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.grid.cell(1, 1).attributes.background, BLUE);
        assert_eq!(parser.ctx.grid.cell(2, 1).attributes.background, BLUE);
    }

    #[test]
    fn test_writing_in_the_service_row() {
        //row 0 is only reachable through US 4/0 X/Y (p97) and holds its own cells
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [US, 0x40, 0x41] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.cursor_y, 0);

        for byte in [b'S', b'E', b'R', b'V'] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.grid.cell(1, 0).content, 'S');
        assert_eq!(parser.ctx.grid.cell(4, 0).content, 'V');
        assert_eq!(parser.ctx.cursor_x, 5);

        //the page itself is left untouched
        assert_eq!(parser.ctx.grid.cell(1, 1).content, ' ');

        //leaving row 0 restores the previous position
        assert_eq!(parser.consume(LF), Ok(()));
        assert_eq!(parser.ctx.cursor_y, 1);
        assert_eq!(parser.ctx.cursor_x, 1);

        assert_eq!(parser.consume(b'A'), Ok(()));
        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');

        //and clearing the screen does not erase the service row
        assert_eq!(parser.consume(FF), Ok(()));
        assert_eq!(parser.ctx.grid.cell(1, 1).content, ' ');
        assert_eq!(parser.ctx.grid.cell(1, 0).content, 'S');
    }

    #[test]
    fn test_repeat_in_the_service_row() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [US, 0x40, 0x41, b'-', REP, 0x43] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        for column in 1..=4 {
            assert_eq!(parser.ctx.grid.cell(column, 0).content, '-');
        }

        assert_eq!(parser.ctx.cursor_x, 5);
    }

    #[test]
    fn test_drcs_download_follows_the_specification_example() {
        //worked example of the Minitel 2 specification page 38: the shape
        //4/4 4/3 6/0 5/0 4/4 4/1 4/0 6/8 5/1 4/4 5/0 6/8 4/4 4/X downloaded at
        //code 5/3 of G'1
        let mut parser = Parser::new(DisplayComponent::VGP5);

        //US 2/3 2/0 2/0 2/0 4/3 4/9 selects G'1
        for byte in [US, 0x23, 0x20, 0x20, 0x20, 0x43, 0x49] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.drcs_header, DrcsSet::G1);

        //US 2/3 5/3 3/0 <shape>
        for byte in [US, 0x23, 0x53, 0x30] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        let shape = [
            0x44, 0x43, 0x60, 0x50, 0x44, 0x41, 0x40, 0x68, 0x51, 0x44, 0x50, 0x68, 0x44, 0x40,
        ];

        for byte in shape {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        //any other US command ends the download
        for byte in [US, 0x41, 0x41] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        let rows = parser
            .ctx
            .drcs_g1
            .shape(0x53)
            .expect("the shape was downloaded");

        //the six low bits of each byte are concatenated from the top left corner
        let mut bits = String::new();
        for byte in shape {
            for offset in (0..6).rev() {
                bits.push(if byte >> offset & 1 == 1 { '1' } else { '0' });
            }
        }

        for (index, row) in rows.iter().enumerate() {
            let expected = u8::from_str_radix(&bits[index * 8..index * 8 + 8], 2).unwrap();
            assert_eq!(*row, expected, "row {}", index + 1);
        }

        //G'0 was left untouched
        assert_eq!(parser.ctx.drcs_g0.shape(0x53), Some(&[0; 10]));
    }

    #[test]
    fn test_drcs_shapes_go_to_consecutive_codes() {
        let mut parser = Parser::new(DisplayComponent::VGP5);

        //default header is G'0, two shapes transferred from code 2/1
        for byte in [US, 0x23, 0x21] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        //two shapes left incomplete, data bytes run from 4/0 to 7/F
        for byte in [0x30, 0x7F, 0x7F] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        for byte in [0x30, 0x40, 0x7F] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        //leaving the download completes the shape being read with background
        for byte in [US, 0x41, 0x41] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        //0x7F carries six set bits, concatenated from the top left corner
        let first = parser.ctx.drcs_g0.shape(0x21).unwrap();
        assert_eq!(first[0], 0b1111_1111);
        assert_eq!(first[1], 0b1111_0000);
        assert_eq!(first[2], 0);

        let second = parser.ctx.drcs_g0.shape(0x22).unwrap();
        assert_eq!(second[0], 0b0000_0011);
        assert_eq!(second[1], 0b1111_0000);

        //codes outside 2/1 to 7/E hold no shape
        assert_eq!(parser.ctx.drcs_g0.shape(0x20), None);
        assert_eq!(parser.ctx.drcs_g0.shape(0x7F), None);
    }

    #[test]
    fn test_drcs_set_association() {
        let mut parser = Parser::new(DisplayComponent::VGP5);

        //ESC 2/9 2/0 4/3 associates G'1 to G1 (Minitel 2, p34)
        for byte in [ESC, 0x29, 0x20, 0x43] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(parser.ctx.drcs_g1_associated);
        assert!(!parser.ctx.drcs_g0_associated);

        //a character written in G1 is then marked as a downloaded shape
        assert_eq!(parser.consume(SO), Ok(()));
        assert_eq!(parser.consume(0x53), Ok(()));
        assert!(parser.ctx.grid.cell(1, 1).attributes.drcs);
        //the code names the shape, it is not remapped the way a mosaic is
        assert_eq!(parser.ctx.grid.cell(1, 1).content as u8, 0x53);

        //ESC 2/9 6/3 goes back to the base semi-graphic set
        for byte in [ESC, 0x29, 0x63] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(!parser.ctx.drcs_g1_associated);
        assert_eq!(parser.consume(0x53), Ok(()));
        assert!(!parser.ctx.grid.cell(2, 1).attributes.drcs);
        //back on the mosaics the undocumented codes map onto 6/0 to 7/E (p101)
        assert_eq!(parser.ctx.grid.cell(2, 1).content as u8, 0x73);

        //and ESC 2/8 2/0 4/2 does the same for G0
        for byte in [ESC, 0x28, 0x20, 0x42] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(parser.ctx.drcs_g0_associated);

        for byte in [ESC, 0x28, 0x40] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(!parser.ctx.drcs_g0_associated);
    }

    #[test]
    fn test_protocol_commands_are_accepted() {
        //PRO1, PRO2 and PRO3 only differ by the number of bytes following them (p134)
        let mut parser = Parser::new(DisplayComponent::VGP2);

        let commands: [&[u8]; 8] = [
            &[ESC, PRO1, RESET],
            &[ESC, PRO1, ENQROM],
            &[ESC, PRO1, REQ_STATUS_TERMINAL],
            &[ESC, PRO2, START, LOWERCASE],
            &[ESC, PRO2, STOP, PROCEDURE],
            &[ESC, PRO2, COPY, COPY_FRENCH],
            &[ESC, PRO3, START, module::KEYBOARD_RECEIVER, ETEN],
            &[ESC, PRO3, ROUTING_OFF, module::SCREEN_RECEIVER, module::MODEM_SENDER],
        ];

        for command in commands {
            for byte in command {
                assert_eq!(parser.consume(*byte), Ok(()));
            }
        }

        assert_eq!(parser.consume(b'A'), Ok(()));
        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');
    }

    #[test]
    fn test_page_mode_wraps_between_the_first_and_the_last_row() {
        //in page mode the cursor rolls over inside the 24 rows of the page,
        //row 0 is only reachable through US (p34 and p97)
        let mut parser = Parser::new(DisplayComponent::VGP5);
        assert_eq!(parser.ctx.cursor_y, 1);

        assert_eq!(parser.consume(VT), Ok(()));
        assert_eq!(parser.ctx.cursor_y, 24);

        assert_eq!(parser.consume(LF), Ok(()));
        assert_eq!(parser.ctx.cursor_y, 1);
    }

    #[test]
    fn test_scroll_mode_pushes_the_page_up_at_the_bottom() {
        let mut parser = Parser::new(DisplayComponent::VGP5);

        for byte in [ESC, PRO2, START, SCROLL] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.take_response().is_empty(), false);
        assert_eq!(parser.consume(b'A'), Ok(()));

        //down to the last row, then once more so the page moves up a row
        for _ in 0..24 {
            assert_eq!(parser.consume(LF), Ok(()));
        }

        assert_eq!(parser.ctx.cursor_y, 24);
        assert_eq!(parser.ctx.grid.cell(1, 1).content, ' ');

        //the service row is not part of the page and does not move (p33)
        assert_eq!(parser.ctx.grid.cell(1, 0).content, ' ');
    }

    #[test]
    fn test_scroll_mode_pushes_the_page_down_at_the_top() {
        let mut parser = Parser::new(DisplayComponent::VGP5);

        for byte in [ESC, PRO2, START, SCROLL] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.consume(b'A'), Ok(()));
        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');

        //back to the first row, then once more above it
        assert_eq!(parser.consume(CR), Ok(()));
        assert_eq!(parser.consume(VT), Ok(()));

        assert_eq!(parser.ctx.cursor_y, 1);
        assert_eq!(parser.ctx.grid.cell(1, 1).content, ' ');
        assert_eq!(parser.ctx.grid.cell(1, 2).content, 'A');
    }

    #[test]
    fn test_csi_moves_neither_wrap_nor_scroll() {
        //"le deplacement du curseur par des commandes CSI est limite a 24 en
        //vertical [...] il n'y a pas de debordement d'une rangee sur l'autre
        //ni effet de rouleau par ces sequences" (p96)
        let mut parser = Parser::new(DisplayComponent::VGP5);

        for byte in [ESC, PRO2, START, SCROLL] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.consume(b'A'), Ok(()));

        for byte in [ESC, CSI, 0x34, 0x30, 0x42] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.cursor_y, 24);
        assert_eq!(parser.ctx.grid.cell(1, 1).content, 'A');
    }

    #[test]
    fn test_local_echo_is_a_routing_command() {
        //the local echo links the keyboard to the screen, PRO3 ON with the
        //screen as the receiver and the keyboard as the sender (p135)
        let mut parser = Parser::new(DisplayComponent::VGP5);
        assert!(!parser.ctx.routing.is_linked(Module::Screen, Module::Keyboard));

        for byte in [
            ESC,
            PRO3,
            ROUTING_ON,
            module::SCREEN_RECEIVER,
            module::KEYBOARD_SENDER,
        ] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(parser.ctx.routing.is_linked(Module::Screen, Module::Keyboard));

        //the acknowledgement is the new receiver status of the screen (p136)
        assert_eq!(
            parser.take_response(),
            vec![
                ESC,
                PRO3,
                ROUTING_FROM,
                module::SCREEN_RECEIVER,
                0b0100_1111,
            ]
        );

        for byte in [
            ESC,
            PRO3,
            ROUTING_OFF,
            module::SCREEN_RECEIVER,
            module::KEYBOARD_SENDER,
        ] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(!parser.ctx.routing.is_linked(Module::Screen, Module::Keyboard));
        assert_eq!(
            parser.take_response(),
            vec![
                ESC,
                PRO3,
                ROUTING_FROM,
                module::SCREEN_RECEIVER,
                0b0100_1101,
            ]
        );
    }

    #[test]
    fn test_a_module_named_twice_is_blocked() {
        //same module on both sides blocks it rather than linking it (p135)
        let mut parser = Parser::new(DisplayComponent::VGP5);
        assert!(!parser.ctx.routing.is_blocked(Module::Screen));

        for byte in [
            ESC,
            PRO3,
            ROUTING_OFF,
            module::SCREEN_RECEIVER,
            module::SCREEN_SENDER,
        ] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert!(parser.ctx.routing.is_blocked(Module::Screen));
        //the status of a blocked module has its own bit cleared
        assert_eq!(
            parser.take_response(),
            vec![
                ESC,
                PRO3,
                ROUTING_FROM,
                module::SCREEN_RECEIVER,
                0b0100_1100,
            ]
        );
    }

    #[test]
    fn test_routing_status_requests() {
        let mut parser = Parser::new(DisplayComponent::VGP5);

        //the keyboard sends to the modem and to the socket in the local state
        for byte in [ESC, PRO2, ROUTING_TO, module::KEYBOARD_SENDER] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(
            parser.take_response(),
            vec![
                ESC,
                PRO3,
                ROUTING_FROM,
                module::KEYBOARD_SENDER,
                0b0100_1110,
            ]
        );

        //and receives from nothing but itself, being unblocked
        for byte in [ESC, PRO2, ROUTING_TO, module::KEYBOARD_RECEIVER] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(
            parser.take_response(),
            vec![
                ESC,
                PRO3,
                ROUTING_FROM,
                module::KEYBOARD_RECEIVER,
                0b0100_0010,
            ]
        );
    }

    #[test]
    fn test_mixed_mode_switches_to_eighty_columns() {
        //PRO2 MIXTE1 goes to 80 columns and scrolling mode (p143 and p144)
        let mut parser = Parser::new(DisplayComponent::VGP5);
        assert_eq!(parser.consume(b'A'), Ok(()));

        for byte in [ESC, PRO2, MIXTE1[0], MIXTE1[1]] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.screen_width, 80);
        assert_eq!(parser.ctx.page_mode, PageMode::Scroll);
        assert_eq!(parser.ctx.cursor_x, 1);
        //changing the format clears the screen (p146)
        assert_eq!(parser.ctx.grid.cell(1, 1).content, ' ');

        //US can only address 63 columns, past that the CSI form is needed
        for byte in [ESC, CSI, 0x30, 0x31, 0x3B, 0x38, 0x30, 0x48] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.cursor_x, 80);
        assert_eq!(parser.consume(b'Z'), Ok(()));
        assert_eq!(parser.ctx.grid.cell(80, 1).content, 'Z');

        for byte in [ESC, PRO2, MIXTE2[0], MIXTE2[1]] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.screen_width, 40);
        assert_eq!(parser.ctx.page_mode, PageMode::Page);
    }

    #[test]
    fn test_protocol_scroll_mode_commands() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        for byte in [ESC, PRO2, START, SCROLL] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.page_mode, PageMode::Scroll);

        for byte in [ESC, PRO2, STOP, SCROLL] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.page_mode, PageMode::Page);
    }

    #[test]
    fn test_protocol_commands_are_acknowledged() {
        let mut parser = Parser::new(DisplayComponent::VGP2);

        //a working mode command is answered by the status of the modes (p143)
        for byte in [ESC, PRO2, START, SCROLL] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(
            parser.take_response(),
            vec![ESC, PRO2, STATE_RESPONSE, STATUS_SCROLL]
        );

        //and so is a status request
        for byte in [ESC, PRO1, STATE_REQUEST] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(
            parser.take_response(),
            vec![ESC, PRO2, STATE_RESPONSE, STATUS_SCROLL]
        );

        //the reset answers SEP 5/E (p145)
        for byte in [ESC, PRO1, RESET] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.take_response(), vec![SEP, 0x5E]);
    }

    #[test]
    fn test_protocol_reset_restores_defaults() {
        let mut parser = Parser::new(DisplayComponent::VGP2);
        parser.ctx.cursor_x = 10;
        parser.ctx.cursor_y = 5;
        parser.ctx.attributes.foreground = RED;

        for byte in [ESC, PRO1, RESET] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.cursor_x, 1);
        assert_eq!(parser.ctx.cursor_y, 1);
        assert_eq!(parser.ctx.attributes.foreground, WHITE);
    }

    #[test]
    fn test_csi_sequences_are_ignored_in_row_zero() {
        //CSI functions are not available in row 0 (p95)
        let mut parser = Parser::new(DisplayComponent::VGP2);

        //US 4/0 4/5 moves to row 0, column 5
        for byte in [US, 0x40, 0x45] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.cursor_y, 0);
        assert_eq!(parser.ctx.cursor_x, 5);

        for byte in [ESC, CSI, 0x30, 0x35, 0x43] {
            assert_eq!(parser.consume(byte), Ok(()));
        }

        assert_eq!(parser.ctx.cursor_y, 0);
        assert_eq!(parser.ctx.cursor_x, 5);
    }
}

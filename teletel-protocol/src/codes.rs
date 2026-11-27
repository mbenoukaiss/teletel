/// Activates the G1 character set which contains semi-graphic
/// characters. Once activated the G1 character set remains active
/// until deactivated by `SI` code. Also referred to as "Hors code"
///
/// Semi-graphic codes can be easily created using the `sg!` macro.
pub const SO: u8 = 0x0E;

/// Deactivates the G1 character set and switch back to G0.
/// Also referred to as "code"
pub const SI: u8 = 0x0F;

pub mod c0 {
    /// Padding character, ignored by the screen module wherever it appears,
    /// including in the middle of a sequence.
    ///
    /// Documented on page 98.
    pub const NUL: u8 = 0x00;
    /// Surrounds the three identification bytes of the Minitel together with `EOT`.
    ///
    /// Documented on page 138.
    pub const SOH: u8 = 0x01;
    pub const EOT: u8 = 0x04;
    /// Starts an escaping sequence
    pub const ESC: u8 = 0x1B;
    /// Introduces the codes emitted by the keyboard module. Sequences of the
    /// form `SEP X` are filtered out by the screen module.
    ///
    /// Documented on page 99.
    pub const SEP: u8 = 0x13;
    /// Activates the G2 character set
    pub const SS2: u8 = 0x19;
    /// Single shift towards G3, unused by the Minitel: `SS3 X` sequences are
    /// filtered out by the screen module.
    ///
    /// Documented on page 99.
    pub const SS3: u8 = 0x1D;
    /// Displayed as the error symbol, a filled block with the current attributes.
    ///
    /// Documented on page 99.
    pub const SUB: u8 = 0x1A;
}

/// The C1 grid which contains formatting codes like coloring
/// underlining, size, blinking etc. Each code must be
/// preceded by the ESC character (0x1B) to enable C1.
/// It is only temporarily activated for the next code that is
/// sent and must thus be sent before each C1 character.
///
/// Documented on pages 91 and 92.
pub mod c1 {
    pub const FOREGROUND: u8 = 0x40;
    pub const BACKGROUND: u8 = 0x50;

    pub const BLACK: u8 = 0x00;
    pub const RED: u8 = 0x01;
    pub const GREEN: u8 = 0x02;
    pub const YELLOW: u8 = 0x03;
    pub const BLUE: u8 = 0x04;
    pub const MAGENTA: u8 = 0x05;
    pub const CYAN: u8 = 0x06;
    pub const WHITE: u8 = 0x07;

    pub const BLACK_FOREGROUND: u8 = FOREGROUND + BLACK;
    pub const RED_FOREGROUND: u8 = FOREGROUND + RED;
    pub const GREEN_FOREGROUND: u8 = FOREGROUND + GREEN;
    pub const YELLOW_FOREGROUND: u8 = FOREGROUND + YELLOW;
    pub const BLUE_FOREGROUND: u8 = FOREGROUND + BLUE;
    pub const MAGENTA_FOREGROUND: u8 = FOREGROUND + MAGENTA;
    pub const CYAN_FOREGROUND: u8 = FOREGROUND + CYAN;
    pub const WHITE_FOREGROUND: u8 = FOREGROUND + WHITE;
    pub const BLACK_BACKGROUND: u8 = BACKGROUND + BLACK;
    pub const RED_BACKGROUND: u8 = BACKGROUND + RED;
    pub const GREEN_BACKGROUND: u8 = BACKGROUND + GREEN;
    pub const YELLOW_BACKGROUND: u8 = BACKGROUND + YELLOW;
    pub const BLUE_BACKGROUND: u8 = BACKGROUND + BLUE;
    pub const MAGENTA_BACKGROUND: u8 = BACKGROUND + MAGENTA;
    pub const CYAN_BACKGROUND: u8 = BACKGROUND + CYAN;
    pub const WHITE_BACKGROUND: u8 = BACKGROUND + WHITE;

    pub const BLINK: u8 = 0x48;
    pub const STILL: u8 = 0x49;
    pub const START_INVERT: u8 = 0x5D;
    pub const STOP_INVERT: u8 = 0x5C;
    pub const NORMAL_SIZE: u8 = 0x4C;
    pub const DOUBLE_HEIGHT: u8 = 0x4D;
    pub const DOUBLE_WIDTH: u8 = 0x4E;
    pub const DOUBLE_SIZE: u8 = 0x4F;
    pub const START_UNDERLINE: u8 = 0x5A;
    pub const STOP_UNDERLINE: u8 = 0x59;
    pub const MASK: u8 = 0x58;
    pub const UNMASK: u8 = 0x5F;
}

/// The G2 character set which contains accented and other special
/// characters. It is activated by sending the SSE (0x19) code.
/// It is only temporarily activated for the next character that is
/// sent and must thus be sent before each G2 character. This
/// character set can not be activated while the G1 character set
/// is active.
///
/// Documented on pages 88 to 90.
/// Table with the whole character set on pages 103 or 104
/// depending on the display component (VGP2/VGP5).
pub mod ss2 {
    pub const GRAVE: u8 = 0x41;
    pub const ACUTE: u8 = 0x42;
    pub const CIRCUMFLEX: u8 = 0x43;
    pub const DIAERESIS: u8 = 0x48;
    pub const CEDILLA: u8 = 0x4B;
    pub const LOWER_OE: u8 = 0x7A;
    pub const UPPER_OE: u8 = 0x6A;
    pub const ESZETT: u8 = 0x7B;
    pub const POUND: u8 = 0x23;
    pub const DOLLAR: u8 = 0x24;
    pub const NUMBER_SIGN: u8 = 0x26;
    pub const ARROW_LEFT: u8 = 0x2C;
    pub const ARROW_UP: u8 = 0x2D;
    pub const ARROW_RIGHT: u8 = 0x2E;
    pub const ARROW_DOWN: u8 = 0x2F;
    pub const PARAGRAPH: u8 = 0x27;
    pub const DEGREE: u8 = 0x30;
    pub const PLUS_OR_MINUS: u8 = 0x31;
    pub const OBELUS: u8 = 0x38;
    pub const ONE_QUARTER: u8 = 0x3C;
    pub const ONE_HALF: u8 = 0x3D;
    pub const THREE_QUARTERS: u8 = 0x3E;
}

/// Downloadable character sets of the Minitel 2, a subset of the CEPT T/TE0601
/// part 4 standard. Two sets of 94 shapes can be downloaded, G'0 which is
/// displayed with the attributes of G0 and G'1 with those of G1. Each shape is
/// an 8 by 10 pixel matrix coded on 14 bytes carrying 6 useful bits each.
///
/// Documented in the Minitel 2 specification, chapter 5 paragraph 2.3,
/// pages 34 to 38.
pub mod drcs {
    /// Second byte of every download command, after `US`
    pub const DOWNLOAD: u8 = 0x23;
    /// Shape delimiter, introduces each downloaded shape
    pub const SHAPE_DELIMITER: u8 = 0x30;
    /// Header selecting the set about to be downloaded:
    /// `US 2/3 2/0 2/0 2/0 <set> 4/9`
    pub const HEADER_PADDING: u8 = 0x20;
    pub const HEADER_G0: u8 = 0x42;
    pub const HEADER_G1: u8 = 0x43;
    pub const HEADER_END: u8 = 0x49;

    /// First and last character code a shape can be downloaded to, `SP` and
    /// `DEL` are not part of a DRCS set
    pub const FIRST_CODE: u8 = 0x21;
    pub const LAST_CODE: u8 = 0x7E;

    /// Number of bytes making up a complete shape
    pub const SHAPE_BYTES: usize = 14;
    pub const SHAPE_WIDTH: usize = 8;
    pub const SHAPE_HEIGHT: usize = 10;

    /// Set association sequences, `ESC 2/8 ...` for G0 and `ESC 2/9 ...` for G1
    pub const ASSOCIATE_G0: u8 = 0x28;
    pub const ASSOCIATE_G1: u8 = 0x29;
    /// `ESC 2/8 4/0` goes back to the base alphanumeric set
    pub const BASE_G0: u8 = 0x40;
    /// `ESC 2/9 6/3` goes back to the base semi-graphic set
    pub const BASE_G1: u8 = 0x63;
}

/// Layout codes for moving the cursor around the screen.
///
/// Documented on page 94 to 97.
pub mod layout {
    use super::*;

    pub const BS: u8 = 0x08;
    pub const HT: u8 = 0x09;
    pub const LF: u8 = 0x0A;
    pub const VT: u8 = 0x0B;
    pub const CR: u8 = 0x0D;
    pub const RS: u8 = 0x1E;
    pub const FF: u8 = 0x0C;
    pub const US: u8 = 0x1F;

    /// Fill the current line from the cursor position to the end
    /// of the line with spaces
    pub const CAN: u8 = 0x18;

    pub const CSI: u8 = 0x5B;

    /// Erase characters from the cursor position to the end of the screen
    pub const CSI_J: [u8; 3] = [ESC, CSI, 0x4A];

    /// Erase characters from the beginning of the screen to the cursor position
    pub const CSI_1_J: [u8; 4] = [ESC, CSI, 0x31, 0x4A];

    /// Erase the whole screen, does reset the cursor position
    pub const CSI_2_J: [u8; 4] = [ESC, CSI, 0x32, 0x4A];

    /// Erase characters from the cursor position to the end of the row
    pub const CSI_K: [u8; 3] = [ESC, CSI, 0x4B];

    /// Erase characters from the beginning of the row to the cursor position
    pub const CSI_1_K: [u8; 4] = [ESC, CSI, 0x31, 0x4B];

    /// Erase all characters in the current row
    pub const CSI_2_K: [u8; 4] = [ESC, CSI, 0x32, 0x4B];
}

pub mod misc {
    pub const REP: u8 = 0x12; //p98
    pub const BEEP: u8 = 0x07; //p98
    pub const CURSOR_ON: u8 = 0x11; //p99
    pub const CURSOR_OFF: u8 = 0x14; //p99
}

/// The Protocole language, which drives everything in the Minitel that is not
/// the screen itself: working modes, keyboard configuration, routing between
/// modules, modem and socket.
///
/// Commands are introduced by one of three codes depending on how many bytes
/// follow: `ESC 3/9 X` (PRO1), `ESC 3/A X Y` (PRO2) and `ESC 3/B X Y Z` (PRO3).
///
/// Documented in part 2 chapter 6, pages 134 to 146.
pub mod proto {
    pub const PRO1: u8 = 0x39;
    pub const PRO2: u8 = 0x3A;
    pub const PRO3: u8 = 0x3B;
    pub const START: u8 = 0x69;
    pub const STOP: u8 = 0x6A;
    pub const PROG: u8 = 0x6B; //p141
    pub const B300: u8 = 0x52;
    pub const B1200: u8 = 0x64;
    pub const B4800: u8 = 0x76;
    #[cfg(feature = "minitel2")]
    pub const B9600: u8 = 0x7F;
    pub const REQ_STATUS: u8 = 0x72;
    pub const RESP_STATUS: u8 = 0x73;
    pub const REQ_SPEED: u8 = 0x74; //p141
    pub const RESP_SPEED: u8 = 0x75; //p141
    /// Working modes of the modules, used with `START` and `STOP` (p143)
    pub const SCROLL: u8 = 0x43;
    pub const PROCEDURE: u8 = 0x44;
    pub const LOWERCASE: u8 = 0x45;

    pub const STATE_REQUEST: u8 = 0x72; //p143
    pub const STATE_RESPONSE: u8 = 0x73; //p143
    pub const RESET: u8 = 0x7F; //p145

    /// Keyboard working modes, used with `START` and `STOP` and the keyboard
    /// receiver code (p141)
    pub const ETEN: u8 = 0x41;
    pub const C0: u8 = 0x43;

    /// Routing between modules (p134 and p136)
    pub const ROUTING_ON: u8 = 0x61;
    pub const ROUTING_OFF: u8 = 0x60;

    /// Routing status, asked with `PRO2 TO <code>` and answered with
    /// `PRO3 FROM <code> <status>` (p136)
    pub const ROUTING_TO: u8 = 0x62;
    pub const ROUTING_FROM: u8 = 0x63;

    /// Acknowledgement broadcasting (p137)
    pub const NO_BROADCAST: u8 = 0x64;
    pub const BROADCAST: u8 = 0x65;

    /// Modem commands (p139 and p140)
    pub const DISCONNECT: u8 = 0x67;
    pub const CONNECT: u8 = 0x68;
    pub const RET1: u8 = 0x6C;
    pub const RET2: u8 = 0x6D;
    pub const ACRET: u8 = 0x6E;
    pub const OPPO: u8 = 0x6F;

    /// Terminal status, reporting the physical state of the terminal (p146)
    pub const REQ_STATUS_TERMINAL: u8 = 0x70;
    pub const RESP_STATUS_TERMINAL: u8 = 0x71;

    /// Identification of the Minitel, answered by `SOH`, three bytes and `EOT` (p138)
    pub const ENQROM: u8 = 0x7B;

    /// Screen copy towards a printer on the socket, followed by a charset code (p142)
    pub const COPY: u8 = 0x7C;
    pub const COPY_FRENCH: u8 = 0x6A;
    pub const COPY_AMERICAN: u8 = 0x6B;

    /// Standard and mode switching, each one is a two byte PRO2 command (p144)
    pub const MIXTE1: [u8; 2] = [0x32, 0x7D];
    pub const MIXTE2: [u8; 2] = [0x32, 0x7E];
    pub const TELINFO: [u8; 2] = [0x31, 0x7D];

    /// Sender and receiver code of each module, used by the routing commands.
    ///
    /// Documented on page 134.
    pub mod module {
        pub const SCREEN_SENDER: u8 = 0x50;
        pub const KEYBOARD_SENDER: u8 = 0x51;
        pub const MODEM_SENDER: u8 = 0x52;
        pub const SOCKET_SENDER: u8 = 0x53;
        pub const PHONE_SENDER: u8 = 0x54;

        pub const SCREEN_RECEIVER: u8 = 0x58;
        pub const KEYBOARD_RECEIVER: u8 = 0x59;
        pub const MODEM_RECEIVER: u8 = 0x5A;
        pub const SOCKET_RECEIVER: u8 = 0x5B;
        pub const PHONE_RECEIVER: u8 = 0x5C;
    }

    /// Kept for the sleep and wake sequences, which address the screen module
    pub const SCREEN: u8 = module::SCREEN_RECEIVER;

    /// Bits of the "status fonctionnement" byte returned by the Minitel after a
    /// working mode command. Each bit is set when the mode is active.
    ///
    /// Documented on page 143.
    pub const STATUS_LOWERCASE: u8 = 0b0000_1000;
    pub const STATUS_PCE: u8 = 0b0000_0100;
    /// Scrolling mode, the Minitel calls it "rouleau". Clear means page mode.
    pub const STATUS_SCROLL: u8 = 0b0000_0010;
    pub const STATUS_EIGHTY_COLUMNS: u8 = 0b0000_0001;
}

/// Keyboard function key codes. Each function key sends a SEP (0x13)
/// byte followed by a key-specific byte. These are the codes emitted
/// by Minitel function keys when pressed during a session.
///
/// Documented on pages 38-40 and 138-139.
pub mod keyboard {
    use super::c0::SEP;

    pub const ENVOI: [u8; 2] = [SEP, 0x41];
    pub const RETOUR: [u8; 2] = [SEP, 0x42];
    pub const REPETITION: [u8; 2] = [SEP, 0x43];
    pub const GUIDE: [u8; 2] = [SEP, 0x44];
    pub const ANNULATION: [u8; 2] = [SEP, 0x45];
    pub const SOMMAIRE: [u8; 2] = [SEP, 0x46];
    pub const CORRECTION: [u8; 2] = [SEP, 0x47];
    pub const SUITE: [u8; 2] = [SEP, 0x48];
    pub const CONNEXION_FIN: [u8; 2] = [SEP, 0x49];
}

pub use c0::*;
pub use c1::*;
pub use ss2::*;
pub use layout::*;
pub use misc::*;
pub use proto::*;

pub const SCROLL_DOWN: u8 = 0x0A; //p34
pub const SCROLL_UP: u8 = 0x0B; //p34

/// Repeats a character a given number of times. The count
/// must be between 1 and 64 or the function will panic.
/// TODO: what about 80 characters wide screens in dual mode
///
/// Documented on page 98.
#[inline(always)]
pub const fn repeat(character: u8, count: u8) -> [u8; 3] {
    assert!(count > 0);
    assert!(count <= 64);

    [character, REP, 0x40 + count - 1]
}

#[inline(always)]
pub const fn repeat_prev(count: u8) -> [u8; 2] {
    assert!(count > 0);
    assert!(count <= 64);

    [REP, 0x40 + count - 1]
}

#[inline(always)]
pub const fn to_decimal(value: u8) -> [u8; 2] {
    assert!(value <= 99);

    [0x30 + value / 10, 0x30 + value % 10]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repeat() {
        assert_eq!(repeat(b'A', 1), [b'A', 0x12, 0x40]);
        assert_eq!(repeat(b'B', 2), [b'B', 0x12, 0x41]);
        assert_eq!(repeat(b'C', 64), [b'C', 0x12, 0x7F]);
    }

    #[test]
    fn test_repeat_prev() {
        assert_eq!(repeat_prev(1), [0x12, 0x40]);
        assert_eq!(repeat_prev(2), [0x12, 0x41]);
        assert_eq!(repeat_prev(64), [0x12, 0x7F]);
    }

    #[test]
    fn test_repeat_fails() {
        assert_panics!(repeat(b'A', 0));
        assert_panics!(repeat(b'A', 65));
    }

    #[test]
    fn test_to_decimal() {
        assert_eq!(to_decimal(0), [0x30, 0x30]);
        assert_eq!(to_decimal(1), [0x30, 0x31]);
        assert_eq!(to_decimal(9), [0x30, 0x39]);
        assert_eq!(to_decimal(10), [0x31, 0x30]);
        assert_eq!(to_decimal(15), [0x31, 0x35]);
        assert_eq!(to_decimal(77), [0x37, 0x37]);
        assert_eq!(to_decimal(99), [0x39, 0x39]);
    }

    #[test]
    fn test_to_decimal_fails() {
        assert_panics!(to_decimal(100));
        assert_panics!(to_decimal(255));
    }
}

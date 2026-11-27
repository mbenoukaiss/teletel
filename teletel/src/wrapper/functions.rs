#![allow(dead_code)]

use crate::terminal::{ToTerminal, WriteableTerminal};
use crate::{declare, Error};
use std::io::Result as IoResult;
use teletel_protocol::codes::*;
#[cfg(not(feature = "minitel1b"))]
use teletel_protocol::parser::{CharacterSet, DrcsSet};

declare!(Clear, [FF]);
declare!(ClearRow, [CSI_2_K]);
declare!(ClearToEndOfScreen, [CSI_J]);
declare!(ClearToStartOfScreen, [CSI_1_J]);
declare!(ClearToEndOfRow, [CSI_K]);
declare!(ClearToStartOfRow, [CSI_1_K]);
declare!(CancelLine, [CAN]);
declare!(CursorOn, [CURSOR_ON]);
declare!(CursorOff, [CURSOR_OFF]);
declare!(Beep, [BEEP]);

/// Underlines the text in text mode and switches to "separated" blocks when in
/// semi-graphic mode. Taken into account by the Minitel only after receiving a space
/// or semi-graphic character. If you are applying this to text you should start your
/// text with a space.
pub struct Underline<T: ToTerminal>(pub T);

impl<T: ToTerminal> ToTerminal for Underline<T> {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        [ESC, START_UNDERLINE].to_terminal(term)?;
        self.0.to_terminal(term)?;
        [ESC, STOP_UNDERLINE].to_terminal(term)?;

        Ok(())
    }
}

declare!(Blink<T: ToTerminal>(pub T), |self| [ESC, BLINK, self.0, ESC, STILL]);

/// Changes the background color. Taken into account by the Minitel only after
/// receiving a space or semi-graphic character. If you are applying this to text
/// you should start your text with a space.
pub struct Background<T: ToTerminal>(pub Color, pub T);

impl<T: ToTerminal> ToTerminal for Background<T> {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        [ESC, BACKGROUND + self.0 as u8].to_terminal(term)?;
        self.1.to_terminal(term)?;
        [ESC, BACKGROUND + Color::Black as u8].to_terminal(term)?;

        Ok(())
    }
}

declare!(Foreground<T: ToTerminal>(pub Color, pub T), |self| [ESC, FOREGROUND + self.0 as u8, self.1, ESC, FOREGROUND + Color::White as u8]);
declare!(Inverted<T: ToTerminal>(pub T), |self| [ESC, START_INVERT, self.0, ESC, STOP_INVERT]);
declare!(Big<T: ToTerminal>(pub T), |self| [ESC, DOUBLE_SIZE, self.0, ESC, NORMAL_SIZE]);

/// Hides the characters inside this sequence. They will only be visible when the
/// screen gets unmasked. The screen masking is toggled by the `ScreenMasking` enum.
/// Taken into account by the Minitel only after receiving a space or semi-graphic
/// character. If you are applying this to text you should start your text with a space.
pub struct Mask<T: ToTerminal>(pub T);

impl<T: ToTerminal> ToTerminal for Mask<T> {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        [ESC, MASK].to_terminal(term)?;
        self.0.to_terminal(term)?;
        [ESC, UNMASK].to_terminal(term)?;

        Ok(())
    }
}

declare!(SemiGraphic<T: ToTerminal>(pub T), |self| [SO, self.0, SI]);

//not an ideal setup: the teletel standard provides no way to just reset the double height
//or just reset the double width, so we have to reset both, however we would want to keep
//double width when double height ends for example, so ideally this would be refactored
//to take context into account when context/parsing is implemented
declare!(Tall<T: ToTerminal>(pub T), |self| [ESC, DOUBLE_HEIGHT, self.0, ESC, NORMAL_SIZE]);
declare!(Wide<T: ToTerminal>(pub T), |self| [ESC, DOUBLE_WIDTH, self.0, ESC, NORMAL_SIZE]);

#[repr(u8)]
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
#[cfg(feature = "colors")]
pub enum Color {
    Black = BLACK,
    Blue = BLUE,
    Red = RED,
    Magenta = MAGENTA,
    Green = GREEN,
    Cyan = CYAN,
    Yellow = YELLOW,
    White = WHITE,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
#[cfg(not(feature = "colors"))]
pub enum Color {
    Black = BLACK,
    Gray40 = BLUE,
    Gray50 = RED,
    Gray60 = MAGENTA,
    Gray70 = GREEN,
    Gray80 = CYAN,
    Gray90 = YELLOW,
    White = WHITE,
}

/// Displays the given character `count` times. The character is sent once and
/// followed by `REP` and the number of repetitions, which is at most 63, so the
/// total count must fit in `1..=64`.
///
/// Documented on page 98.
pub struct Repeat<T: ToTerminal>(pub T, pub u8);

impl<T: ToTerminal> Repeat<T> {
    fn repetitions(&self) -> Result<Option<[u8; 2]>, Error> {
        if self.1 < 1 || self.1 > 64 {
            return Err(Error::InvalidArgument(format!(
                "repeat count {} is out of range 1..=64",
                self.1
            )));
        }

        //the character itself is not included in the count, a single occurrence
        //needs no REP sequence at all
        Ok(match self.1 {
            1 => None,
            count => Some([REP, 0x40 + count - 1]),
        })
    }
}

impl ToTerminal for Repeat<char> {
    #[inline(always)]
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        let repetitions = self.repetitions()?;
        self.0.to_terminal(term)?;

        if let Some(repetitions) = repetitions {
            repetitions.to_terminal(term)?;
        }

        Ok(())
    }
}

impl ToTerminal for Repeat<u8> {
    #[inline(always)]
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        let repetitions = self.repetitions()?;
        self.0.to_terminal(term)?;

        if let Some(repetitions) = repetitions {
            repetitions.to_terminal(term)?;
        }

        Ok(())
    }
}

/// Moves the cursor to the given column and row using the `US` sub-article
/// separator, which costs three bytes against the eight of [`SetCursorCsi`].
///
/// Row 0 is the service row, it can only be reached this way and it is left as
/// soon as the cursor moves down, restoring the previous position and attributes.
/// As a sub-article separator `US` also resets the serial attributes (background,
/// masking and underline), use [`SetCursorCsi`] to keep them.
///
/// Documented on pages 95 and 97.
pub struct SetCursor(pub u8, pub u8);

impl ToTerminal for SetCursor {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        check_cursor_position(self.0, self.1)?;

        [US, 0x40 + self.1, 0x40 + self.0].to_terminal(term)
    }
}

/// Moves the cursor to the given column and row using the ISO 6429 direct
/// addressing sequence `CSI Pr ; Pc H`. Unlike [`SetCursor`] it keeps the serial
/// attributes, but it takes eight bytes and cannot address the service row 0.
///
/// Documented on page 95.
pub struct SetCursorCsi(pub u8, pub u8);

impl ToTerminal for SetCursorCsi {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        check_cursor_position(self.0, self.1)?;

        if self.1 == 0 {
            return Err(Error::InvalidArgument(
                "CSI sequences are not available in row 0, use SetCursor".to_string(),
            ));
        }

        [ESC, CSI].to_terminal(term)?;
        to_decimal(self.1).to_terminal(term)?;
        0x3B.to_terminal(term)?;
        to_decimal(self.0).to_terminal(term)?;
        0x48.to_terminal(term)?;

        Ok(())
    }
}

fn check_cursor_position(column: u8, row: u8) -> Result<(), Error> {
    if column < 1 || column > 40 {
        return Err(Error::InvalidArgument(format!(
            "cursor column {} is out of range 1..=40",
            column
        )));
    }

    //row 0 is the service row, rows 1 to 24 are the page itself (p96)
    if row > 24 {
        return Err(Error::InvalidArgument(format!(
            "cursor row {} is out of range 0..=24",
            row
        )));
    }

    Ok(())
}

#[repr(u8)]
pub enum Direction {
    Up,
    Down,
    Right,
    Left,
}

pub struct MoveCursor(pub Direction, pub u8);

impl ToTerminal for MoveCursor {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        if self.1 < 5 {
            let code = match self.0 {
                Direction::Up => VT,
                Direction::Down => LF,
                Direction::Right => HT,
                Direction::Left => BS,
            };

            vec![code; self.1 as usize].to_terminal(term)
        } else {
            let direction = match self.0 {
                Direction::Up => 0x41,
                Direction::Down => 0x42,
                Direction::Right => 0x43,
                Direction::Left => 0x44,
            };

            [ESC, CSI].to_terminal(term)?;
            to_decimal(self.1).to_terminal(term)?;
            direction.to_terminal(term)?;

            Ok(())
        }
    }
}

pub struct Videotex<B: AsRef<[u8]> + ToTerminal> {
    pub data: B,
}

impl<B: AsRef<[u8]> + ToTerminal> Videotex<B> {
    pub fn new(data: B) -> Self {
        Self { data }
    }
}

impl Videotex<Vec<u8>> {
    pub fn from_path(path: &str) -> IoResult<Self> {
        Ok(Self {
            data: std::fs::read(path)?,
        })
    }
}

impl<B: AsRef<[u8]> + ToTerminal> ToTerminal for Videotex<B> {
    #[inline(always)]
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        self.data.to_terminal(term)
    }
}

/// Downloads shapes into one of the two downloadable character sets of the
/// Minitel 2, then nothing is displayed until the set is associated to G0 or G1
/// with [`AssociateCharacterSet`].
///
/// Each shape is an 8 by 10 pixel matrix given as ten rows of eight bits, the
/// most significant bit being the leftmost pixel. Shapes are written to
/// consecutive character codes starting at `first_code`, which must be in
/// `0x21..=0x7E` since `SP` and `DEL` are not part of a DRCS set.
///
/// Not available with the `minitel1b` feature.
///
/// Documented in the Minitel 2 specification, pages 34 to 38.
#[cfg(not(feature = "minitel1b"))]
pub struct DownloadDrcs<S: AsRef<[[u8; drcs::SHAPE_HEIGHT]]>> {
    pub set: DrcsSet,
    pub first_code: u8,
    pub shapes: S,
}

#[cfg(not(feature = "minitel1b"))]
impl<S: AsRef<[[u8; drcs::SHAPE_HEIGHT]]>> ToTerminal for DownloadDrcs<S> {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        let shapes = self.shapes.as_ref();

        if !(drcs::FIRST_CODE..=drcs::LAST_CODE).contains(&self.first_code) {
            return Err(Error::InvalidArgument(format!(
                "DRCS character code {:#04X} is out of range 0x21..=0x7E",
                self.first_code
            )));
        }

        let last_code = self.first_code as usize + shapes.len().saturating_sub(1);
        if last_code > drcs::LAST_CODE as usize {
            return Err(Error::InvalidArgument(format!(
                "{} shapes starting at {:#04X} do not fit in a DRCS set",
                shapes.len(),
                self.first_code
            )));
        }

        let set = match self.set {
            DrcsSet::G0 => drcs::HEADER_G0,
            DrcsSet::G1 => drcs::HEADER_G1,
        };

        let header = [
            US,
            drcs::DOWNLOAD,
            drcs::HEADER_PADDING,
            drcs::HEADER_PADDING,
            drcs::HEADER_PADDING,
            set,
            drcs::HEADER_END,
        ];

        header.to_terminal(term)?;
        [US, drcs::DOWNLOAD, self.first_code].to_terminal(term)?;

        for shape in shapes {
            drcs::SHAPE_DELIMITER.to_terminal(term)?;
            encode_drcs_shape(shape).to_terminal(term)?;
        }

        //a download only ends on the next US command, repeating the header
        //closes it without touching anything else
        header.to_terminal(term)
    }
}

/// Packs the eighty pixels of a shape into fourteen bytes carrying six bits
/// each, read from the top left corner.
#[cfg(not(feature = "minitel1b"))]
fn encode_drcs_shape(shape: &[u8; drcs::SHAPE_HEIGHT]) -> [u8; drcs::SHAPE_BYTES] {
    let mut bytes = [0x40; drcs::SHAPE_BYTES];

    for (index, row) in shape.iter().enumerate() {
        for column in 0..drcs::SHAPE_WIDTH {
            if row >> (drcs::SHAPE_WIDTH - 1 - column) & 1 == 0 {
                continue;
            }

            let bit = index * drcs::SHAPE_WIDTH + column;
            bytes[bit / 6] |= 1 << (5 - bit % 6);
        }
    }

    bytes
}

/// Associates a character set to G0 or G1, either the base alphanumeric and
/// semi-graphic sets or the downloaded ones.
///
/// Not available with the `minitel1b` feature.
///
/// Documented in the Minitel 2 specification, page 34.
#[cfg(not(feature = "minitel1b"))]
pub struct AssociateCharacterSet {
    pub set: CharacterSet,
    /// whether the downloaded set is used instead of the base one
    pub drcs: bool,
}

#[cfg(not(feature = "minitel1b"))]
impl ToTerminal for AssociateCharacterSet {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        match (self.set, self.drcs) {
            (CharacterSet::G0, false) => [ESC, drcs::ASSOCIATE_G0, drcs::BASE_G0].to_terminal(term),
            (CharacterSet::G1, false) => [ESC, drcs::ASSOCIATE_G1, drcs::BASE_G1].to_terminal(term),
            (CharacterSet::G0, true) => {
                [ESC, drcs::ASSOCIATE_G0, drcs::HEADER_PADDING, drcs::HEADER_G0].to_terminal(term)
            }
            (CharacterSet::G1, true) => {
                [ESC, drcs::ASSOCIATE_G1, drcs::HEADER_PADDING, drcs::HEADER_G1].to_terminal(term)
            }
        }
    }
}

pub enum ScreenMasking {
    On,
    Off,
}

impl ToTerminal for ScreenMasking {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        match self {
            ScreenMasking::On => [ESC, 0x23, 0x20, MASK].to_terminal(term),
            ScreenMasking::Off => [ESC, 0x23, 0x20, UNMASK].to_terminal(term),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "minitel1b"))]
    use crate::terminal::{Buffer, Contextualized};
    use crate::terminal::RawBuffer;
    use std::{env, fs};
    use teletel_derive::sg;

    #[cfg(feature = "colors")]
    const TEST_BACKGROUND_COLOR_A: Color = Color::Magenta;
    #[cfg(not(feature = "colors"))]
    const TEST_BACKGROUND_COLOR_A: Color = Color::Gray60;

    #[cfg(feature = "colors")]
    const TEST_BACKGROUND_COLOR_B: Color = Color::Yellow;
    #[cfg(not(feature = "colors"))]
    const TEST_BACKGROUND_COLOR_B: Color = Color::Gray90;

    #[cfg(feature = "colors")]
    const TEST_FOREGROUND_COLOR_A: Color = Color::Green;
    #[cfg(not(feature = "colors"))]
    const TEST_FOREGROUND_COLOR_A: Color = Color::Gray70;

    #[cfg(feature = "colors")]
    const TEST_FOREGROUND_COLOR_B: Color = Color::Blue;
    #[cfg(not(feature = "colors"))]
    const TEST_FOREGROUND_COLOR_B: Color = Color::Gray40;

    #[test]
    fn test_clear() {
        let mut data = RawBuffer::new();
        Clear.to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x0C]);
    }

    #[test]
    fn test_clear_row() {
        let mut data = RawBuffer::new();
        ClearRow.to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1B, 0x5B, 0x32, 0x4B]);
    }

    #[test]
    fn test_beep() {
        let mut data = RawBuffer::new();
        Beep.to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x07]);
    }

    #[test]
    fn test_blink() {
        let mut data = RawBuffer::new();
        Blink('A').to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1B, 0x48, b'A', 0x1B, 0x49]);

        let mut data = RawBuffer::new();
        Blink("bonjour").to_terminal(&mut data).unwrap();
        assert_eq!(
            data.data(),
            [0x1B, 0x48, b'b', b'o', b'n', b'j', b'o', b'u', b'r', 0x1B, 0x49]
        );
    }

    #[test]
    fn test_background() {
        let mut data = RawBuffer::new();
        Background(TEST_BACKGROUND_COLOR_A, b'A')
            .to_terminal(&mut data)
            .unwrap();

        assert_eq!(data.data(), [0x1B, 0x55, b'A', 0x1B, 0x50]);

        let mut data = RawBuffer::new();
        Background(TEST_BACKGROUND_COLOR_B, "bonjour")
            .to_terminal(&mut data)
            .unwrap();

        assert_eq!(
            data.data(),
            [0x1B, 0x53, b'b', b'o', b'n', b'j', b'o', b'u', b'r', 0x1B, 0x50]
        );
    }

    #[test]
    fn test_foreground() {
        let mut data = RawBuffer::new();
        Foreground(TEST_FOREGROUND_COLOR_A, b'A')
            .to_terminal(&mut data)
            .unwrap();
        assert_eq!(data.data(), [0x1B, 0x42, b'A', 0x1B, 0x47]);

        let mut data = RawBuffer::new();
        Foreground(TEST_FOREGROUND_COLOR_B, "bonjour")
            .to_terminal(&mut data)
            .unwrap();
        assert_eq!(
            data.data(),
            [0x1B, 0x44, b'b', b'o', b'n', b'j', b'o', b'u', b'r', 0x1B, 0x47]
        );
    }

    #[test]
    fn test_inverted() {
        let mut data = RawBuffer::new();
        Inverted('A').to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1B, 0x5D, b'A', 0x1B, 0x5C]);

        let mut data = RawBuffer::new();
        Inverted("bonjour").to_terminal(&mut data).unwrap();
        assert_eq!(
            data.data(),
            [0x1B, 0x5D, b'b', b'o', b'n', b'j', b'o', b'u', b'r', 0x1B, 0x5C]
        );
    }

    #[test]
    fn test_big() {
        let mut data = RawBuffer::new();
        Big('A').to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1B, 0x4F, b'A', 0x1B, 0x4C]);

        let mut data = RawBuffer::new();
        Big("bonjour").to_terminal(&mut data).unwrap();
        assert_eq!(
            data.data(),
            [0x1B, 0x4F, b'b', b'o', b'n', b'j', b'o', b'u', b'r', 0x1B, 0x4C]
        );
    }

    #[test]
    fn test_mask() {
        let mut data = RawBuffer::new();
        Mask('A').to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1B, 0x58, b'A', 0x1B, 0x5F]);

        let mut data = RawBuffer::new();
        Mask("bonjour").to_terminal(&mut data).unwrap();
        assert_eq!(
            data.data(),
            [0x1B, 0x58, b'b', b'o', b'n', b'j', b'o', b'u', b'r', 0x1B, 0x5F]
        );
    }

    #[test]
    fn test_semigraphic() {
        let mut data = RawBuffer::new();
        SemiGraphic(list![
            sg!(000000),
            sg!(000111),
            sg!(011101),
            sg!(111111),
        ])
        .to_terminal(&mut data)
        .unwrap();

        assert_eq!(data.data(), [0x0E, 0x20, 0x78, 0x6E, 0x5F, 0x0F]);
    }

    #[test]
    fn test_repeat() {
        let mut data = RawBuffer::new();
        Repeat('A', 3).to_terminal(&mut data).unwrap();

        assert_eq!(data.data(), [b'A', 0x12, 0x42]);

        let mut data = RawBuffer::new();
        Repeat(sg!(011101), 3).to_terminal(&mut data).unwrap();

        assert_eq!(data.data(), [0x6E, 0x12, 0x42]);

        //the character is not included in the count, a single one needs no REP
        let mut data = RawBuffer::new();
        Repeat('A', 1).to_terminal(&mut data).unwrap();

        assert_eq!(data.data(), [b'A']);

        let mut data = RawBuffer::new();
        Repeat('A', 64).to_terminal(&mut data).unwrap();

        assert_eq!(data.data(), [b'A', 0x12, 0x7F]);
    }

    #[test]
    fn test_repeat_fails() {
        let mut data = RawBuffer::new();
        assert!(Repeat('A', 0).to_terminal(&mut data).is_err());
        assert!(Repeat('A', 65).to_terminal(&mut data).is_err());
        assert!(Repeat(b'A', 0).to_terminal(&mut data).is_err());
    }

    #[test]
    fn test_set_cursor() {
        //US, row, column with both offset by 0x40 (p97)
        let mut data = RawBuffer::new();
        SetCursor(1, 1).to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1F, 0x41, 0x41]);

        let mut data = RawBuffer::new();
        SetCursor(2, 2).to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1F, 0x42, 0x42]);

        let mut data = RawBuffer::new();
        SetCursor(10, 20).to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1F, 0x54, 0x4A]);

        //the service row is only reachable through US (p97)
        let mut data = RawBuffer::new();
        SetCursor(39, 0).to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1F, 0x40, 0x67]);
    }

    #[test]
    fn test_set_cursor_csi() {
        let mut data = RawBuffer::new();
        SetCursorCsi(1, 1).to_terminal(&mut data).unwrap();
        assert_eq!(
            data.data(),
            [0x1B, 0x5B, 0x30, 0x31, 0x3B, 0x30, 0x31, 0x48]
        );

        let mut data = RawBuffer::new();
        SetCursorCsi(10, 20).to_terminal(&mut data).unwrap();
        assert_eq!(
            data.data(),
            [0x1B, 0x5B, 0x32, 0x30, 0x3B, 0x31, 0x30, 0x48]
        );
    }

    #[test]
    fn test_set_cursor_fails() {
        let mut data = RawBuffer::new();
        assert!(SetCursor(0, 0).to_terminal(&mut data).is_err());
        assert!(SetCursor(0, 1).to_terminal(&mut data).is_err());
        assert!(SetCursor(41, 10).to_terminal(&mut data).is_err());
        assert!(SetCursor(10, 25).to_terminal(&mut data).is_err());

        //CSI sequences are not available in row 0 (p95)
        assert!(SetCursorCsi(10, 0).to_terminal(&mut data).is_err());
    }

    #[test]
    fn test_move_cursor_small_amounts() {
        let mut data = RawBuffer::new();
        MoveCursor(Direction::Up, 1).to_terminal(&mut data).unwrap();
        MoveCursor(Direction::Down, 1)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Right, 1)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Left, 1)
            .to_terminal(&mut data)
            .unwrap();

        assert_eq!(data.data(), [0x0B, 0x0A, 0x09, 0x08]);

        let mut data = RawBuffer::new();
        MoveCursor(Direction::Up, 2).to_terminal(&mut data).unwrap();
        MoveCursor(Direction::Down, 3)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Right, 4)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Left, 4)
            .to_terminal(&mut data)
            .unwrap();

        assert_eq!(
            data.data(),
            [0x0B, 0x0B, 0x0A, 0x0A, 0x0A, 0x09, 0x09, 0x09, 0x09, 0x08, 0x08, 0x08, 0x08,]
        );
    }

    #[test]
    fn test_move_cursor_big_amounts() {
        let mut data = RawBuffer::new();
        MoveCursor(Direction::Up, 7).to_terminal(&mut data).unwrap();
        MoveCursor(Direction::Down, 8)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Right, 9)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Left, 10)
            .to_terminal(&mut data)
            .unwrap();

        assert_eq!(
            data.data(),
            [
                0x1B, 0x5B, 0x30, 0x37, 0x41, 0x1B, 0x5B, 0x30, 0x38, 0x42, 0x1B, 0x5B, 0x30, 0x39,
                0x43, 0x1B, 0x5B, 0x31, 0x30, 0x44,
            ]
        );

        let mut data = RawBuffer::new();
        MoveCursor(Direction::Up, 15)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Down, 21)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Right, 33)
            .to_terminal(&mut data)
            .unwrap();
        MoveCursor(Direction::Left, 40)
            .to_terminal(&mut data)
            .unwrap();

        assert_eq!(
            data.data(),
            [
                0x1B, 0x5B, 0x31, 0x35, 0x41, 0x1B, 0x5B, 0x32, 0x31, 0x42, 0x1B, 0x5B, 0x33, 0x33,
                0x43, 0x1B, 0x5B, 0x34, 0x30, 0x44,
            ]
        );
    }

    #[test]
    fn test_videotex() {
        let mut buf = RawBuffer::new();
        Videotex::new("bonjour").to_terminal(&mut buf).unwrap();
        assert_eq!(buf.data(), "bonjour".as_bytes());

        let mut buf = RawBuffer::new();
        Videotex::new(vec![0x01, 0x02, 0x03])
            .to_terminal(&mut buf)
            .unwrap();
        assert_eq!(buf.data(), vec![0x01, 0x02, 0x03]);

        let path = format!("{}/test_videotex.vdt", env::temp_dir().to_str().unwrap());
        fs::write(&path, "bonjour le fichier").unwrap();

        let mut buf = RawBuffer::new();
        Videotex::from_path(&path)
            .unwrap()
            .to_terminal(&mut buf)
            .unwrap();

        assert_eq!(buf.data(), "bonjour le fichier".as_bytes());

        fs::remove_file(&path).unwrap();
    }

    #[cfg(not(feature = "minitel1b"))]
    #[test]
    fn test_download_drcs_round_trip() {
        //a shape downloaded by the library must come back identical through
        //the parser, which decodes it the way a Minitel 2 does
        let shapes = [
            [0b1111_1111, 0b1000_0001, 0b1010_0101, 0b1000_0001, 0b1011_1101,
             0b1000_0001, 0b1000_0001, 0b1010_0101, 0b1001_1001, 0b1111_1111],
            [0b0001_1000, 0b0011_1100, 0b0111_1110, 0b1111_1111, 0b1111_1111,
             0b0111_1110, 0b0011_1100, 0b0001_1000, 0b0000_0000, 0b0000_0000],
        ];

        let mut buffer = Buffer::new();
        buffer
            .send(DownloadDrcs {
                set: DrcsSet::G1,
                first_code: 0x53,
                shapes,
            })
            .unwrap();

        let ctx = buffer.ctx();
        assert_eq!(ctx.drcs_g1.shape(0x53), Some(&shapes[0]));
        assert_eq!(ctx.drcs_g1.shape(0x54), Some(&shapes[1]));
        //the other set is left alone
        assert_eq!(ctx.drcs_g0.shape(0x53), Some(&[0; 10]));
    }

    #[cfg(not(feature = "minitel1b"))]
    #[test]
    fn test_drcs_shape_is_the_one_displayed() {
        //the path a terminal takes to draw a cell: the code written on screen
        //has to name the shape that was downloaded for it, with none of the
        //remapping the base semi-graphic table needs
        const HEART: [u8; 10] = [
            0b0110_0110,
            0b1111_1111,
            0b1111_1111,
            0b1111_1111,
            0b0111_1110,
            0b0011_1100,
            0b0001_1000,
            0,
            0,
            0,
        ];

        let mut buffer = Buffer::new();
        buffer
            .send(DownloadDrcs {
                set: DrcsSet::G1,
                first_code: 0x40,
                shapes: [HEART],
            })
            .unwrap();
        buffer
            .send(AssociateCharacterSet {
                set: CharacterSet::G1,
                drcs: true,
            })
            .unwrap();
        buffer.send(SemiGraphic(Repeat(0x40u8, 2))).unwrap();

        for column in 1..=2 {
            let cell = buffer.ctx().grid.cell(column, 1);

            assert!(cell.attributes.drcs, "column {column}");
            assert_eq!(
                buffer.ctx().drcs_g1.shape(cell.content as u8),
                Some(&HEART),
                "column {column}"
            );
        }
    }

    #[cfg(not(feature = "minitel1b"))]
    #[test]
    fn test_download_drcs_header_and_bytes() {
        let mut data = RawBuffer::new();
        DownloadDrcs {
            set: DrcsSet::G0,
            first_code: 0x21,
            shapes: [[0u8; 10]],
        }
        .to_terminal(&mut data)
        .unwrap();

        //US 2/3 2/0 2/0 2/0 4/2 4/9, then US 2/3 2/1, then the shape
        assert_eq!(
            data.data()[..10],
            [0x1F, 0x23, 0x20, 0x20, 0x20, 0x42, 0x49, 0x1F, 0x23, 0x21]
        );
        //an empty shape is a delimiter followed by fourteen empty data bytes
        assert_eq!(data.data()[10], 0x30);
        assert_eq!(data.data()[11..25], [0x40; 14]);
    }

    #[cfg(not(feature = "minitel1b"))]
    #[test]
    fn test_download_drcs_rejects_invalid_codes() {
        let mut data = RawBuffer::new();

        assert!(DownloadDrcs {
            set: DrcsSet::G0,
            first_code: 0x20,
            shapes: [[0u8; 10]],
        }
        .to_terminal(&mut data)
        .is_err());

        //94 shapes fit exactly, 95 do not
        assert!(DownloadDrcs {
            set: DrcsSet::G0,
            first_code: 0x7E,
            shapes: [[0u8; 10], [0u8; 10]],
        }
        .to_terminal(&mut data)
        .is_err());
    }

    #[cfg(not(feature = "minitel1b"))]
    #[test]
    fn test_associate_character_set() {
        let mut data = RawBuffer::new();
        AssociateCharacterSet {
            set: CharacterSet::G1,
            drcs: true,
        }
        .to_terminal(&mut data)
        .unwrap();
        assert_eq!(data.data(), [0x1B, 0x29, 0x20, 0x43]);

        let mut data = RawBuffer::new();
        AssociateCharacterSet {
            set: CharacterSet::G1,
            drcs: false,
        }
        .to_terminal(&mut data)
        .unwrap();
        assert_eq!(data.data(), [0x1B, 0x29, 0x63]);

        let mut data = RawBuffer::new();
        AssociateCharacterSet {
            set: CharacterSet::G0,
            drcs: true,
        }
        .to_terminal(&mut data)
        .unwrap();
        assert_eq!(data.data(), [0x1B, 0x28, 0x20, 0x42]);

        let mut data = RawBuffer::new();
        AssociateCharacterSet {
            set: CharacterSet::G0,
            drcs: false,
        }
        .to_terminal(&mut data)
        .unwrap();
        assert_eq!(data.data(), [0x1B, 0x28, 0x40]);
    }

    #[test]
    fn test_screen_masking() {
        let mut data = RawBuffer::new();
        ScreenMasking::On.to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1B, 0x23, 0x20, 0x58]);

        let mut data = RawBuffer::new();
        ScreenMasking::Off.to_terminal(&mut data).unwrap();
        assert_eq!(data.data(), [0x1B, 0x23, 0x20, 0x5F]);
    }
}

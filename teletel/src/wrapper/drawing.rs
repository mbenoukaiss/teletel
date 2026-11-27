use crate::functions::{Direction, MoveCursor, Repeat, SemiGraphic};
use crate::terminal::{ToTerminal, WriteableTerminal};
use crate::Error;
use teletel_protocol::codes::{SI, SO};

/// Draws a horizontal line of that width from the cursor to the right
pub struct HLine(pub u8, pub u8);

impl HLine {
    pub const FULL: u8 = 0b111;
    pub const TOP: u8 = 0b100;
    pub const MID: u8 = 0b010;
    pub const BOT: u8 = 0b001;
}

impl ToTerminal for HLine {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        if self.0 < 1 || self.0 > 40 {
            return Err(Error::InvalidArgument(format!("HLine width {} is out of range 1..=40", self.0)));
        }

        let mut character = 0x00;

        if self.1 & HLine::TOP != 0 {
            character |= sg!(110000);
        }

        if self.1 & HLine::MID != 0 {
            character |= sg!(001100);
        }

        if self.1 & HLine::BOT != 0 {
            character |= sg!(000011);
        }

        SemiGraphic(Repeat(character, self.0)).to_terminal(term)
    }
}

/// Draws a vertical line of that height from the cursor down. A line running
/// past row 24 wraps around to the first row rather than being cut off.
pub struct VLine(pub u8, pub u8);

impl VLine {
    pub const FULL: u8 = 0b11;
    pub const LEFT: u8 = 0b10;
    pub const RIGHT: u8 = 0b01;
}

impl ToTerminal for VLine {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        if self.0 < 1 || self.0 > 24 {
            return Err(Error::InvalidArgument(format!("VLine height {} is out of range 1..=24", self.0)));
        }

        let mut character = 0x00;

        if self.1 & VLine::LEFT != 0 {
            character |= sg!(101010);
        }

        if self.1 & VLine::RIGHT != 0 {
            character |= sg!(010101);
        }

        SO.to_terminal(term)?;

        for _ in 0..self.0 {
            character.to_terminal(term)?;
            MoveCursor(Direction::Down, 1).to_terminal(term)?;
            MoveCursor(Direction::Left, 1).to_terminal(term)?;
        }

        SI.to_terminal(term)?;

        Ok(())
    }
}

/// Draws the outline of a rectangle of that width, height and style, with its
/// top left corner at the cursor.
///
/// Like the other components it walks the screen with relative moves, so a
/// rectangle running past row 24 wraps around to the first row rather than
/// being cut off.
pub struct RectangleOutline(pub u8, pub u8, pub u8);

impl RectangleOutline {
    pub const FULL: u8 = 0b11;
    pub const OUT: u8 = 0b10;
    pub const IN: u8 = 0b01;
}

impl ToTerminal for RectangleOutline {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        if self.0 < 2 || self.0 > 40 {
            return Err(Error::InvalidArgument(format!("RectangleOutline width {} is out of range 2..=40", self.0)));
        }
        if self.1 < 2 || self.1 > 24 {
            return Err(Error::InvalidArgument(format!("RectangleOutline height {} is out of range 2..=24", self.1)));
        }

        let character_set = RectangleOutlineCharacterSet::new(self.2)?;

        //a rectangle two columns wide is made of its corners alone, with no
        //line to repeat between them
        let line_width = self.0 - 2;

        SO.to_terminal(term)?;
        character_set.top_left_corner.to_terminal(term)?;
        if line_width > 0 {
            Repeat(character_set.top_line, line_width).to_terminal(term)?;
        }
        character_set.top_right_corner.to_terminal(term)?;

        for _ in 0..(self.1 - 2) {
            MoveCursor(Direction::Down, 1).to_terminal(term)?;
            MoveCursor(Direction::Left, 1).to_terminal(term)?;
            character_set.right_line.to_terminal(term)?;
        }

        MoveCursor(Direction::Down, 1).to_terminal(term)?;
        MoveCursor(Direction::Left, 1).to_terminal(term)?;
        character_set.bottom_right_corner.to_terminal(term)?;

        MoveCursor(Direction::Left, line_width + 1).to_terminal(term)?;
        if line_width > 0 {
            Repeat(character_set.bottom_line, line_width).to_terminal(term)?;
        }
        MoveCursor(Direction::Left, line_width + 1).to_terminal(term)?;
        character_set.bottom_left_corner.to_terminal(term)?;

        MoveCursor(Direction::Up, self.1 - 1).to_terminal(term)?;

        for _ in 0..self.1 - 2 {
            MoveCursor(Direction::Down, 1).to_terminal(term)?;
            MoveCursor(Direction::Left, 1).to_terminal(term)?;
            character_set.left_line.to_terminal(term)?;
        }

        SI.to_terminal(term)?;

        Ok(())
    }
}

struct RectangleOutlineCharacterSet {
    top_left_corner: u8,
    top_right_corner: u8,
    bottom_left_corner: u8,
    bottom_right_corner: u8,
    top_line: u8,
    bottom_line: u8,
    left_line: u8,
    right_line: u8,
}

impl RectangleOutlineCharacterSet {
    pub fn new(settings: u8) -> Result<RectangleOutlineCharacterSet, Error> {
        Ok(match settings {
            RectangleOutline::FULL => RectangleOutlineCharacterSet {
                top_left_corner: sg!(111111),
                top_right_corner: sg!(111111),
                bottom_left_corner: sg!(111111),
                bottom_right_corner: sg!(111111),
                top_line: sg!(111111),
                bottom_line: sg!(111111),
                left_line: sg!(111111),
                right_line: sg!(111111),
            },
            RectangleOutline::OUT => RectangleOutlineCharacterSet {
                top_left_corner: sg!(111010),
                top_right_corner: sg!(110101),
                bottom_left_corner: sg!(101011),
                bottom_right_corner: sg!(010111),
                top_line: sg!(110000),
                bottom_line: sg!(000011),
                left_line: sg!(101010),
                right_line: sg!(010101),
            },
            RectangleOutline::IN => RectangleOutlineCharacterSet {
                top_left_corner: sg!(000001),
                top_right_corner: sg!(000010),
                bottom_left_corner: sg!(010000),
                bottom_right_corner: sg!(100000),
                top_line: sg!(000011),
                bottom_line: sg!(110000),
                left_line: sg!(010101),
                right_line: sg!(101010),
            },
            invalid => return Err(Error::InvalidArgument(format!("invalid rectangle outline setting: {}", invalid))),
        })
    }
}

/// Fills a rectangle of that width and height with the full block, starting
/// at the cursor. A rectangle running past row 24 wraps around to the first
/// row rather than being cut off.
pub struct FilledRectangle(pub u8, pub u8);

impl ToTerminal for FilledRectangle {
    fn to_terminal(&self, term: &mut dyn WriteableTerminal) -> Result<(), Error> {
        if self.0 < 1 || self.0 > 40 {
            return Err(Error::InvalidArgument(format!("FilledRectangle width {} is out of range 1..=40", self.0)));
        }
        if self.1 < 1 || self.1 > 24 {
            return Err(Error::InvalidArgument(format!("FilledRectangle height {} is out of range 1..=24", self.1)));
        }

        SO.to_terminal(term)?;
        Repeat(sg!(111111), self.0).to_terminal(term)?;

        for _ in 0..self.1 - 1 {
            MoveCursor(Direction::Down, 1).to_terminal(term)?;
            MoveCursor(Direction::Left, self.0).to_terminal(term)?;
            Repeat(sg!(111111), self.0).to_terminal(term)?;
        }

        SI.to_terminal(term)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::functions::SetCursor;
    use crate::terminal::{Buffer, Contextualized};
    use teletel_protocol::parser::CharacterSet;

    /// Draws the component with its top left corner at that position and gives
    /// back the screen it produced
    fn draw(column: u8, row: u8, component: impl ToTerminal) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.send(SetCursor(column, row)).unwrap();
        buffer.send(component).unwrap();
        buffer
    }

    /// The semi-graphic character drawn in that cell, if any: an untouched
    /// cell holds a delimiter, which is a space of the current background
    fn character(buffer: &Buffer, column: u8, row: u8) -> Option<u8> {
        let cell = buffer.ctx().grid.cell(column, row);

        (!cell.is_delimiter && cell.attributes.character_set == CharacterSet::G1)
            .then_some(cell.content as u8)
    }

    #[test]
    fn an_horizontal_line_fills_its_width() {
        let buffer = draw(3, 5, HLine(4, HLine::MID));

        assert_eq!(character(&buffer, 2, 5), None);
        for column in 3..=6 {
            assert_eq!(character(&buffer, column, 5), Some(sg!(001100)));
        }
        assert_eq!(character(&buffer, 7, 5), None);
    }

    #[test]
    fn a_vertical_line_fills_its_height() {
        let buffer = draw(3, 5, VLine(4, VLine::LEFT));

        assert_eq!(character(&buffer, 3, 4), None);
        for row in 5..=8 {
            assert_eq!(character(&buffer, 3, row), Some(sg!(101010)));
        }
        assert_eq!(character(&buffer, 3, 9), None);
    }

    #[test]
    fn a_filled_rectangle_covers_every_cell() {
        let buffer = draw(2, 3, FilledRectangle(3, 2));

        for row in 3..=4 {
            for column in 2..=4 {
                assert_eq!(
                    character(&buffer, column, row),
                    Some(sg!(111111)),
                    "cell {column},{row}"
                );
            }
        }

        assert_eq!(character(&buffer, 5, 3), None);
        assert_eq!(character(&buffer, 2, 5), None);
    }

    #[test]
    fn a_filled_rectangle_reaching_the_last_column_stays_on_its_rows() {
        //writing in column 40 moves the cursor to the next row, which the
        //component has to come back from (p96)
        let buffer = draw(38, 3, FilledRectangle(3, 3));

        for row in 3..=5 {
            for column in 38..=40 {
                assert_eq!(
                    character(&buffer, column, row),
                    Some(sg!(111111)),
                    "cell {column},{row}"
                );
            }
        }

        assert_eq!(character(&buffer, 1, 6), None);
    }

    #[test]
    fn a_rectangle_outline_draws_its_four_sides() {
        let buffer = draw(2, 3, RectangleOutline(4, 4, RectangleOutline::FULL));

        for column in 2..=5 {
            assert_eq!(character(&buffer, column, 3), Some(sg!(111111)));
            assert_eq!(character(&buffer, column, 6), Some(sg!(111111)));
        }

        for row in 4..=5 {
            assert_eq!(character(&buffer, 2, row), Some(sg!(111111)));
            assert_eq!(character(&buffer, 5, row), Some(sg!(111111)));
            //the inside is left alone
            assert_eq!(character(&buffer, 3, row), None);
            assert_eq!(character(&buffer, 4, row), None);
        }
    }

    #[test]
    fn a_rectangle_outline_of_two_by_two_is_its_four_corners() {
        let buffer = draw(2, 3, RectangleOutline(2, 2, RectangleOutline::FULL));

        for (column, row) in [(2, 3), (3, 3), (2, 4), (3, 4)] {
            assert_eq!(
                character(&buffer, column, row),
                Some(sg!(111111)),
                "corner {column},{row}"
            );
        }
    }

    #[test]
    fn a_rectangle_outline_reaching_the_last_column_stays_on_its_rows() {
        let buffer = draw(38, 3, RectangleOutline(3, 3, RectangleOutline::FULL));

        for column in 38..=40 {
            assert_eq!(
                character(&buffer, column, 3),
                Some(sg!(111111)),
                "top {column}"
            );
            assert_eq!(
                character(&buffer, column, 5),
                Some(sg!(111111)),
                "bottom {column}"
            );
        }

        assert_eq!(character(&buffer, 38, 4), Some(sg!(111111)));
        assert_eq!(character(&buffer, 39, 4), None);
        assert_eq!(character(&buffer, 40, 4), Some(sg!(111111)));
        assert_eq!(character(&buffer, 1, 6), None);
    }

    #[test]
    fn components_refuse_a_size_the_screen_cannot_hold() {
        let mut buffer = Buffer::new();

        assert!(buffer.send(HLine(0, HLine::FULL)).is_err());
        assert!(buffer.send(HLine(41, HLine::FULL)).is_err());
        assert!(buffer.send(VLine(0, VLine::FULL)).is_err());
        assert!(buffer.send(VLine(25, VLine::FULL)).is_err());
        assert!(buffer.send(FilledRectangle(0, 1)).is_err());
        assert!(buffer.send(FilledRectangle(1, 25)).is_err());
        assert!(buffer
            .send(RectangleOutline(1, 2, RectangleOutline::FULL))
            .is_err());
        assert!(buffer
            .send(RectangleOutline(2, 2, 0b111))
            .is_err());
    }
}

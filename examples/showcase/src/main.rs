#[macro_use]
extern crate teletel;

use std::error::Error;
use std::thread;
use std::time::Duration;
use teletel::codes::keyboard;
use teletel::codes::BS;
use teletel::drawing::{FilledRectangle, HLine, RectangleOutline, VLine};
use teletel::functions::{
    Background, Big, Blink, CancelLine, Clear, Color, CursorOff, CursorOn, DownloadDrcs,
    AssociateCharacterSet, Foreground, Inverted, Mask, Repeat, ScreenMasking, SemiGraphic,
    SetCursor, Tall, Underline, Wide,
};
use teletel::parser::{CharacterSet, DrcsSet};
use teletel::protocol::{KeyboardMode, ProtocolExtension, WorkingMode};
use teletel::terminal::{
    Dual, Optional, ReadableTerminal, SerialTerminal, TcpTerminal, WriteableTerminal,
};
use teletel::Error as TeletelError;

const PAGES: [(&str, fn(&mut dyn WriteableTerminal) -> Result<(), TeletelError>); 7] = [
    ("Index", index),
    ("Text and accents", text),
    ("Attributes", attributes),
    ("Drawing", drawing),
    ("Semi-graphics", semi_graphics),
    ("Downloaded characters", downloaded),
    ("Editing", editing),
];

/// The only page that echoes what is typed, the others would be scribbled on
const EDITING_PAGE: usize = PAGES.len() - 1;

/// The page carrying the masked zone
const ATTRIBUTES_PAGE: usize = 2;

const COLORS: [(Color, &str); 8] = [
    (Color::Black, "Black"),
    (Color::Blue, "Blue"),
    (Color::Red, "Red"),
    (Color::Magenta, "Magenta"),
    (Color::Green, "Green"),
    (Color::Cyan, "Cyan"),
    (Color::Yellow, "Yellow"),
    (Color::White, "White"),
];

/// A heart, a diamond, a club and a spade, eight pixels wide and ten rows
/// tall, the most significant bit being the leftmost pixel
const SHAPES: [[u8; 10]; 4] = [
    [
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
    ],
    [
        0b0001_1000,
        0b0011_1100,
        0b0111_1110,
        0b1111_1111,
        0b1111_1111,
        0b0111_1110,
        0b0011_1100,
        0b0001_1000,
        0,
        0,
    ],
    [
        0b0001_1000,
        0b0011_1100,
        0b0011_1100,
        0b0111_1110,
        0b1101_1011,
        0b1111_1111,
        0b0101_1010,
        0b0001_1000,
        0,
        0,
    ],
    [
        0b0001_1000,
        0b0011_1100,
        0b0111_1110,
        0b1111_1111,
        0b1111_1111,
        0b0101_1010,
        0b0001_1000,
        0b0011_1100,
        0,
        0,
    ],
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut term = Dual::new(
        Optional::new(SerialTerminal::new("/dev/ttyUSB0", None)),
        Optional::new(TcpTerminal::emulator()),
    );

    //the keyboard powers up without its cursor keys and in uppercase, the
    //server is the one that opens them up (p110 and p143)
    if let Err(err) = term.set_keyboard_mode(KeyboardMode::Extended, true) {
        println!("could not extend the keyboard: {err}");
    }
    if let Err(err) = term.set_working_mode(WorkingMode::Lowercase, true) {
        println!("could not switch the keyboard to lowercase: {err}");
    }

    let mut page = 0usize;
    //a Minitel powers up with masking validated, so a masked zone starts
    //hidden and the full screen command is what reveals it (p87 and p89)
    let mut masked = true;

    loop {
        show(&mut term, page, masked)?;

        let key = read_key(&mut term)?;

        if key == keyboard::SUITE {
            page = (page + 1) % PAGES.len();
        } else if key == keyboard::RETOUR {
            page = (page + PAGES.len() - 1) % PAGES.len();
        } else if key == keyboard::SOMMAIRE {
            page = 0;
        } else if key == keyboard::CONNEXION_FIN {
            break;
        } else if reveals(&key, page) {
            masked = !masked;

            send!(&mut term, [if masked {
                ScreenMasking::On
            } else {
                ScreenMasking::Off
            }])?;

            continue;
        } else if page == EDITING_PAGE {
            //nothing of what is typed reaches the screen on its own, the
            //server is the one that echoes it back (p81)
            echo(&mut term, &key)?;
            continue;
        }

        masked = true;
    }

    send!(&mut term, [ScreenMasking::Off, CursorOff, Clear])?;

    Ok(())
}

/// Draws the frame every page shares, then the page itself
fn show(term: &mut dyn WriteableTerminal, page: usize, masked: bool) -> Result<(), TeletelError> {
    let (title, draw) = PAGES[page];

    //the service row sits above the page: it never scrolls and FF does not
    //clear it either, so whatever ran before is still there (p33 and p95).
    //Only its first 36 columns are ours, the terminal keeps the rest for the
    //state it shows itself (p32)
    const NETWORK_ZONE_WIDTH: usize = 36;

    let indicator = format!("{}/{}", page + 1, PAGES.len());
    let mut header = format!(" {title}");
    while header.chars().count() + indicator.chars().count() < NETWORK_ZONE_WIDTH {
        header.push(' ');
    }
    header.push_str(&indicator);

    send!(term, [
        if masked {
            ScreenMasking::On
        } else {
            ScreenMasking::Off
        },
        CursorOff,
        Clear,
        SetCursor(1, 0),
        Inverted(header),
    ])?;

    draw(term)?;

    send!(term, [
        SetCursor(1, 24),
        Inverted(" Suite / Retour  Sommaire  Fin  "),
    ])
}

/// Whether the key asks for the masked zone of the attributes page to be
/// hidden or revealed. `R` does the same as Repetition because macOS keeps
/// most of the function keys for itself.
fn reveals(key: &[u8], page: usize) -> bool {
    page == ATTRIBUTES_PAGE && (key == keyboard::REPETITION || key == b"r" || key == b"R")
}

/// Sends back what was typed, which is what puts it on the screen, and gives
/// the correction key the three codes that rub a character out
fn echo(term: &mut dyn WriteableTerminal, key: &[u8]) -> Result<(), TeletelError> {
    if key == keyboard::CORRECTION {
        return send!(term, [[BS, b' ', BS]]);
    }

    if key.iter().all(|byte| (0x20..0x7F).contains(byte)) {
        return send!(term, [key.to_vec()]);
    }

    Ok(())
}

/// Waits for the terminal to send a key, which is one byte for a character
/// and SEP plus a code for a function key (p123)
fn read_key(term: &mut impl ReadableTerminal) -> Result<Vec<u8>, TeletelError> {
    let mut buffer = [0u8; 8];

    loop {
        let read = term.read(&mut buffer)?;

        if read > 0 {
            return Ok(buffer[..read].to_vec());
        }

        thread::sleep(Duration::from_millis(20));
    }
}

fn index(term: &mut dyn WriteableTerminal) -> Result<(), TeletelError> {
    send!(term, [
        SetCursor(9, 4),
        Foreground(Color::Cyan, Big("TELETEL")),
        SetCursor(13, 6),
        "component showcase",
    ])?;

    for (number, (title, _)) in PAGES.iter().enumerate().skip(1) {
        send!(term, [
            SetCursor(10, 9 + number as u8),
            format!("{}  {title}", number + 1),
        ])?;
    }

    send!(term, [
        SetCursor(4, 19),
        "Suite and Retour turn the pages",
        SetCursor(4, 20),
        "Sommaire comes back here",
        SetCursor(4, 21),
        "Connexion/Fin leaves",
    ])
}

fn text(term: &mut dyn WriteableTerminal) -> Result<(), TeletelError> {
    send!(term, [
        SetCursor(2, 2),
        Foreground(Color::Cyan, "Alphanumeric set G0"),
        SetCursor(2, 3),
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        SetCursor(2, 4),
        "abcdefghijklmnopqrstuvwxyz",
        SetCursor(2, 5),
        "0123456789 !\"#$%&'()*+,-./:;<=>?",

        SetCursor(2, 7),
        Foreground(Color::Cyan, "Accents, from the G2 set"),
        SetCursor(2, 8),
        "à â ä é è ê ë î ï ö ô ù û ü ç",

        SetCursor(2, 10),
        Foreground(Color::Cyan, "Symbols, from the G2 set"),
        SetCursor(2, 11),
        "£ § ° ± ÷ ¼ ½ ¾ Œ œ ß",
        SetCursor(2, 12),
        "← ↑ → ↓",

        SetCursor(2, 14),
        Foreground(Color::Cyan, "Character sizes"),
        SetCursor(2, 16),
        Tall("Double height"),
        SetCursor(2, 18),
        Wide("Double width"),
        SetCursor(2, 21),
        Big("Double size"),
    ])
}

fn attributes(term: &mut dyn WriteableTerminal) -> Result<(), TeletelError> {
    send!(term, [
        SetCursor(2, 2),
        Foreground(Color::Cyan, "Character"),
        SetCursor(22, 2),
        Foreground(Color::Cyan, "Background"),
    ])?;

    for (row, (color, name)) in COLORS.iter().enumerate() {
        let row = 3 + row as u8;

        send!(term, [
            SetCursor(2, row),
            Foreground(*color, SemiGraphic(Repeat(sg!(111111), 3))),
            format!(" {name}"),
            SetCursor(22, row),
            //a background only takes effect from the next space onwards, which
            //is why the zone opens with one (p92)
            Background(*color, "        "),
        ])?;
    }

    send!(term, [
        SetCursor(2, 12),
        Blink("Blinking"),
        SetCursor(14, 12),
        Inverted(" Inverted "),
        SetCursor(27, 12),
        Underline(" Underlined"),

        SetCursor(2, 14),
        Foreground(Color::Cyan, "Masking hides a zone until the"),
        SetCursor(2, 15),
        Foreground(Color::Cyan, "server reveals it"),
        SetCursor(2, 17),
        "Answer:",
        SetCursor(11, 17),
        Mask(" 42 is the one"),
        SetCursor(2, 19),
        Foreground(Color::Cyan, "Repetition, or R, reveals it"),
    ])
}

fn drawing(term: &mut dyn WriteableTerminal) -> Result<(), TeletelError> {
    send!(term, [
        SetCursor(2, 2),
        Foreground(Color::Cyan, "HLine"),
    ])?;

    for (row, (style, name)) in [
        (HLine::TOP, "TOP"),
        (HLine::MID, "MID"),
        (HLine::BOT, "BOT"),
        (HLine::FULL, "FULL"),
    ]
    .iter()
    .enumerate()
    {
        let row = 3 + row as u8;

        send!(term, [
            SetCursor(2, row),
            HLine(20, *style),
            SetCursor(24, row),
            *name,
        ])?;
    }

    send!(term, [
        SetCursor(2, 8),
        Foreground(Color::Cyan, "VLine"),
        SetCursor(3, 9),
        VLine(4, VLine::LEFT),
        SetCursor(6, 9),
        VLine(4, VLine::RIGHT),
        SetCursor(9, 9),
        VLine(4, VLine::FULL),
        SetCursor(13, 9),
        "LEFT",
        SetCursor(13, 10),
        "RIGHT",
        SetCursor(13, 11),
        "FULL",

        SetCursor(2, 14),
        Foreground(Color::Cyan, "Rectangles"),
        SetCursor(2, 15),
        RectangleOutline(8, 5, RectangleOutline::FULL),
        SetCursor(12, 15),
        RectangleOutline(8, 5, RectangleOutline::OUT),
        SetCursor(22, 15),
        RectangleOutline(8, 5, RectangleOutline::IN),
        SetCursor(32, 15),
        FilledRectangle(7, 5),
        SetCursor(2, 21),
        "FULL      OUT       IN        Filled",
    ])
}

fn semi_graphics(term: &mut dyn WriteableTerminal) -> Result<(), TeletelError> {
    send!(term, [
        SetCursor(2, 2),
        Foreground(Color::Cyan, "A mosaic is six bits, read from"),
        SetCursor(2, 3),
        Foreground(Color::Cyan, "the top left to the bottom right"),
    ])?;

    let patterns: [(u8, &str); 6] = [
        (sg!(100000), "100000"),
        (sg!(010000), "010000"),
        (sg!(001000), "001000"),
        (sg!(000100), "000100"),
        (sg!(000010), "000010"),
        (sg!(000001), "000001"),
    ];

    for (index, (pattern, label)) in patterns.iter().enumerate() {
        let column = 2 + (index as u8 % 3) * 13;
        let row = 5 + (index as u8 / 3) * 2;

        send!(term, [
            SetCursor(column, row),
            SemiGraphic(Repeat(*pattern, 2)),
            SetCursor(column + 3, row),
            *label,
        ])?;
    }

    send!(term, [
        SetCursor(2, 10),
        Foreground(Color::Cyan, "Joined, then separated by lining"),
        SetCursor(2, 12),
        SemiGraphic(Repeat(sg!(110110), 20)),
        SetCursor(2, 14),
        SemiGraphic(Underline(Repeat(sg!(110110), 20))),

        SetCursor(2, 17),
        Foreground(Color::Cyan, "Mosaics take colours too"),
    ])?;

    for (index, (color, _)) in COLORS.iter().enumerate().skip(1) {
        send!(term, [
            SetCursor(2 + index as u8 * 5, 19),
            Foreground(*color, SemiGraphic(Repeat(sg!(111111), 4))),
        ])?;
    }

    Ok(())
}

fn downloaded(term: &mut dyn WriteableTerminal) -> Result<(), TeletelError> {
    send!(term, [
        SetCursor(2, 2),
        Foreground(Color::Cyan, "A Minitel 2 holds 94 shapes of"),
        SetCursor(2, 3),
        Foreground(Color::Cyan, "eight by ten pixels per set"),

        //the shapes go to the codes 4/0 to 4/3 of the downloadable set G'1,
        //which is then put in the place of the semi-graphic set
        DownloadDrcs {
            set: DrcsSet::G1,
            first_code: 0x40,
            shapes: SHAPES,
        },
        AssociateCharacterSet {
            set: CharacterSet::G1,
            drcs: true,
        },
    ])?;

    for (index, name) in ["Heart", "Diamond", "Club", "Spade"].iter().enumerate() {
        let row = 6 + index as u8 * 3;
        let code = 0x40 + index as u8;

        send!(term, [
            SetCursor(2, row),
            SemiGraphic(Repeat(code, 8)),
            SetCursor(12, row),
            *name,
        ])?;
    }

    send!(term, [
        SetCursor(22, 6),
        Foreground(Color::Red, SemiGraphic(Repeat(0x40u8, 4))),
        SetCursor(22, 9),
        Foreground(Color::Red, SemiGraphic(Repeat(0x41u8, 4))),
        SetCursor(22, 12),
        SemiGraphic(Repeat(0x42u8, 4)),
        SetCursor(22, 15),
        SemiGraphic(Repeat(0x43u8, 4)),
        SetCursor(2, 19),
        Foreground(Color::Cyan, "They take the same attributes as"),
        SetCursor(2, 20),
        Foreground(Color::Cyan, "any other character"),
        //the page is left on the base mosaics
        AssociateCharacterSet {
            set: CharacterSet::G1,
            drcs: false,
        },
    ])
}

fn editing(term: &mut dyn WriteableTerminal) -> Result<(), TeletelError> {
    send!(term, [
        SetCursor(2, 2),
        Foreground(Color::Cyan, "Repetition sends a character once"),
        SetCursor(2, 3),
        Foreground(Color::Cyan, "and a count, two bytes for a row"),
        SetCursor(2, 4),
        Repeat('=', 38),

        SetCursor(2, 6),
        Foreground(Color::Cyan, "CAN fills the rest of the row with"),
        SetCursor(2, 7),
        Foreground(Color::Cyan, "the attributes in force"),
        SetCursor(2, 8),
        Background(Color::Blue, " "),
        CancelLine,

        SetCursor(2, 10),
        Foreground(Color::Cyan, "The row 00 above the page holds"),
        SetCursor(2, 11),
        Foreground(Color::Cyan, "the title of this one"),

        SetCursor(2, 13),
        Foreground(Color::Cyan, "The cursor can be shown, here it"),
        SetCursor(2, 14),
        Foreground(Color::Cyan, "is parked after this arrow"),
        SetCursor(2, 16),
        "Type something: ",
        CursorOn,
        SetCursor(18, 16),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use teletel::parser::CharacterSet;
    use teletel::terminal::{Buffer, Contextualized};

    #[test]
    fn the_masked_zone_is_hidden_until_the_reveal_key() {
        //the answer of the attributes page carries the masking attribute, and
        //the screen starts with masking validated, so it is not shown
        let mut buffer = Buffer::new();
        show(&mut buffer, ATTRIBUTES_PAGE, true).unwrap();

        assert!(buffer.ctx().screen_mask, "the screen was not masked");
        assert!(
            buffer.ctx().grid.cell(13, 17).attributes.mask,
            "the answer did not carry the masking attribute"
        );

        let mut buffer = Buffer::new();
        show(&mut buffer, ATTRIBUTES_PAGE, false).unwrap();

        assert!(!buffer.ctx().screen_mask, "the screen stayed masked");
        assert!(buffer.ctx().grid.cell(13, 17).attributes.mask);
    }

    #[test]
    fn the_reveal_key_belongs_to_the_attributes_page() {
        assert!(reveals(&keyboard::REPETITION, ATTRIBUTES_PAGE));
        assert!(reveals(b"r", ATTRIBUTES_PAGE));
        assert!(reveals(b"R", ATTRIBUTES_PAGE));

        //elsewhere the letter is just a letter
        assert!(!reveals(b"r", EDITING_PAGE));
        assert!(!reveals(b"x", ATTRIBUTES_PAGE));
    }

    /// Draws every page into a screen of its own and prints it, which is what
    /// the terminal would show without needing one
    #[test]
    fn every_page_draws_inside_the_screen() {
        for (page, (title, _)) in PAGES.iter().enumerate() {
            let mut buffer = Buffer::new();

            show(&mut buffer, page, true).unwrap_or_else(|err| panic!("page {title}: {err}"));

            println!("--- {title} ---");
            for row in 0..=24 {
                let mut line = String::new();

                for column in 1..=40 {
                    let cell = buffer.ctx().grid.cell(column, row);

                    line.push(match cell.attributes.character_set {
                        CharacterSet::G1 if cell.is_delimiter => ' ',
                        CharacterSet::G1 => '#',
                        CharacterSet::G0 => cell.content,
                    });
                }

                println!("{row:>2}|{line}|");
            }
        }
    }
}

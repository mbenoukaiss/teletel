#[macro_use]
extern crate teletel;

use std::error::Error;
use teletel::drawing::HLine;
use teletel::functions::{
    AssociateCharacterSet, CancelLine, Clear, Color, Background, DownloadDrcs, Repeat, SemiGraphic,
    SetCursor, Tall, Underline,
};
use teletel::parser::{CharacterSet, DrcsSet};
use teletel::protocol::{ProtocolExtension, WorkingMode};
use teletel::terminal::{Dual, Optional, SerialTerminal, TcpTerminal};

/// A heart and a diamond, eight pixels wide and ten rows tall, the most
/// significant bit being the leftmost pixel
const SHAPES: [[u8; 10]; 2] = [
    [
        0b0110_0110,
        0b1111_1111,
        0b1111_1111,
        0b1111_1111,
        0b0111_1110,
        0b0011_1100,
        0b0001_1000,
        0b0000_0000,
        0b0000_0000,
        0b0000_0000,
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
        0b0000_0000,
        0b0000_0000,
    ],
];

/// Exercises the parts of the specification the other examples do not touch:
/// the service row, the line cancelling code, repetition, double height,
/// separated semi-graphics, downloadable characters and the Protocole commands.
fn main() -> Result<(), Box<dyn Error>> {
    let mut term = Dual::new(
        Optional::new(SerialTerminal::new("/dev/ttyUSB0", None)),
        Optional::new(TcpTerminal::emulator()),
    );

    send!(&mut term, [
        Clear,
        //the service row is only reachable through the US form of SetCursor
        SetCursor(1, 0),
        "TELETEL CONFORMANCE",
        //CAN fills the rest of the row with the current attributes
        SetCursor(1, 2),
        Background(Color::Blue, " "),
        CancelLine,
        SetCursor(1, 4),
        Tall("Double height"),
        SetCursor(1, 7),
        Underline(" Underlined text"),
        SetCursor(1, 9),
        Repeat('-', 40),
        SetCursor(1, 11),
        //the lining attribute separates the blocks in semi-graphic mode
        SemiGraphic(Underline(Repeat(sg!(110110), 20))),
        SetCursor(1, 13),
        HLine(20, HLine::MID),
    ])?;

    //downloadable characters only exist on a Minitel 2
    send!(&mut term, [
        DownloadDrcs {
            set: DrcsSet::G1,
            first_code: 0x40,
            shapes: SHAPES,
        },
        AssociateCharacterSet {
            set: CharacterSet::G1,
            drcs: true,
        },
        SetCursor(1, 15),
        SemiGraphic(Repeat(0x40u8, 10)),
        SetCursor(12, 15),
        SemiGraphic(Repeat(0x41u8, 10)),
        AssociateCharacterSet {
            set: CharacterSet::G1,
            drcs: false,
        },
    ])?;

    //the terminal answers the status requests of the Protocole language
    match term.functional_status() {
        Ok(status) => println!("terminal status: {status:?}"),
        Err(err) => println!("no terminal answered the status request: {err}"),
    }

    if let Err(err) = term.set_working_mode(WorkingMode::Lowercase, true) {
        println!("could not switch the keyboard to lowercase: {err}");
    }

    Ok(())
}

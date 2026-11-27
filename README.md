# 📺 Teletel

It's 1997, and the Minitel is revolutionizing the way people connect. Since its launch in 1982, this pioneering device
has already become a global sensation, offering fast and compact ways for people to access everything: telephone
directories, video games, real-time communication with friends, family and even... well, let's just say it's versatile.
As teletel becomes a standard and asserts its domination over the internet, it is a crucial time for developers
to create innovative applications that will shape the future. Enter `teletel`, a Rust library that opens up new
possibilities for interacting with this device, enabling you to build powerful apps for this game-changing technology.

There's no Git, Rust, GitHub or Markdown yet, somehow, you're reading this. Magic? No, just the ✨Minitel✨.

## Getting started

You can either use a real Minitel device or spin up the built-in emulator (see below) to develop without hardware.
For a real Minitel, you will need a 5-pin DIN connector to USB cable. Connecting directly through UART to an
ESP32, Arduino or anything else is not yet supported.

First add the following to your `Cargo.toml` and change `minitel2` to `minitel1b` if you have a Minitel 1B:
```toml
[dependencies]
teletel = { version = "0.1.0", features = ["minitel2", "serial-terminal", "tcp-terminal", "colors"] }
```

Once you plugged or the emulator started you can use the following code to send text to it:
```rust
#[macro_use]
extern crate teletel;

use std::error::Error;
use teletel::functions::{Clear, Foreground, Color, Repeat, SetCursor};
use teletel::terminal::{Optional, SerialTerminal, TcpTerminal, Dual};

fn main() -> Result<(), Box<dyn Error>> {
    let mut term = Dual::new(
        Optional::new(SerialTerminal::new("/dev/ttyUSB0", None)),
        Optional::new(TcpTerminal::emulator()),
    );

    send!(&mut term, [
        Clear,
        SetCursor(15, 11),
        "Hello ",
        Foreground(Color::Cyan, "World"),
        Foreground(Color::Red, Repeat('!', 3)),
    ])?;

    Ok(())
}
```

The `Dual` combinator lets you send to both a real Minitel and the emulator at
the same time. `Optional` makes either connection non-fatal if it's unavailable.

If running the code above on Linux gives you a permission error, add your user
to the `dialout` group and log out/in:
```bash
sudo adduser $USER dialout
```

## Talking to the terminal

Besides drawing on the screen, the `Protocole` language configures the Minitel
itself. `ProtocolExtension` is implemented for every readable and writeable
terminal and covers the command set of part 2 chapter 6 of the specification:

```rust
use teletel::protocol::{CopyCharacterSet, KeyboardMode, Module, ProtocolExtension, Standard, WorkingMode};

term.reset()?;                                             // PRO1 RESET
let status = term.functional_status()?;                    // page or scroll mode, 80 columns...
term.set_working_mode(WorkingMode::Lowercase, true)?;      // lowercase keyboard
term.set_keyboard_mode(KeyboardMode::Extended, true)?;     // cursor and editing keys
let terminal = term.terminal_status()?;                    // carrier, socket, modem speed
let id = term.identification()?;                           // manufacturer, model, software version
term.set_routing(Module::Socket, Module::Screen, false)?;  // cut a link between two modules
term.screen_copy(CopyCharacterSet::French)?;               // print the screen
term.set_standard(Standard::Videotex)?;                    // switch standard or mode
```

The service row 0 holds the status line of the terminal. It is only reachable
through `SetCursor`, which uses the three byte `US` form, and the cursor leaves
it as soon as it moves down, restoring the position and attributes it had
before:

```rust
send!(&mut term, [SetCursor(1, 0), "SERVICE"])?;
```

### Downloadable characters

A Minitel 2 can be taught up to 94 shapes per character set, each one an 8 by 10
pixel matrix. Download them, associate the set, then write the character codes
they were stored at:

```rust
use teletel::functions::{AssociateCharacterSet, DownloadDrcs};
use teletel::parser::{CharacterSet, DrcsSet};

send!(&mut term, [
    DownloadDrcs { set: DrcsSet::G1, first_code: 0x53, shapes: [heart] },
    AssociateCharacterSet { set: CharacterSet::G1, drcs: true },
    SemiGraphic(0x53u8),
])?;
```

## Emulator

The emulator is a standalone Bevy application that listens on TCP port 3615.
Any program using `TcpTerminal::emulator()` will connect to it automatically.

```bash
cargo run -p minitel-emulator
```

macOS names a loose executable after its file and ignores the icon a window
carries, so `cargo run` shows it as `minitel-emulator` with the default icon.
Both come from the application bundle, which the script builds in a few
seconds:

```bash
./scripts/bundle-macos.sh            # debug build
./scripts/bundle-macos.sh --release  # optimised build
open "target/Minitel Emulator.app"
```

Once the emulator is running, run an example in another terminal:
```bash
cargo run -p example-showcase     # every component, page by page
cargo run -p example-hello
cargo run -p example-load-vdt
cargo run -p example-semigraphic
cargo run -p example-conformance
```

`example-showcase` is the one to reach for to see what the library draws: it
walks through the character sets, the attributes, the drawing components, the
mosaics, the downloaded characters and the editing codes, one page per screen.
Suite and Retour turn the pages, Sommaire comes back to the index and
Connexion/Fin leaves. Its test renders every page through the parser and prints
it, so the layout can be checked without a terminal at all:

```bash
cargo test -p example-showcase -- --nocapture
```

### Keyboard mapping

The emulator maps PC keys to Minitel function keys:

| PC key        | Minitel key               |
|---------------|---------------------------|
| F1            | Envoi                     |
| F2            | Retour                    |
| F3            | Repetition                |
| F4            | Guide                     |
| F5            | Annulation                |
| F6            | Sommaire                  |
| F7            | Suite                     |
| F8            | Connexion/Fin             |
| F9            | Correction                |
| Tab           | Suite                     |
| Shift+Tab     | Retour                    |
| Enter         | CR                        |
| Shift+Enter   | Envoi                     |
| Backspace     | Correction                |
| Arrows        | Cursor movement\*         |
| Escape        | ESC\*                     |

\* Like a real Minitel, the keyboard powers up in its standard state: the
alphabetic keys send uppercase letters and the cursor keys and `Esc` send
nothing at all. The server enables them with the Protocole commands, which the
library exposes as `set_keyboard_mode` and `set_working_mode`:

```rust
term.set_keyboard_mode(KeyboardMode::Extended, true)?;   // cursor keys, Esc
term.set_keyboard_mode(KeyboardMode::CursorKeysC0, true)?; // BS/HT/LF/VT instead of CSI
term.set_working_mode(WorkingMode::Lowercase, true)?;    // lowercase letters
```

What is typed goes where the routing sends it, which is the modem, so nothing
appears on screen until the server echoes it back. With no program connected
the emulator is in the local state, where the modem is looped back on itself
and the keys show up directly. A connected server that does not echo can ask
for the local echo itself:

```rust
term.set_routing(Module::Keyboard, Module::Screen, true)?;
```

The Information section of the side panel reports both: which keyboard modes
are on, and where what is typed currently goes.

### Debug tools

Hold Ctrl and press a key to toggle debug overlays:

| Shortcut | Description                                                 |
|----------|-------------------------------------------------------------|
| Ctrl+G   | Grid overlay showing screen center and quarter divisions    |
| Ctrl+C   | Highlight the current protocol cursor position              |
| Ctrl+M   | Toggle mouse cell highlight (on by default)                 |
| Ctrl+B   | Cycle baud rate emulation: Unlimited, 300, 1200, 4800, 9600 |
| Ctrl+F   | Toggle the CRT filter                                       |
| Ctrl+K   | Switch between the grey levels of a real Minitel and colors |

The Information section of the side panel shows the mouse and cursor
positions, the baud rate, the keyboard modes and where what is typed goes.

## Features

<table>
    <thead>
        <tr>
            <th>Feature</th>
            <th>Default</th>
            <th>Description</th>
        </tr>
    </thead>
    <tbody>
        <tr>
            <td><code>minitel2</code></td>
            <td>disabled</td>
            <td>Compatibility mode for the Minitel 2.</td>
        </tr>
        <tr>
            <td><code>minitel1b</code></td>
            <td>disabled</td>
            <td>
              Compatibility mode for the Minitel 1B, it is not strictly necessary to enable this feature when
              dealing with a Minitel 1B, but it removes the API of the features that do not exist on that
              model &mdash; DRCS downloading, character set association and the 80 column mixed mode &mdash;
              so they cannot be used by mistake. The parser still understands every documented sequence.
            </td>
        </tr>
        <tr>
            <td><code>colors</code></td>
            <td>disabled</td>
            <td>
              Renames the <code>Color</code> enum variants from grayscale levels to color names (e.g. <code>Color::Cyan</code>
              instead of <code>Color::Gray80</code>). This is purely cosmetic and does not change the bytes sent to the terminal.
            </td>
        </tr>
        <tr>
            <td><code>serial-terminal</code></td>
            <td>disabled</td>
            <td>Enables communicating with the Minitel through a USB serial port.</td>
        </tr>
        <tr>
            <td><code>tcp-terminal</code></td>
            <td>disabled</td>
            <td>Enables communicating over TCP, used by the emulator.</td>
        </tr>
        <tr>
            <td><code>strict</code></td>
            <td>disabled</td>
            <td>
              Turns the parser diagnostics into errors. The parser always behaves like the screen module of a
              real Minitel, which never fails: it drops the sequences it cannot interpret and resynchronises
              on the next control code, and the sequences the specification documents as filtered out
              (<code>SEP X</code>, <code>SS3 X</code>, unknown escape sequences, double size in rows 0 and 1,
              size and inversion in semi-graphic mode) stay silent either way. This feature only decides
              whether an invalid sequence is reported as an error or logged as a warning, which is useful
              while debugging a stream.
            </td>
        </tr>
    </tbody>
</table>

use crate::config::{EmulatorConfig, SCREEN_COLUMNS, SCREEN_ROWS, SCREEN_TOTAL_ROWS};
use crate::glyphs::GlyphCache;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use teletel_protocol::parser::{CharacterSet, Context, Module};

use super::beep::BeepSound;
use super::debug::DebugState;
use super::palette::{cell_index, cell_position, palette_for};
use super::{
    TerminalEntities, TerminalState, TransportResource,
    BACKGROUND_Z, CURSOR_Z, FOREGROUND_Z,
};


pub(super) fn pump_transport_input(
    mut commands: Commands,
    time: Res<Time>,
    mut transport: ResMut<TransportResource>,
    mut terminal: ResMut<TerminalState>,
    debug_state: Res<DebugState>,
    beep_sound: Res<BeepSound>,
) {
    // read all available bytes into the pending buffer
    loop {
        match transport.read_available() {
            Ok(Some(bytes)) => terminal.pending_bytes.extend(bytes),
            Ok(None) => break,
            Err(err) => {
                error!("failed to read emulator PTY: {err}");
                break;
            }
        }
    }

    // feed bytes to parser, respecting baud rate throttling
    if let Some(bps) = debug_state.baud_rate.bytes_per_second() {
        terminal.byte_budget += time.delta_secs() * bps;
        let to_consume = (terminal.byte_budget as usize).min(terminal.pending_bytes.len());
        for _ in 0..to_consume {
            if let Some(byte) = terminal.pending_bytes.pop_front() {
                if let Err(err) = terminal.parser.consume(byte) {
                    error!("failed to consume PTY byte {byte:#04X}: {err}");
                }
            }
        }
        terminal.byte_budget -= to_consume as f32;
    } else {
        let bytes: Vec<u8> = terminal.pending_bytes.drain(..).collect();
        for byte in bytes {
            if let Err(err) = terminal.parser.consume(byte) {
                error!("failed to consume PTY byte {byte:#04X}: {err}");
            }
        }
        terminal.byte_budget = 0.0;
    }

    // send protocol response bytes back to the remote host
    let response = terminal.parser.take_response();
    if !response.is_empty() {
        if let Err(err) = transport.write_all(&response) {
            error!("failed to write protocol response: {err}");
        }
    }

    if terminal.parser.take_beep() {
        commands.spawn(AudioPlayer(beep_sound.0.clone()));
    }
}

pub(super) fn capture_keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut keyboard_inputs: MessageReader<KeyboardInput>,
    mut transport: ResMut<TransportResource>,
    mut terminal: ResMut<TerminalState>,
) {
    // when ctrl is held, debug shortcuts are active, don't send keys to terminal
    let ctrl_held = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if ctrl_held {
        return;
    }

    let shift_held = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let ctx = terminal.parser.ctx();

    //a blocked keyboard answers nothing at all (p135)
    if ctx.routing.is_blocked(Module::Keyboard) {
        keyboard_inputs.clear();
        return;
    }

    let to_modem = ctx.routing.is_linked(Module::Modem, Module::Keyboard);
    //with no server on the other end the Minitel is in its local state, where
    //the modem is looped back on itself and so echoes to the screen (p80)
    let echo = ctx.routing.is_linked(Module::Screen, Module::Keyboard)
        || (to_modem && !transport.is_connected());

    let keyboard_extended = ctx.keyboard_extended;
    let keyboard_cursor_keys_c0 = ctx.keyboard_cursor_keys_c0;
    let keyboard_lowercase = ctx.keyboard_lowercase;

    let mut bytes = Vec::new();

    for event in keyboard_inputs.read() {
        if !event.state.is_pressed() {
            continue;
        }

        // shift+enter = Envoi, shift+tab = Retour
        if shift_held {
            if let Some(mapped) = map_shift_key(event.key_code) {
                bytes.extend_from_slice(mapped);
                continue;
            }
        }

        if let Some(mapped) = map_named_key(event.key_code) {
            bytes.extend_from_slice(mapped);
            continue;
        }

        //the cursor and editing keys, and the C0 codes of the Esc key, are only
        //available once the keyboard has been extended; the cursor keys then
        //send CSI sequences, or C0 codes in the matching mode (p110 and p111)
        if let Some(mapped) =
            map_editing_key(event.key_code, keyboard_extended, keyboard_cursor_keys_c0)
        {
            bytes.extend_from_slice(mapped);
            continue;
        }

        if let Some(text) = &event.text {
            //the alphabetic keys send uppercase letters until the lowercase
            //mode is programmed (p110 and p143)
            bytes.extend(text.chars().filter_map(|character| {
                let character = if keyboard_lowercase {
                    character
                } else {
                    character.to_ascii_uppercase()
                };

                map_character(character)
            }));
        }
    }

    if bytes.is_empty() {
        return;
    }

    if to_modem {
        if let Err(err) = transport.write_all(&bytes) {
            error!("failed to write keyboard bytes to PTY: {err}");
        }
    }

    if echo {
        //through the same queue as the modem so the baud rate applies
        terminal.pending_bytes.extend(bytes);
    }
}

pub(super) fn advance_blink_phase(time: Res<Time>, mut terminal: ResMut<TerminalState>) {
    if terminal.blink_timer.tick(time.delta()).just_finished() {
        terminal.blink_visible = !terminal.blink_visible;
    }
}

/// First column of the zone of the service row the terminal keeps for its own
/// state, which the network cannot write in (p32)
const SERVICE_ZONE_FIRST_COLUMN: u8 = 37;

/// What the terminal shows in that column of the service row: the inhibited
/// socket, a running screen copy, and the local or connected state.
///
/// Documented on page 32, the power-on state on page 88.
fn service_indicator(column: u8, connected: bool, socket_blocked: bool) -> Option<char> {
    if column == 37 && socket_blocked {
        Some('I')
    } else if column == 39 {
        Some(if connected { 'C' } else { 'F' })
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_terminal(
    terminal: Res<TerminalState>,
    transport: Res<TransportResource>,
    config: Res<EmulatorConfig>,
    entities: Res<TerminalEntities>,
    mut glyph_cache: ResMut<GlyphCache>,
    mut images: ResMut<Assets<Image>>,
    mut sprites: Query<&mut Sprite>,
    mut transforms: Query<&mut Transform>,
    mut visibility: Query<&mut Visibility>,
) {
    let ctx = terminal.parser.ctx();
    let coverage = coverage_map(ctx);
    let connected = transport.is_connected();
    let socket_blocked = ctx.routing.is_blocked(Module::Socket);

    //row 0 is the service row, it is drawn like the rest of the screen
    for y in 0..=SCREEN_ROWS {
        for x in 1..=SCREEN_COLUMNS {
            let index = cell_index(x, y);
            let cell = ctx.grid.cell(x, y);
            let owner = coverage[index];
            let background_entity = entities.cells[index].background;
            let foreground_entity = entities.cells[index].foreground;

            let Some(owner_index) = owner else {
                if let Ok(mut visible) = visibility.get_mut(background_entity) {
                    *visible = Visibility::Hidden;
                }
                if let Ok(mut visible) = visibility.get_mut(foreground_entity) {
                    *visible = Visibility::Hidden;
                }
                continue;
            };

            if owner_index != index {
                if let Ok(mut visible) = visibility.get_mut(background_entity) {
                    *visible = Visibility::Hidden;
                }
                if let Ok(mut visible) = visibility.get_mut(foreground_entity) {
                    *visible = Visibility::Hidden;
                }
                continue;
            }

            let owner_cell = cell;
            //the last columns of the service row belong to the terminal, what
            //the stream puts there is not shown (p32)
            let service_zone = y == 0 && x >= SERVICE_ZONE_FIRST_COLUMN;
            let indicator = service_zone
                .then(|| service_indicator(x, connected, socket_blocked))
                .flatten();

            let (fg, bg) = if service_zone {
                //the indicators are drawn in inverse video
                match indicator {
                    Some(_) => (Color::BLACK, Color::WHITE),
                    None => (Color::WHITE, Color::BLACK),
                }
            } else {
                palette_for(owner_cell, config.colors)
            };

            let width = if owner_cell.attributes.double_width { 2.0 } else { 1.0 };
            let height = if owner_cell.attributes.double_height { 2.0 } else { 1.0 };
            let position = cell_position(&config, x, y);

            if let Ok(mut sprite) = sprites.get_mut(background_entity) {
                sprite.color = bg;
                sprite.custom_size = Some(Vec2::new(
                    config.cell_size.x * width,
                    config.cell_size.y * height,
                ));
            }
            if let Ok(mut transform) = transforms.get_mut(background_entity) {
                transform.translation = position.extend(BACKGROUND_Z);
            }
            if let Ok(mut visible) = visibility.get_mut(background_entity) {
                *visible = Visibility::Inherited;
            }

            //a cell written while a DRCS set was associated is rendered from
            //the shape downloaded for its character code
            let shape = if owner_cell.attributes.drcs {
                let shapes = match owner_cell.attributes.character_set {
                    CharacterSet::G0 => &ctx.drcs_g0,
                    CharacterSet::G1 => &ctx.drcs_g1,
                };

                shapes.shape(owner_cell.content as u8)
            } else {
                None
            };

            let glyph = match indicator {
                Some(character) => Some(glyph_cache.plain_glyph(&mut images, character)),
                None if service_zone => None,
                None => glyph_cache.glyph_for(&mut images, owner_cell, shape),
            };

            let show_foreground = glyph.is_some()
                && (service_zone
                    || ((!owner_cell.attributes.blinking || terminal.blink_visible)
                        && (!owner_cell.attributes.mask || !ctx.screen_mask)));

            if let Ok(mut visible) = visibility.get_mut(foreground_entity) {
                *visible = if show_foreground {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }

            if !show_foreground {
                continue;
            }

            if let Some(handle) = glyph {
                if let Ok(mut sprite) = sprites.get_mut(foreground_entity) {
                    sprite.image = handle;
                    sprite.color = fg;
                    sprite.custom_size = Some(Vec2::new(
                        config.cell_size.x * width,
                        config.cell_size.y * height,
                    ));
                }
                if let Ok(mut transform) = transforms.get_mut(foreground_entity) {
                    transform.translation = position.extend(FOREGROUND_Z);
                }
            }
        }
    }

    let cursor_entity = entities.cursor;
    let cursor_visible = ctx.visible_cursor && terminal.blink_visible;
    if let Ok(mut visible) = visibility.get_mut(cursor_entity) {
        *visible = if cursor_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    if cursor_visible {
        //the cursor alternates the character and its background with the
        //complementary colour, it always covers a single position (p99)
        let cell = ctx.grid.cell(ctx.cursor_x, ctx.cursor_y);
        let (foreground, _) = palette_for(cell, config.colors);

        if let Ok(mut sprite) = sprites.get_mut(cursor_entity) {
            sprite.custom_size = Some(config.cell_size);
            sprite.color = foreground;
        }
        if let Ok(mut transform) = transforms.get_mut(cursor_entity) {
            transform.translation =
                cell_position(&config, ctx.cursor_x, ctx.cursor_y).extend(CURSOR_Z);
        }
    }
}

fn coverage_map(ctx: &Context) -> Vec<Option<usize>> {
    let mut coverage = vec![None; (SCREEN_COLUMNS as usize) * (SCREEN_TOTAL_ROWS as usize)];

    for y in 0..=SCREEN_ROWS {
        for x in 1..=SCREEN_COLUMNS {
            let index = cell_index(x, y);
            let cell = ctx.grid.cell(x, y);

            let width = if cell.attributes.double_width { 2 } else { 1 };
            //double height and double size are ignored in rows 0 and 1 (p93)
            let height = if cell.attributes.double_height && y > 1 {
                2
            } else {
                1
            };

            for dx in 0..width {
                for dy in 0..height {
                    let target_x = x + dx;
                    let Some(target_y) = y.checked_sub(dy) else {
                        continue;
                    };

                    if target_x == 0 || target_x > SCREEN_COLUMNS || target_y > SCREEN_ROWS {
                        continue;
                    }

                    coverage[cell_index(target_x, target_y)] = Some(index);
                }
            }
        }
    }

    coverage
}

/// Keys that only answer on an extended keyboard: the four cursor keys, which
/// send CSI sequences, or the BS, HT, LF and VT codes in the C0 mode, and the
/// Esc key.
///
/// Documented on pages 110 and 111.
fn map_editing_key(code: KeyCode, extended: bool, cursor_keys_c0: bool) -> Option<&'static [u8]> {
    if !extended {
        return None;
    }

    if code == KeyCode::Escape {
        return Some(&[0x1B]);
    }

    let index = if code == KeyCode::ArrowUp {
        0
    } else if code == KeyCode::ArrowDown {
        1
    } else if code == KeyCode::ArrowRight {
        2
    } else if code == KeyCode::ArrowLeft {
        3
    } else {
        return None;
    };

    const C0: [&[u8]; 4] = [&[0x0B], &[0x0A], &[0x09], &[0x08]];
    const CSI: [&[u8]; 4] = [
        &[0x1B, 0x5B, 0x41],
        &[0x1B, 0x5B, 0x42],
        &[0x1B, 0x5B, 0x43],
        &[0x1B, 0x5B, 0x44],
    ];

    Some(if cursor_keys_c0 {
        C0[index]
    } else {
        CSI[index]
    })
}

fn map_character(character: char) -> Option<u8> {
    if character.is_control() {
        return None;
    }

    if character.is_ascii() {
        Some(character as u8)
    } else {
        None
    }
}

fn map_shift_key(code: KeyCode) -> Option<&'static [u8]> {
    use teletel_protocol::codes::keyboard;

    if code == KeyCode::Enter || code == KeyCode::NumpadEnter {
        Some(&keyboard::ENVOI)
    } else if code == KeyCode::Tab {
        Some(&keyboard::RETOUR)
    } else {
        None
    }
}

fn map_named_key(code: KeyCode) -> Option<&'static [u8]> {
    use teletel_protocol::codes::keyboard;

    if code == KeyCode::Enter || code == KeyCode::NumpadEnter {
        Some(&[0x0D])
    } else if code == KeyCode::Space {
        Some(&[0x20])
    } else if code == KeyCode::Tab {
        Some(&keyboard::SUITE)
    } else if code == KeyCode::Backspace || code == KeyCode::Delete {
        Some(&keyboard::CORRECTION)
    } else if code == KeyCode::F1 {
        Some(&keyboard::ENVOI)
    } else if code == KeyCode::F2 {
        Some(&keyboard::RETOUR)
    } else if code == KeyCode::F3 {
        Some(&keyboard::REPETITION)
    } else if code == KeyCode::F4 {
        Some(&keyboard::GUIDE)
    } else if code == KeyCode::F5 {
        Some(&keyboard::ANNULATION)
    } else if code == KeyCode::F6 {
        Some(&keyboard::SOMMAIRE)
    } else if code == KeyCode::F7 {
        Some(&keyboard::SUITE)
    } else if code == KeyCode::F8 {
        Some(&keyboard::CONNEXION_FIN)
    } else if code == KeyCode::F9 {
        Some(&keyboard::CORRECTION)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_shows_its_state_in_the_service_row() {
        //"un F en fond inverse apparait sur la rangee 00 colonne 39" at power
        //on, which becomes a C once connected (p32 and p88)
        assert_eq!(service_indicator(39, false, false), Some('F'));
        assert_eq!(service_indicator(39, true, false), Some('C'));

        //the inhibited socket sits next to it, the rest of the zone is empty
        assert_eq!(service_indicator(37, false, true), Some('I'));
        assert_eq!(service_indicator(37, false, false), None);
        assert_eq!(service_indicator(38, true, true), None);
        assert_eq!(service_indicator(40, true, true), None);
    }

    #[test]
    fn the_indicators_sit_outside_the_zone_the_network_writes_in() {
        //zone 1 runs to column 36 and carries what the server sends (p32)
        for column in 1..SERVICE_ZONE_FIRST_COLUMN {
            assert_eq!(
                service_indicator(column, true, true),
                None,
                "column {column} is the network's"
            );
        }
    }
}

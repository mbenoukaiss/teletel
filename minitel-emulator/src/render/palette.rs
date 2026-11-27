use crate::config::{EmulatorConfig, SCREEN_COLUMNS};
use bevy::prelude::*;
use teletel_protocol::parser::Cell;

pub(super) fn cell_index(x: u8, y: u8) -> usize {
    (y as usize * SCREEN_COLUMNS as usize) + (x - 1) as usize
}

pub(super) fn cell_position(config: &EmulatorConfig, x: u8, y: u8) -> Vec2 {
    let screen = config.screen_size();
    let left = -screen.x / 2.0;
    let top = screen.y / 2.0;

    Vec2::new(
        left + (x - 1) as f32 * config.cell_size.x,
        top - (y + 1) as f32 * config.cell_size.y,
    )
}

pub(super) fn palette_for(cell: &Cell, colors: bool) -> (Color, Color) {
    let mut foreground = palette_color(cell.attributes.foreground, colors);
    let mut background = palette_color(cell.attributes.background, colors);

    if cell.attributes.invert {
        std::mem::swap(&mut foreground, &mut background);
    }

    (foreground, background)
}

/// Luminance of each of the eight videotex colours on the black and white
/// cathode ray tube of a Minitel, as a percentage of the luminance amplitude:
/// black 0, blue 40, red 50, magenta 60, green 70, cyan 80, yellow 90 and
/// white 100.
///
/// Documented on page 32.
const GREY_LEVELS: [u8; 8] = [0, 50, 70, 90, 40, 60, 80, 100];

pub(super) fn palette_color(index: u8, colors: bool) -> Color {
    let index = (index & 0b0000_0111) as usize;

    if colors {
        match index {
            0 => Color::srgb_u8(16, 16, 16),
            1 => Color::srgb_u8(222, 56, 43),
            2 => Color::srgb_u8(57, 181, 74),
            3 => Color::srgb_u8(255, 199, 6),
            4 => Color::srgb_u8(0, 111, 184),
            5 => Color::srgb_u8(118, 38, 113),
            6 => Color::srgb_u8(44, 181, 233),
            _ => Color::srgb_u8(240, 240, 240),
        }
    } else {
        //the darkest level is lifted off pure black so the tube still glows
        let level = 16 + (GREY_LEVELS[index] as u16 * (240 - 16) / 100) as u8;

        Color::srgb_u8(level, level, level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(index: u8) -> f32 {
        palette_color(index, false).to_srgba().red
    }

    #[test]
    fn test_grey_levels_follow_the_specification() {
        //blue is darker than red, magenta darker than green and yellow is the
        //brightest colour before white (p32)
        let order = [0, 4, 1, 5, 2, 6, 3, 7];

        for pair in order.windows(2) {
            assert!(
                luminance(pair[0]) < luminance(pair[1]),
                "colour {} should be darker than colour {}",
                pair[0],
                pair[1]
            );
        }
    }
}

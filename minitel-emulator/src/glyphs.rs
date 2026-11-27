use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use font8x8::{UnicodeFonts, BASIC_FONTS};
use std::collections::HashMap;
use teletel_protocol::parser::{Cell, CharacterSet};

const GLYPH_WIDTH: usize = 8;
const GLYPH_HEIGHT: usize = 10;

#[derive(Resource, Default)]
pub struct GlyphCache {
    handles: HashMap<GlyphKey, Handle<Image>>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum GlyphKey {
    Text { character: char, underline: bool },
    SemiGraphic { code: u8, separated: bool },
    /// shapes downloaded by the server, keyed by their pixels since the same
    /// code may be redefined at any time
    Drcs([u8; 10]),
}

impl GlyphCache {
    /// Image to draw over the background of the given cell, `drcs` holding the
    /// downloaded shape when the cell was written with an associated DRCS set.
    pub fn glyph_for(
        &mut self,
        images: &mut Assets<Image>,
        cell: &Cell,
        drcs: Option<&[u8; 10]>,
    ) -> Option<Handle<Image>> {
        let key = if cell.attributes.drcs {
            //the space and the delete code keep their base meaning even when a
            //DRCS set is active (Minitel 2, p36)
            match drcs {
                Some(shape) if cell.content != ' ' && cell.content != '\u{7f}' => {
                    GlyphKey::Drcs(*shape)
                }
                _ => return self.base_glyph_for(images, cell),
            }
        } else {
            return self.base_glyph_for(images, cell);
        };

        Some(self.build(images, key))
    }

    /// Image of a plain character, for what the terminal draws itself rather
    /// than decodes from the stream
    pub fn plain_glyph(&mut self, images: &mut Assets<Image>, character: char) -> Handle<Image> {
        self.build(
            images,
            GlyphKey::Text {
                character,
                underline: false,
            },
        )
    }

    fn base_glyph_for(
        &mut self,
        images: &mut Assets<Image>,
        cell: &Cell,
    ) -> Option<Handle<Image>> {
        //an underlined space still shows its line
        let underlined_space = cell.attributes.underline
            && cell.attributes.character_set == CharacterSet::G0
            && cell.content == ' ';

        if (cell.content == '\0' || cell.content == ' ') && !underlined_space {
            return None;
        }

        let key = match cell.attributes.character_set {
            CharacterSet::G0 => GlyphKey::Text {
                character: normalize_text_glyph(cell.content),
                underline: cell.attributes.underline,
            },
            CharacterSet::G1 => GlyphKey::SemiGraphic {
                code: cell.content as u8,
                separated: cell.attributes.underline,
            },
        };

        Some(self.build(images, key))
    }

    fn build(&mut self, images: &mut Assets<Image>, key: GlyphKey) -> Handle<Image> {
        if let Some(handle) = self.handles.get(&key) {
            return handle.clone();
        }

        let image = match key {
            GlyphKey::Text {
                character,
                underline,
            } => build_text_glyph(character, underline),
            GlyphKey::SemiGraphic { code, separated } => build_semigraphic_glyph(code, separated),
            GlyphKey::Drcs(shape) => build_drcs_glyph(&shape),
        };

        let handle = images.add(image);
        self.handles.insert(key, handle.clone());

        handle
    }
}

fn normalize_text_glyph(character: char) -> char {
    match character {
        '\u{7f}' => '\u{2588}',
        '\0' => ' ',
        other => other,
    }
}

fn build_text_glyph(character: char, underline: bool) -> Image {
    let bitmap = glyph_bitmap(character)
        .or_else(|| glyph_bitmap('?'))
        .unwrap_or([0; 8]);
    let mut pixels = vec![0; GLYPH_WIDTH * GLYPH_HEIGHT * 4];

    for (row, byte) in bitmap.iter().enumerate() {
        let y = row + 1;
        for x in 0..GLYPH_WIDTH {
            let bit = (byte >> x) & 1;
            if bit == 1 {
                set_pixel(&mut pixels, GLYPH_WIDTH, x, y, [255, 255, 255, 255]);
            }
        }
    }

    //the lining attribute underlines the character in alphanumeric mode (p91)
    if underline {
        for x in 0..GLYPH_WIDTH {
            set_pixel(
                &mut pixels,
                GLYPH_WIDTH,
                x,
                GLYPH_HEIGHT - 1,
                [255, 255, 255, 255],
            );
        }
    }

    new_image(pixels)
}

/// Characters of the G2 set that font8x8 does not provide, drawn as eight rows
/// of eight pixels with the least significant bit on the left, like font8x8.
///
/// The table of the G2 set is on pages 103 and 104.
fn g2_bitmap(character: char) -> Option<[u8; 8]> {
    let bitmap = match character {
        '\u{2190}' => [0x00, 0x10, 0x20, 0x7F, 0x20, 0x10, 0x00, 0x00],
        '\u{2192}' => [0x00, 0x08, 0x04, 0x7F, 0x04, 0x08, 0x00, 0x00],
        '\u{2191}' => [0x08, 0x1C, 0x2A, 0x08, 0x08, 0x08, 0x08, 0x00],
        '\u{2193}' => [0x08, 0x08, 0x08, 0x08, 0x2A, 0x1C, 0x08, 0x00],
        'Œ' => [0x7E, 0x09, 0x09, 0x7F, 0x09, 0x09, 0x79, 0x00],
        'œ' => [0x00, 0x00, 0x36, 0x49, 0x4F, 0x49, 0x36, 0x00],
        _ => return None,
    };

    Some(bitmap)
}

fn glyph_bitmap(character: char) -> Option<[u8; 8]> {
    g2_bitmap(character)
        .or_else(|| BASIC_FONTS.get(character))
        .or_else(|| font8x8::LATIN_FONTS.get(character))
        .or_else(|| font8x8::MISC_FONTS.get(character))
}

/// Draws a downloaded shape, ten rows of eight pixels with the most
/// significant bit on the left.
///
/// Documented in the Minitel 2 specification, page 36.
fn build_drcs_glyph(shape: &[u8; GLYPH_HEIGHT]) -> Image {
    let mut pixels = vec![0; GLYPH_WIDTH * GLYPH_HEIGHT * 4];

    for (y, row) in shape.iter().enumerate() {
        for x in 0..GLYPH_WIDTH {
            if row >> (GLYPH_WIDTH - 1 - x) & 1 == 1 {
                set_pixel(&mut pixels, GLYPH_WIDTH, x, y, [255, 255, 255, 255]);
            }
        }
    }

    new_image(pixels)
}

fn build_semigraphic_glyph(code: u8, separated: bool) -> Image {
    let mut pixels = vec![0; GLYPH_WIDTH * GLYPH_HEIGHT * 4];
    let value = if code == 0x7f { 0x5f } else { code };
    let pattern = (value & 0x1F) | ((value & 0x40) >> 1);
    let x_ranges = [(0usize, 4usize), (4usize, 8usize)];
    let y_ranges = [(0usize, 3usize), (3usize, 6usize), (6usize, 10usize)];

    for row in 0..3 {
        for col in 0..2 {
            let bit_index = row * 2 + col;
            if (pattern >> bit_index) & 1 == 0 {
                continue;
            }

            let (mut x0, mut x1) = x_ranges[col];
            let (mut y0, mut y1) = y_ranges[row];

            if separated {
                if col == 0 {
                    x1 = x1.saturating_sub(1);
                } else {
                    x0 += 1;
                }

                if row == 0 {
                    y1 = y1.saturating_sub(1);
                } else if row == 1 {
                    y0 += 1;
                    y1 = y1.saturating_sub(1);
                } else {
                    y0 += 1;
                }
            }

            for y in y0..y1 {
                for x in x0..x1 {
                    set_pixel(&mut pixels, GLYPH_WIDTH, x, y, [255, 255, 255, 255]);
                }
            }
        }
    }

    new_image(pixels)
}

fn set_pixel(pixels: &mut [u8], width: usize, x: usize, y: usize, rgba: [u8; 4]) {
    let offset = (y * width + x) * 4;
    pixels[offset..offset + 4].copy_from_slice(&rgba);
}

fn new_image(data: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: GLYPH_WIDTH as u32,
            height: GLYPH_HEIGHT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

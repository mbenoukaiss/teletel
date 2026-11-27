use bevy::prelude::*;
use bevy::window::WindowResolution;

pub const SCREEN_COLUMNS: u8 = 40;
pub const SCREEN_ROWS: u8 = 24;
/// The service row 0 sits above the 24 rows of the page, which the Minitel
/// draws as 320 by 250 pixels (p32 and p33)
pub const SCREEN_TOTAL_ROWS: u8 = SCREEN_ROWS + 1;
/// Width of the side panel in logical pixels. It keeps that size whatever the
/// window size, and only shrinks when the window becomes too narrow to show
/// both it and a usable screen.
pub const GUIDE_PANEL_WIDTH: f32 = 200.0;
/// Height the panel needs to show all of its sections without cutting any off
pub const GUIDE_PANEL_HEIGHT: f32 = 580.0;
pub const GUIDE_PANEL_MARGIN: f32 = 12.0;
/// Smallest share of the window the screen keeps when space runs out
const MIN_SCREEN_SHARE: f32 = 0.6;

#[derive(Resource, Clone, Debug)]
pub struct EmulatorConfig {
    pub title: String,
    pub cell_size: Vec2,
    pub window_resolution: WindowResolution,
    pub colors: bool,
}

impl Default for EmulatorConfig {
    fn default() -> Self {
        let cell_size = Vec2::new(16.0, 20.0);
        let screen_size = Vec2::new(
            SCREEN_COLUMNS as f32 * cell_size.x,
            SCREEN_TOTAL_ROWS as f32 * cell_size.y,
        );
        let padding = Vec2::new(48.0, 48.0);
        let mut resolution = screen_size + padding + Vec2::new(GUIDE_PANEL_WIDTH, 0.0);
        //open on a window the panel fits in, otherwise it starts scaled down
        resolution.y = resolution.y.max(GUIDE_PANEL_HEIGHT);

        Self {
            title: "Minitel Emulator".to_owned(),
            cell_size,
            window_resolution: WindowResolution::new(
                resolution.x.round() as u32,
                resolution.y.round() as u32,
            ),
            colors: false,
        }
    }
}

impl EmulatorConfig {
    pub fn screen_size(&self) -> Vec2 {
        Vec2::new(
            SCREEN_COLUMNS as f32 * self.cell_size.x,
            SCREEN_TOTAL_ROWS as f32 * self.cell_size.y,
        )
    }

    /// Width the side panel takes in the given window, and the factor its
    /// contents are drawn at. Both stay constant until the window is too small
    /// to leave the screen a usable area, at which point the panel shrinks.
    pub fn panel_layout(&self, window_width: f32, window_height: f32) -> (f32, f32) {
        let width_room = (window_width * (1.0 - MIN_SCREEN_SHARE)).max(0.0);
        let height_room = window_height;

        let scale = (width_room / GUIDE_PANEL_WIDTH)
            .min(height_room / GUIDE_PANEL_HEIGHT)
            .clamp(0.0, 1.0);

        (GUIDE_PANEL_WIDTH * scale, scale)
    }
}

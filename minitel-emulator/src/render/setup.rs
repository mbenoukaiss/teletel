use crate::config::{
    EmulatorConfig, GUIDE_PANEL_MARGIN, SCREEN_COLUMNS, SCREEN_ROWS, SCREEN_TOTAL_ROWS,
};
use bevy::camera::{OrthographicProjection, Projection, ScalingMode, Viewport};
use bevy::prelude::*;
use bevy::camera::visibility::RenderLayers;
use bevy::sprite::Anchor;

use super::crt::CrtMaterial;
use super::debug::*;
use super::palette::cell_position;
use super::{
    CellEntities, CursorOverlay, PanelCamera, TerminalCamera, TerminalEntities, BACKGROUND_Z,
    CURSOR_Z, DEBUG_HIGHLIGHT_Z, FOREGROUND_Z, PANEL_LAYER,
};

pub(super) fn setup_terminal(mut commands: Commands, config: Res<EmulatorConfig>) {
    let screen_size = config.screen_size();

    //the screen keeps its aspect ratio, stays centred in what the panel leaves
    //of the window and grows as much as it can, with black all around
    commands.spawn((
        Camera2d,
        Camera {
            order: 0,
            ..default()
        },
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: screen_size.x + config.cell_size.x,
                min_height: screen_size.y + config.cell_size.y,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::default(),
        CrtMaterial::default(),
        TerminalCamera,
    ));

    //the panel is drawn by its own camera, one world unit per pixel, so it
    //keeps the same size whatever the window size
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::WindowSize,
            ..OrthographicProjection::default_2d()
        }),
        Transform::default(),
        RenderLayers::layer(PANEL_LAYER),
        PanelCamera,
    ));

    // cell entities (background + foreground per cell)
    let mut cells = Vec::with_capacity((SCREEN_COLUMNS as usize) * (SCREEN_TOTAL_ROWS as usize));
    for y in 0..=SCREEN_ROWS {
        for x in 1..=SCREEN_COLUMNS {
            let position = cell_position(&config, x, y);
            let background = commands
                .spawn((
                    Sprite::from_color(Color::BLACK, config.cell_size),
                    Transform::from_translation(position.extend(BACKGROUND_Z)),
                    Anchor::BOTTOM_LEFT,
                ))
                .id();
            let foreground = commands
                .spawn((
                    Sprite::from_color(Color::NONE, config.cell_size),
                    Transform::from_translation(position.extend(FOREGROUND_Z)),
                    Anchor::BOTTOM_LEFT,
                    Visibility::Hidden,
                ))
                .id();

            cells.push(CellEntities {
                background,
                foreground,
            });
        }
    }

    let cursor = commands
        .spawn((
            Sprite::from_color(Color::srgba(1.0, 1.0, 1.0, 0.35), config.cell_size),
            Transform::from_translation(Vec3::new(0.0, 0.0, CURSOR_Z)),
            Anchor::BOTTOM_LEFT,
            Visibility::Hidden,
            CursorOverlay,
        ))
        .id();

    commands.insert_resource(TerminalEntities { cells, cursor });

    spawn_panel(&mut commands);

    // --- Debug overlay sprites ---
    commands.spawn((
        Sprite::from_color(Color::srgba(0.5, 0.5, 0.5, 0.4), config.cell_size),
        Transform::from_translation(Vec3::new(0.0, 0.0, DEBUG_HIGHLIGHT_Z)),
        Anchor::BOTTOM_LEFT,
        Visibility::Hidden,
        DebugHighlight,

    ));

    commands.spawn((
        Sprite::from_color(Color::srgba(0.5, 0.5, 0.5, 0.4), config.cell_size),
        Transform::from_translation(Vec3::new(0.0, 0.0, DEBUG_HIGHLIGHT_Z)),
        Anchor::BOTTOM_LEFT,
        Visibility::Hidden,
        DebugCursorHighlight,

    ));

    // grid overlay lines
    let grid_left = -screen_size.x / 2.0;
    let grid_top = screen_size.y / 2.0;
    let grid_bottom = grid_top - screen_size.y;
    let cw = config.cell_size.x;
    let ch = config.cell_size.y;
    let grid_strong = Color::srgba(1.0, 1.0, 1.0, 0.25);
    let grid_weak = Color::srgba(1.0, 1.0, 1.0, 0.05);

    for col in [0u8, 10, 20, 30, 40] {
        let color = if col == 0 || col == 20 || col == 40 { grid_strong } else { grid_weak };
        let x = grid_left + col as f32 * cw;
        commands.spawn((
            Sprite::from_color(color, Vec2::new(1.0, screen_size.y)),
            Transform::from_translation(Vec3::new(x, grid_bottom, DEBUG_HIGHLIGHT_Z)),
            Anchor::BOTTOM_LEFT,
            Visibility::Hidden,
            GridOverlay,
    
        ));
    }

    //the lines mark the page rows, which start below the service row
    for row in [0u8, 6, 12, 18, 24] {
        let color = if row == 0 || row == 12 || row == 24 { grid_strong } else { grid_weak };
        let line_y = grid_top - (row + 1) as f32 * ch;
        commands.spawn((
            Sprite::from_color(color, Vec2::new(screen_size.x, 1.0)),
            Transform::from_translation(Vec3::new(grid_left, line_y, DEBUG_HIGHLIGHT_Z)),
            Anchor::TOP_LEFT,
            Visibility::Hidden,
            GridOverlay,
    
        ));
    }

}

/// The side panel is a fixed list of rows, whose total height a test checks
/// against the room `GUIDE_PANEL_HEIGHT` gives them.
const KEYBOARD_ENTRIES: &[(&str, &str)] = &[
    ("F1", "Envoi"),
    ("F2", "Retour"),
    ("F3", "Repetition"),
    ("F4", "Guide"),
    ("F5", "Annulation"),
    ("F6", "Sommaire"),
    ("F7", "Suite"),
    ("F8", "Connexion/Fin"),
    ("F9", "Correction"),
    ("Tab", "Suite"),
    ("Shift+Tab", "Retour"),
    ("Enter", "CR"),
    ("Shift+Ent", "Envoi"),
    ("Bksp", "Correction"),
    ("Arrows", "Cursor *"),
    ("Esc", "Escape *"),
];

const DEBUG_ENTRIES: &[(&str, &str, Option<DebugToggleLabel>)] = &[
    ("Ctrl+G", "Grid", Some(DebugToggleLabel::Grid)),
    ("Ctrl+C", "Cursor", Some(DebugToggleLabel::Cursor)),
    ("Ctrl+M", "Mouse", Some(DebugToggleLabel::Mouse)),
    ("Ctrl+F", "CRT filter", Some(DebugToggleLabel::Crt)),
    ("Ctrl+K", "Colors", Some(DebugToggleLabel::Colors)),
    ("Ctrl+B", "Baud rate", None),
];

const INFO_ROWS: [(&str, Option<DebugInfoField>, Option<DebugInfoField>); 5] = [
    (
        "Mouse",
        Some(DebugInfoField::MouseColumn),
        Some(DebugInfoField::MouseRow),
    ),
    (
        "Cursor",
        Some(DebugInfoField::CursorColumn),
        Some(DebugInfoField::CursorRow),
    ),
    ("Baud", Some(DebugInfoField::BaudRate), None),
    ("Kbd", Some(DebugInfoField::Keyboard), None),
    ("Typing", Some(DebugInfoField::Link), None),
];

const TITLE_HEIGHT: f32 = 22.0;
const ROW_HEIGHT: f32 = 16.0;
const SECTION_GAP: f32 = 10.0;
const LABEL_OFFSET: f32 = 70.0;

/// Fills the side panel, which the panel camera draws with its top left corner
/// at the origin so every position is a plain offset from it.
fn spawn_panel(commands: &mut Commands) {
    let title_style = (
        TextFont {
            font_size: 14.0,
            ..default()
        },
        TextColor(Color::srgb(0.7, 0.7, 0.7)),
    );

    let key_style = (
        TextFont {
            font_size: 12.0,
            ..default()
        },
        TextColor(Color::srgb(0.5, 0.5, 0.5)),
    );

    let left = GUIDE_PANEL_MARGIN;
    let mut y = -GUIDE_PANEL_MARGIN;

    let title = |commands: &mut Commands, text: &str, y: f32| {
        commands.spawn((
            Text2d::new(text.to_owned()),
            title_style.clone(),
            Anchor::TOP_LEFT,
            Transform::from_translation(Vec3::new(left, y, FOREGROUND_Z)),
            RenderLayers::layer(PANEL_LAYER),
        ));
    };

    title(commands, "Keyboard", y);
    y -= TITLE_HEIGHT;

    let keyboard_entries = KEYBOARD_ENTRIES;

    for (key, label) in keyboard_entries {
        commands.spawn((
            Text2d::new((*key).to_owned()),
            key_style.clone(),
            Anchor::TOP_LEFT,
            Transform::from_translation(Vec3::new(left, y, FOREGROUND_Z)),
            RenderLayers::layer(PANEL_LAYER),
        ));
        commands.spawn((
            Text2d::new((*label).to_owned()),
            key_style.clone(),
            Anchor::TOP_LEFT,
            Transform::from_translation(Vec3::new(left + LABEL_OFFSET, y, FOREGROUND_Z)),
            RenderLayers::layer(PANEL_LAYER),
        ));
        y -= ROW_HEIGHT;
    }

    //the cursor and Esc keys stay silent until the server extends the
    //keyboard, which the Information section reports (p110 and p141)
    commands.spawn((
        Text2d::new("* extended keyboard".to_owned()),
        key_style.clone(),
        Anchor::TOP_LEFT,
        Transform::from_translation(Vec3::new(left, y, FOREGROUND_Z)),
        RenderLayers::layer(PANEL_LAYER),
    ));
    y -= ROW_HEIGHT;

    y -= SECTION_GAP;
    title(commands, "Debug", y);
    y -= TITLE_HEIGHT;

    let debug_entries = DEBUG_ENTRIES;

    let enabled_color = TextColor(Color::srgb(0.8, 0.8, 0.8));

    for (key, label, toggle) in debug_entries {
        commands.spawn((
            Text2d::new((*key).to_owned()),
            key_style.clone(),
            Anchor::TOP_LEFT,
            Transform::from_translation(Vec3::new(left, y, FOREGROUND_Z)),
            RenderLayers::layer(PANEL_LAYER),
        ));

        let mut label_entity = commands.spawn((
            Text2d::new((*label).to_owned()),
            key_style.clone(),
            Anchor::TOP_LEFT,
            Transform::from_translation(Vec3::new(left + LABEL_OFFSET, y, FOREGROUND_Z)),
            RenderLayers::layer(PANEL_LAYER),
        ));

        if let Some(toggle) = toggle {
            label_entity.insert(*toggle);

            if *toggle == DebugToggleLabel::Mouse || *toggle == DebugToggleLabel::Crt {
                label_entity.insert(enabled_color.clone());
            }
        }

        y -= ROW_HEIGHT;
    }

    y -= SECTION_GAP;
    title(commands, "Information", y);
    y -= TITLE_HEIGHT;

    let value_offset = 60.0;
    let second_value_offset = 100.0;

    let rows = INFO_ROWS;

    for (label, first, second) in rows {
        commands.spawn((
            Text2d::new(label.to_owned()),
            key_style.clone(),
            Anchor::TOP_LEFT,
            Transform::from_translation(Vec3::new(left, y, FOREGROUND_Z)),
            RenderLayers::layer(PANEL_LAYER),
        ));

        for (field, offset) in [(first, value_offset), (second, second_value_offset)] {
            let Some(field) = field else {
                continue;
            };

            let mut entity = commands.spawn((
                Text2d::new(String::new()),
                key_style.clone(),
                Anchor::TOP_LEFT,
                Transform::from_translation(Vec3::new(left + offset, y, FOREGROUND_Z)),
                RenderLayers::layer(PANEL_LAYER),
            ));

            match field {
                DebugInfoField::MouseColumn => entity.insert(DebugMouseCol),
                DebugInfoField::MouseRow => entity.insert(DebugMouseRow),
                DebugInfoField::CursorColumn => entity.insert(DebugCursorCol),
                DebugInfoField::CursorRow => entity.insert(DebugCursorRow),
                DebugInfoField::BaudRate => entity.insert(DebugBaudText),
                DebugInfoField::Keyboard => entity.insert(DebugKeyboardText),
                DebugInfoField::Link => entity.insert(DebugLinkText),
            };
        }

        y -= ROW_HEIGHT;
    }
}

#[derive(Clone, Copy)]
enum DebugInfoField {
    MouseColumn,
    MouseRow,
    CursorColumn,
    CursorRow,
    BaudRate,
    Keyboard,
    Link,
}

/// Keeps the screen as large as it can be in the window while the panel holds
/// its size in pixels on the right, with black filling whatever is left.
pub(super) fn fit_layout_to_window(
    config: Res<EmulatorConfig>,
    windows: Query<&Window>,
    mut cameras: ParamSet<(
        Query<&mut Camera, With<TerminalCamera>>,
        Query<(&mut Camera, &mut Transform, &mut Projection), With<PanelCamera>>,
    )>,
) {
    let Ok(window) = windows.single() else {
        return;
    };

    let logical = Vec2::new(window.width(), window.height());
    if logical.x <= 0.0 || logical.y <= 0.0 {
        return;
    }

    let (panel_width, panel_scale) = config.panel_layout(logical.x, logical.y);
    let factor = window.scale_factor();
    let physical = UVec2::new(window.physical_width(), window.physical_height());
    let panel_physical = (panel_width * factor).round().min(physical.x as f32) as u32;
    let screen_physical = physical.x.saturating_sub(panel_physical);

    if let Ok(mut camera) = cameras.p0().single_mut() {
        camera.viewport = (screen_physical > 0 && physical.y > 0).then(|| Viewport {
            physical_position: UVec2::ZERO,
            physical_size: UVec2::new(screen_physical, physical.y),
            ..default()
        });
    }

    if let Ok((mut camera, mut transform, mut projection)) = cameras.p1().single_mut() {
        camera.viewport = (panel_physical > 0 && physical.y > 0).then(|| Viewport {
            physical_position: UVec2::new(screen_physical, 0),
            physical_size: UVec2::new(panel_physical, physical.y),
            ..default()
        });

        if let Projection::Orthographic(ortho) = projection.as_mut() {
            //a scale above one shows more world units in the strip, which draws
            //the panel smaller when the window cannot hold it at full size
            ortho.scale = if panel_scale > 0.0 {
                1.0 / panel_scale
            } else {
                1.0
            };
        }

        //put the origin of the panel at the top left corner of its strip
        let visible = Vec2::new(panel_width, logical.y) / panel_scale.max(f32::EPSILON);
        transform.translation.x = visible.x / 2.0;
        transform.translation.y = -visible.y / 2.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GUIDE_PANEL_HEIGHT;

    /// Number of rows each section of the panel holds under its title, the
    /// keyboard one counting the note that closes it
    const SECTION_ROWS: [usize; 3] = [
        KEYBOARD_ENTRIES.len() + 1,
        DEBUG_ENTRIES.len(),
        INFO_ROWS.len(),
    ];

    /// Height the panel takes once filled, which is what it has to be given
    /// for nothing to be cut off
    fn panel_content_height() -> f32 {
        let sections = SECTION_ROWS.len() as f32;
        let rows: usize = SECTION_ROWS.iter().sum();

        GUIDE_PANEL_MARGIN * 2.0
            + sections * TITLE_HEIGHT
            + (sections - 1.0) * SECTION_GAP
            + rows as f32 * ROW_HEIGHT
    }

    #[test]
    fn the_panel_is_given_the_height_its_rows_need() {
        //below its own height the panel is drawn smaller, above it the window
        //opens with empty space nothing can use
        let needed = panel_content_height();

        assert!(
            GUIDE_PANEL_HEIGHT >= needed,
            "the panel needs {needed} and is given {GUIDE_PANEL_HEIGHT}"
        );
        assert!(
            GUIDE_PANEL_HEIGHT - needed < ROW_HEIGHT * 2.0,
            "the panel is given {GUIDE_PANEL_HEIGHT} but only needs {needed}"
        );
    }
}

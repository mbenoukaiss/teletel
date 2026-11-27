use bevy::prelude::*;
use bevy::winit::WINIT_WINDOWS;
use winit::window::Icon;

/// Drawn by `scripts/make-icon.py`, which also writes the iconset the macOS
/// bundle is built from.
const ICON: &[u8] = include_bytes!("../assets/icon.png");

/// Gives the window its icon. macOS takes the icon of an application from its
/// bundle rather than from the window, so it ignores this.
pub fn set_window_icon() {
    let image = match image::load_from_memory(ICON) {
        Ok(image) => image.into_rgba8(),
        Err(error) => {
            error!("could not decode the window icon: {error}");
            return;
        }
    };

    let (width, height) = image.dimensions();
    let icon = match Icon::from_rgba(image.into_raw(), width, height) {
        Ok(icon) => icon,
        Err(error) => {
            error!("could not build the window icon: {error}");
            return;
        }
    };

    //bevy keeps the winit windows in a thread local rather than in the world
    WINIT_WINDOWS.with_borrow(|windows| {
        for window in windows.windows.values() {
            window.set_window_icon(Some(icon.clone()));
        }
    });
}

use crate::config::EmulatorConfig;
use bevy::camera::ScalingMode;
use bevy::core_pipeline::core_2d::graph::{Core2d, Node2d};
use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_graph::{
    InternedRenderLabel, InternedRenderSubGraph, RenderLabel, RenderSubGraph,
};
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderRef;

/// CRT post-processing material. `screen_bounds` stores the UV rect of the
/// terminal area (min_x, min_y, max_x, max_y) so the effect is confined to
/// the Minitel screen and does not touch the guide panel.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType)]
pub struct CrtMaterial {
    /// Set to 1.0 to enable CRT effects, 0.0 to pass through unchanged.
    pub enabled: f32,
    pub scanline_intensity: f32,
    pub curvature: f32,
    pub vignette_intensity: f32,
    /// UV rect of the terminal: (min_x, min_y, max_x, max_y)
    pub screen_bounds: Vec4,
}

impl Default for CrtMaterial {
    fn default() -> Self {
        Self {
            enabled: 1.0,
            scanline_intensity: 0.3,
            curvature: 0.02,
            vignette_intensity: 0.25,
            screen_bounds: Vec4::new(0.0, 0.0, 1.0, 1.0),
        }
    }
}

impl FullscreenMaterial for CrtMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/crt.wgsl".into()
    }

    fn node_edges() -> Vec<InternedRenderLabel> {
        vec![
            Node2d::Tonemapping.intern(),
            Self::node_label().intern(),
            Node2d::EndMainPassPostProcessing.intern(),
        ]
    }

    fn sub_graph() -> Option<InternedRenderSubGraph> {
        Some(Core2d.intern())
    }
}

/// Recomputes the UV bounds of the terminal screen area each frame so that the
/// CRT effect adapts if the window is resized.
pub(super) fn update_crt_screen_bounds(
    mut query: Query<(&mut CrtMaterial, &Transform, &Projection, &Camera)>,
    windows: Query<&Window>,
    config: Res<EmulatorConfig>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((mut crt, transform, projection, camera)) = query.single_mut() else {
        return;
    };
    let Projection::Orthographic(ortho) = projection else {
        return;
    };
    let ScalingMode::AutoMin {
        min_width,
        min_height,
    } = ortho.scaling_mode
    else {
        return;
    };

    //the pass draws over the whole window texture, while the camera only
    //covers the part of it the panel leaves free
    let target = Vec2::new(window.physical_width() as f32, window.physical_height() as f32);
    let (viewport_position, viewport) = match &camera.viewport {
        Some(viewport) => (
            viewport.physical_position.as_vec2(),
            viewport.physical_size.as_vec2(),
        ),
        None => (Vec2::ZERO, target),
    };

    if viewport.x <= 0.0 || viewport.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return;
    }

    //AutoMin keeps both minimums and grows whichever axis has room to spare
    let aspect = viewport.x / viewport.y;
    let (visible_width, visible_height) = if aspect >= min_width / min_height {
        (min_height * aspect, min_height)
    } else {
        (min_width, min_width / aspect)
    };

    let visible_width = visible_width * ortho.scale;
    let visible_height = visible_height * ortho.scale;

    let bounds = screen_bounds_uv(
        transform.translation.truncate(),
        Vec2::new(visible_width, visible_height),
        viewport_position,
        viewport,
        target,
        &config.screen_size(),
    );

    if crt.screen_bounds != bounds {
        crt.screen_bounds = bounds;
    }
}

/// UV rect the terminal covers in the window texture the effect draws over.
///
/// The pass runs over the whole window, not over the camera viewport, so the
/// rect goes from world units to a share of the viewport and from there to a
/// share of the window.
fn screen_bounds_uv(
    camera_center: Vec2,
    visible: Vec2,
    viewport_position: Vec2,
    viewport: Vec2,
    target: Vec2,
    screen_size: &Vec2,
) -> Vec4 {
    let world_left = camera_center.x - visible.x / 2.0;
    let world_top = camera_center.y + visible.y / 2.0;
    let (screen_left, screen_right, screen_top, screen_bottom) = crt_world_bounds(screen_size);

    let to_uv = |world_x: f32, world_y: f32| {
        let inside_viewport = Vec2::new(
            (world_x - world_left) / visible.x,
            (world_top - world_y) / visible.y,
        );

        (viewport_position + inside_viewport * viewport) / target
    };

    let min = to_uv(screen_left, screen_top);
    let max = to_uv(screen_right, screen_bottom);

    Vec4::new(min.x, min.y, max.x, max.y)
}

/// Small margin so boundary sprites (grid lines at terminal edges) fall inside
/// the CRT zone and get properly barrel-distorted.
const CRT_MARGIN: f32 = 2.0;

/// Returns the CRT world-space bounds (left, right, top, bottom) expanded by
/// [`CRT_MARGIN`].
pub(super) fn crt_world_bounds(screen_size: &Vec2) -> (f32, f32, f32, f32) {
    (
        -screen_size.x / 2.0 - CRT_MARGIN,
        screen_size.x / 2.0 + CRT_MARGIN,
        screen_size.y / 2.0 + CRT_MARGIN,
        -screen_size.y / 2.0 - CRT_MARGIN,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    //a window of 1000 by 600 whose right 400 pixels are taken by the panel
    const TARGET: Vec2 = Vec2::new(1000.0, 600.0);
    const VIEWPORT: Vec2 = Vec2::new(600.0, 600.0);
    const SCREEN: Vec2 = Vec2::new(400.0, 300.0);

    /// What `ScalingMode::AutoMin` shows in a viewport of that shape
    fn auto_min(minimum: Vec2, viewport: Vec2) -> Vec2 {
        let aspect = viewport.x / viewport.y;

        if aspect >= minimum.x / minimum.y {
            Vec2::new(minimum.y * aspect, minimum.y)
        } else {
            Vec2::new(minimum.x, minimum.x / aspect)
        }
    }

    fn bounds(visible: Vec2) -> Vec4 {
        screen_bounds_uv(Vec2::ZERO, visible, Vec2::ZERO, VIEWPORT, TARGET, &SCREEN)
    }

    #[test]
    fn bounds_stay_inside_the_viewport_not_the_window() {
        //the screen fills the viewport exactly, so it covers the first 60% of
        //the window and nothing of the strip the panel occupies
        let uv = bounds(Vec2::new(400.0, 400.0));
        let expected_margin = CRT_MARGIN / 400.0 * (VIEWPORT.x / TARGET.x);

        assert!((uv.x + expected_margin).abs() < 1e-5, "left was {}", uv.x);
        assert!(
            (uv.z - (0.6 + expected_margin)).abs() < 1e-5,
            "right was {}",
            uv.z
        );
    }

    #[test]
    fn a_screen_smaller_than_the_viewport_is_centred_in_it() {
        let uv = bounds(Vec2::new(800.0, 800.0));
        let centre = (uv.x + uv.z) / 2.0;

        //centred in the viewport, which is itself the left 60% of the window
        assert!((centre - 0.3).abs() < 1e-5, "centre was {centre}");
        assert!(uv.z < 0.6, "the screen spilled into the panel: {}", uv.z);
    }

    #[test]
    fn the_panel_strip_never_falls_inside_the_bounds() {
        //whatever the window, the right hand strip is left untouched
        for width in [700.0_f32, 1000.0, 1600.0] {
            let target = Vec2::new(width, 600.0);
            let viewport = Vec2::new(width - 200.0, 600.0);
            let uv = screen_bounds_uv(
                Vec2::ZERO,
                auto_min(Vec2::splat(400.0), viewport),
                Vec2::ZERO,
                viewport,
                target,
                &SCREEN,
            );

            //the rect may only pass the viewport by the margin it is grown by
            let visible = auto_min(Vec2::splat(400.0), viewport);
            let allowance = CRT_MARGIN / visible.x * viewport.x / target.x;

            assert!(
                uv.z <= viewport.x / target.x + allowance + 1e-5,
                "bounds reached the panel at width {width}: {}",
                uv.z
            );
        }
    }
}

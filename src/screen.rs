//! Keeps the picture at 4:3, the shape of the original 800x600 game. Other window shapes get black
//! bars, so nobody sees more of the world than anyone else.
//!
//! Every pixel of art is enlarged by the same whole number, the UI and its text too, so there can never be
//! pixels of different sizes in the picture. Levels are drawn enlarged right away, so things can move by less
//! than a pixel of art. Battles are drawn small first, which keeps everything in them on the art's grid.
//! To zoom in, make the picture smaller: never draw a sprite bigger.

use macroquad::prelude::*;

/// Display scaling can make a window this many pixels smaller than asked.
const ROUNDING: f32 = 2.0;
const ASPECT: f32 = 800.0 / 600.0;

#[derive(Default)]
pub struct Screen {
    targets: Option<Targets>,
}

struct Targets {
    /// In art pixels.
    size: Vec2,
    zoom: f32,
    /// One pixel for every pixel of art.
    small: RenderTarget,
    /// The same, enlarged by a whole number. Shrinking this to fit the window keeps all pixels the same size.
    large: RenderTarget,
}

/// The area that is on screen, with a pixel to spare because the camera can be between two of them.
pub fn view(height: f32, center: Vec2) -> Rect {
    let size = vec2(height * ASPECT, height).ceil() + 2.0;
    let corner = center - (size / 2.0).ceil();
    return Rect::new(corner.x, corner.y, size.x, size.y);
}

impl Screen {
    /// Puts a picture on screen that is `height` pixels of art high, with the camera on `center`.
    /// When `smooth`, the camera moves by pixels of the window instead of jumping from one pixel of art to the next.
    /// `draw_ui` goes over it, measured from the top left of the picture.
    /// Returns the picture's place in the window, for the mouse.
    pub fn draw(
        &mut self,
        height: f32,
        center: Vec2,
        background: Color,
        smooth: bool,
        draw_world: impl FnOnce(),
        draw_ui: impl FnOnce(),
    ) -> Rect {
        let view = vec2(height * ASPECT, height);
        // Whole pixels. What is too much on the right gets cut off at the end.
        let size = view.ceil();
        let dpi = screen_dpi_scale();
        let pixels = fit(vec2(screen_width(), screen_height()) * dpi, view);
        let zoom = (pixels.h / height).ceil().max(1.0);
        if self.targets.as_ref().is_none_or(|t| (t.size, t.zoom) != (size, zoom)) {
            let small = target(size, FilterMode::Nearest);
            self.targets =
                Some(Targets { size, zoom, small, large: target(size * zoom, FilterMode::Linear) });
        }
        let Some(Targets { small, large, .. }) = &self.targets else { unreachable!("made above") };

        if smooth {
            let corner = center - (size / 2.0).floor();
            look_at(large, (corner * zoom).round() / zoom, size);
            clear_background(background);
            draw_world();
            look_at(large, Vec2::ZERO, size);
        } else {
            look_at(small, center.round() - (size / 2.0).floor(), size);
            clear_background(background);
            draw_world();
            look_at(large, Vec2::ZERO, size);
            let params = DrawTextureParams { dest_size: Some(size), ..Default::default() };
            draw_texture_ex(&small.texture, 0.0, 0.0, WHITE, params);
        }
        draw_ui();

        set_default_camera();
        clear_background(BLACK);
        let params = DrawTextureParams {
            dest_size: Some(pixels.size() / dpi),
            source: Some(Rect::new(0.0, 0.0, view.x * zoom, view.y * zoom)),
            ..Default::default()
        };
        draw_texture_ex(&large.texture, pixels.x / dpi, pixels.y / dpi, WHITE, params);
        return Rect::new(pixels.x / dpi, pixels.y / dpi, pixels.w / dpi, pixels.h / dpi);
    }
}

fn target(size: Vec2, filter: FilterMode) -> RenderTarget {
    let target = render_target(size.x as u32, size.y as u32);
    target.texture.set_filter(filter);
    return target;
}

/// Draws into `target`, which shows the area with this top left and size.
fn look_at(target: &RenderTarget, top_left: Vec2, size: Vec2) {
    set_camera(&Camera2D {
        target: top_left + size / 2.0,
        zoom: 2.0 / size,
        render_target: Some(target.clone()),
        ..Default::default()
    });
}

/// The largest centered 4:3 area, in whole pixels. When a whole-number zoom of `view` is only a
/// rounding error away it uses that, because then nothing needs scaling and the picture stays sharp.
fn fit(window: Vec2, view: Vec2) -> Rect {
    let width = window.x.min(window.y * ASPECT);
    let sharp = view * (width / view.x).round().max(1.0);
    let near = (sharp.x - width).abs() <= ROUNDING;
    let size = if near { sharp } else { vec2(width, width / ASPECT).round().max(Vec2::ONE) };
    let corner = ((window - size) / 2.0).trunc();
    return Rect::new(corner.x, corner.y, size.x, size.y);
}

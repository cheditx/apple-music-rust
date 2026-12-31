//! The apple, rasterized from its SVG path.

use crate::glyphs::Glyph;
use rust_glass::prelude::*;

/// The path and its `viewBox`.
const APPLE: &str = "M16.078 6.56c-2.164-.16-4 1.214-5.027 1.214-1.04 0-2.645-1.18-4.344-1.148-2.23.035-4.289 1.305-5.441 3.309-2.317 4.039-.59 10.023 1.668 13.3 1.105 1.602 2.421 3.407 4.152 3.344 1.668-.066 2.297-1.082 4.312-1.082 2.012 0 2.579 1.082 4.34 1.047 1.793-.031 2.93-1.633 4.028-3.242 1.27-1.86 1.789-3.66 1.82-3.754-.04-.016-3.496-1.348-3.531-5.344-.032-3.34 2.718-4.945 2.843-5.023-1.558-2.305-3.968-2.559-4.82-2.621m-1.336-2.164c.922-1.114 1.54-2.668 1.371-4.215-1.324.054-2.925.886-3.875 2-.851.988-1.597 2.57-1.394 4.082 1.476.117 2.98-.75 3.898-1.867";
const APPLE_VIEW: (f32, f32) = (21.75, 26.6);

/// Draws the apple `width` points wide, centered on `center`.
pub(super) fn draw_apple(ui: &mut Ui, center: Vec2, width: f32, color: Color) {
    draw_apple_growing(ui, center, width, color, 1.0);
}

/// Draws the apple on its way to `width`, which it has at `grown` 1.
pub(super) fn draw_apple_growing(ui: &mut Ui, center: Vec2, width: f32, color: Color, grown: f32) {
    let height = width * APPLE_VIEW.1 / APPLE_VIEW.0;
    let corner = center - vec2(width, height) * 0.5;
    Glyph::new("apple-mark", APPLE_VIEW, APPLE).draw_growing(ui, corner, height, color, grown);
}

/// The apple `width` pixels wide in the middle of a square of `side` pixels: how
/// much of each one it covers.
pub(super) fn apple_coverage(side: u32, width: f32) -> Vec<u8> {
    let scale = width / APPLE_VIEW.0;
    let corner = |length: f32| (side as f32 - length * scale) * 0.5;
    let place = zeno::Transform::scale(scale, scale)
        .then_translate(corner(APPLE_VIEW.0), corner(APPLE_VIEW.1));
    Glyph::new("apple-mark", APPLE_VIEW, APPLE).coverage((side, side), place)
}

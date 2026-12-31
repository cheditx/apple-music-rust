//! The apple in two rings of blue dots, the mark of the Apple Account.

use std::f32::consts::TAU;

use rust_glass::prelude::*;

use crate::glass::logo;
use crate::theme::colors;

/// Width of the whole mark, in points.
pub(super) const BADGE: f32 = 92.0;
/// Radius of the outer ring, from its middle to that of its dots.
const RING: f32 = BADGE * 0.5 / 1.087;
const DOTS: usize = 18;

/// Draws it `size` times as large as it is on a page.
pub(super) fn draw(ui: &mut Ui, center: Vec2, size: f32, opacity: f32) {
    let ring = RING * size;
    let light = colors::SYSTEM_BLUE.fade(0.62 * opacity);
    // Radius of each ring, of its dots, and how far it is turned, in dots.
    for (radius, dot, turned) in [(1.0, 0.087, 0.0), (0.787, 0.054, 0.5)] {
        for index in 0..DOTS {
            let angle = (index as f32 + turned) / DOTS as f32 * TAU;
            let at = center + vec2(angle.sin(), -angle.cos()) * radius * ring;
            let dot = Rect::from_center_size(at, Vec2::splat(dot * ring * 2.0));
            ui.painter().fill(dot, Corner::Capsule, light);
        }
    }
    let apple = colors::SYSTEM_BLUE.fade(opacity);
    logo::draw_apple(ui, center - vec2(0.0, 0.03 * ring), 0.61 * ring, apple);
}

pub(super) fn account_badge(ui: &mut Ui) {
    let area = ui.allocate(vec2(ui.available_width(), BADGE));
    draw(ui, area.center(), 1.0, 1.0);
}

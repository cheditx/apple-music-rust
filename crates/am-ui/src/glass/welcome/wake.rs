//! The apple shown at the start, which runs together into the drop the first
//! greeting is written with.

use std::sync::LazyLock;

use rust_glass::geometry::lerp;
use rust_glass::prelude::*;

use super::picture::Pixels;
use crate::glass::logo;

/// Points the distances are kept at, on each side of a square.
const GRID: usize = 112;
/// Side of the square, in widths of the apple.
pub(super) const SPAN: f32 = 1.7;
/// Radius of the drop, in widths of the apple.
pub(super) const DROP: f32 = 0.4;

/// How far each point is from the outline of the apple, less than zero inside.
pub(super) struct Apple {
    distances: Vec<f32>,
}

/// Takes a few milliseconds to make.
pub(super) static APPLE: LazyLock<Apple> = LazyLock::new(Apple::new);

impl Apple {
    fn new() -> Self {
        let coverage = logo::apple_coverage(GRID as u32, GRID as f32 / SPAN);
        let inside = |x: usize, y: usize| coverage[y * GRID + x] > 127;
        let place = |x: usize, y: usize| vec2(x as f32, y as f32);
        // The outline runs between two points of which only one is inside.
        let mut outline = Vec::new();
        for y in 0..GRID - 1 {
            for x in 0..GRID - 1 {
                if inside(x, y) != inside(x + 1, y) {
                    outline.push(place(x, y) + vec2(0.5, 0.0));
                }
                if inside(x, y) != inside(x, y + 1) {
                    outline.push(place(x, y) + vec2(0.0, 0.5));
                }
            }
        }
        let distances = (0..GRID * GRID)
            .map(|index| {
                let (x, y) = (index % GRID, index / GRID);
                let squares = outline.iter().map(|&point| {
                    let away = point - place(x, y);
                    away.dot(away)
                });
                let away = squares.fold(f32::MAX, f32::min).sqrt() * SPAN / GRID as f32;
                if inside(x, y) {
                    -away
                } else {
                    away
                }
            })
            .collect();
        Self { distances }
    }

    /// The distance at a point, from 0 to 1 on both sides of the square.
    fn distance(&self, at: Vec2) -> f32 {
        let side = |value: f32| (value * GRID as f32 - 0.5).clamp(0.0, GRID as f32 - 1.001);
        let (x, y) = (side(at.x), side(at.y));
        let (left, top) = (x as usize, y as usize);
        let row = |y: usize| {
            let start = y * GRID + left;
            lerp(self.distances[start], self.distances[start + 1], x.fract())
        };
        lerp(row(top), row(top + 1), y.fract())
    }

    /// The apple on its way to the drop, which it is at `turned` 1, in a square
    /// of `side` pixels.
    pub(super) fn picture(&self, side: u32, turned: f32) -> Pixels {
        let mut rgba = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                let at = vec2(x as f32 + 0.5, y as f32 + 0.5) / side as f32;
                let round = (at - vec2(0.5, 0.5)).length() * SPAN - DROP;
                let away = lerp(self.distance(at), round, turned);
                let cover = (0.5 - away * side as f32 / SPAN).clamp(0.0, 1.0);
                rgba.extend([255, 255, 255, (cover * 255.0 + 0.5) as u8]);
            }
        }
        (side, side, rgba)
    }
}

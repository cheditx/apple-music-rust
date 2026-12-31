//! What hides the name of the listener: the invisible ink of Messages. Measured
//! on an iPhone: the grains gather where each letter was, so that the words can
//! be guessed and not read. They are 0.7 to 1.8 points wide, move by about 5
//! points a second and are gone before a second.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use rust_glass::prelude::*;

/// The name under the ink is this one for everyone, never the true one: even
/// its length would say something.
const DECOY: &str = "John Appleseed";
/// Grains on each square point of a letter.
const DENSITY: f32 = 0.2;
/// They move by a sixth of a point meanwhile: more frames would not show.
const FRAME: Duration = Duration::from_millis(33);

struct Grain {
    at: Vec2,
    size: f32,
    strength: f32,
}

/// A number from 0 to 1, always the same for the same grain.
fn chance(grain: u32, turn: u32, of: u32) -> f32 {
    let mut hash = grain.wrapping_mul(0x9E37_79B1) ^ turn.wrapping_mul(0x85EB_CA77) ^ (of << 24);
    for _ in 0..2 {
        hash = (hash ^ (hash >> 15)).wrapping_mul(0x2C1B_3C6D);
    }
    (hash >> 8) as f32 / (1 << 24) as f32
}

/// A grain of a letter at `time`. It starts again elsewhere when its life ends.
fn grain(index: u32, letter: Rect, time: f64) -> Grain {
    let life = 0.5 + 0.5 * chance(index, 0, 0);
    let lives = time / f64::from(life) + f64::from(chance(index, 0, 1));
    let (turn, age) = (lives as u32, lives.fract() as f32);
    let own = |of| chance(index, turn, of);
    let (sin, cos) = (own(2) * TAU).sin_cos();
    let way = (2.0 + 6.0 * own(3)) * life * age;
    let from = letter.min + vec2(letter.width() * own(4), letter.height() * own(5));
    Grain {
        at: from + vec2(cos, sin) * way,
        size: 0.7 + 1.1 * own(6),
        strength: (age * PI).sin() * (0.4 + 0.6 * own(7)),
    }
}

/// Where the body of a letter is, between two carets around `baseline`.
fn letter(name: char, from: f32, to: f32, baseline: f32, size: f32) -> Rect {
    let tall = name.is_uppercase() || "bdfhklt".contains(name);
    let top = if tall { 0.71 } else { 0.52 };
    let tail = if "gjpqy".contains(name) { 0.2 } else { 0.0 };
    let min = vec2(from + size * 0.06, baseline - size * top);
    Rect {
        min,
        max: vec2((to - size * 0.06).max(min.x), baseline + size * tail),
    }
}

/// Draws the ink from `start`, the middle of its left side, in place of a text
/// of this `style`.
pub(super) fn draw(ui: &mut Ui, start: Vec2, style: &TextStyle, color: Color, shown: f32) {
    let id = Id::new("invisible-ink");
    let mut time = ui.ctx.get::<f64>(id);
    // Nobody works in this window otherwise: it rests like the others.
    if ui.ctx.input.focused && !ui.ctx.theme.reduce_motion {
        time += f64::from(ui.ctx.dt);
        ui.ctx.set(id, time);
        ui.ctx.request_repaint_after(FRAME);
    }
    let words = ui.layout_text(DECOY, style);
    let at = start - vec2(0.0, words.size.y * 0.5);
    let mut painter = ui.painter();
    painter.text_soft(at, &words, color.fade(0.3 * shown), 1.0, at, 2.5);
    let mut first = 0;
    for (index, name) in DECOY.char_indices().filter(|(_, name)| *name != ' ') {
        let (from, ..) = words.caret(index);
        let (to, ..) = words.caret(index + 1);
        let place = letter(name, from, to, words.baseline, words.font_size);
        let count = (place.width() * place.height() * DENSITY).ceil() as u32;
        for index in first..first + count {
            let grain = grain(index, place, time);
            let dot = Rect::from_center_size(at + grain.at, Vec2::splat(grain.size));
            painter.fill(dot, Corner::Capsule, color.fade(grain.strength * shown));
        }
        first += count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grains_fade_in_and_out_near_their_letter() {
        let place = letter('p', 20.0, 28.0, 12.0, 13.0);
        assert!(place.min.y > 5.0 && place.max.y > 14.0, "{place:?}");
        for index in 0..80 {
            let mut last = grain(index, place, 0.0);
            for frame in 1..600 {
                let next = grain(index, place, f64::from(frame) / 60.0);
                assert!((0.7..=1.8).contains(&next.size) && (0.0..=1.0).contains(&next.strength));
                assert!(place.expand(8.0).contains(next.at), "{:?}", next.at);
                // It is out of sight when it starts again elsewhere.
                let moved = (next.at - last.at).length();
                assert!(moved < 0.2 || last.strength.min(next.strength) < 0.12);
                last = next;
            }
        }
    }
}

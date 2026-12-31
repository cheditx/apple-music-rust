//! Greetings written by hand: each one is the path of the pen, so it can be
//! drawn while it is being written.
//!
//! Points are `x,y`; the pen runs through them in a smooth curve. `!` marks a
//! corner, `|` lifts the pen and `@x,y,r` is a circle.

use rust_glass::geometry::lerp;
use rust_glass::prelude::*;

use letters::{knots, Knot, CYRILLIC, LETTERS, SIGNS};

mod letters;

/// Slant of the joined letters.
const SLANT: f32 = 0.15;
/// Distance between two signs.
const SIGN_ADVANCE: f32 = 108.0;
/// Pieces a curve is drawn with between two points.
const STEPS: usize = 12;
/// Height from which a letter that ends there leads to the top of the next one.
const HIGH: f32 = 36.0;
/// Length of path a lift of the pen is worth, as a pause.
const LIFT: f32 = 26.0;
/// Width of the line, in the units of the paths.
pub(super) const WIDTH: f32 = 11.6;

/// A greeting ready to be drawn.
pub(super) struct Ink {
    strokes: Vec<Vec<Vec2>>,
    /// What the middle of the line covers, around the point words are centred on.
    pub(super) bounds: Rect,
    /// Length of the whole path, pauses included.
    pub(super) length: f32,
}

/// Evens out the bends between knots, leaving the ends in place. Letters need
/// it: their knots are few and the pen turns tightly around them.
fn relax(line: Vec<Vec2>) -> Vec<Vec2> {
    const SPACING: f32 = 2.5;
    const PASSES: usize = 6;
    let Some(&last) = line.last() else {
        return line;
    };
    let mut even = vec![line[0]];
    let mut left = SPACING;
    for pair in line.windows(2) {
        let length = (pair[1] - pair[0]).length();
        let mut at = left;
        while at < length {
            even.push(pair[0].lerp(pair[1], at / length));
            at += SPACING;
        }
        left = at - length;
    }
    even.push(last);
    for _ in 0..PASSES {
        let before = even.clone();
        for index in 1..even.len() - 1 {
            even[index] = before[index] * 0.5 + (before[index - 1] + before[index + 1]) * 0.25;
        }
    }
    even
}

/// The curve through the knots, broken at the corners.
fn smooth(knots: &[Knot], joined: bool) -> Vec<Vec2> {
    let mut line = Vec::new();
    let mut add = |run: &[Vec2]| {
        let mut part = Vec::new();
        curve(run, &mut part);
        line.extend(if joined { relax(part) } else { part });
    };
    let mut run: Vec<Vec2> = Vec::new();
    for &(point, corner) in knots {
        run.push(point);
        if corner && run.len() > 1 {
            add(&run);
            run = vec![point];
        }
    }
    add(&run);
    line
}

/// A centripetal Catmull-Rom spline, which never overshoots between knots.
fn curve(run: &[Vec2], line: &mut Vec<Vec2>) {
    let (Some(&first), Some(&last)) = (run.first(), run.last()) else {
        return;
    };
    if run.len() == 1 {
        return;
    }
    let closed = run.len() > 3 && (first - last).length() < 0.01;
    let before = if closed {
        run[run.len() - 2]
    } else {
        first * 2.0 - run[1]
    };
    let after = if closed {
        run[1]
    } else {
        last * 2.0 - run[run.len() - 2]
    };
    let mut points = vec![before];
    points.extend_from_slice(run);
    points.push(after);
    let gap = |a: Vec2, b: Vec2| (b - a).length().sqrt().max(1e-3);
    for four in points.windows(4) {
        let [a, b, c, d] = four else { continue };
        let (a, b, c, d) = (*a, *b, *c, *d);
        let t1 = gap(a, b);
        let t2 = t1 + gap(b, c);
        let t3 = t2 + gap(c, d);
        let mix =
            |p: Vec2, q: Vec2, from: f32, to: f32, t: f32| p.lerp(q, (t - from) / (to - from));
        for step in 0..=STEPS {
            let t = lerp(t1, t2, step as f32 / STEPS as f32);
            let (ab, bc, cd) = (
                mix(a, b, 0.0, t1, t),
                mix(b, c, t1, t2, t),
                mix(c, d, t2, t3, t),
            );
            line.push(mix(
                mix(ab, bc, 0.0, t2, t),
                mix(bc, cd, t1, t3, t),
                t1,
                t2,
                t,
            ));
        }
    }
}

fn joined(word: &str) -> Option<Vec<Vec<Vec2>>> {
    let shift = |knots: Vec<Knot>, x: f32| -> Vec<Knot> {
        knots
            .into_iter()
            .map(|(point, corner)| (point + vec2(x, 0.0), corner))
            .collect()
    };
    let mut pen: Vec<Knot> = Vec::new();
    let mut marks = Vec::new();
    let mut x = 0.0;
    for letter in word.chars() {
        let letter = CYRILLIC
            .iter()
            .find(|(cyrillic, _)| *cyrillic == letter)
            .map_or(letter, |(_, latin)| *latin);
        let (_, advance, path) = LETTERS.iter().find(|entry| entry.0 == letter)?;
        let mut parts = path.split('|');
        let line = shift(knots(parts.next()?), x);
        let from = match pen.last() {
            // A round letter begins with its own shape, the others with a stroke
            // that leads to them.
            None if "aco".contains(letter) => line.iter().position(|(_, corner)| *corner)?,
            None => {
                pen.push((vec2(-6.0, 9.0), false));
                0
            }
            // Straight across, rather than down to the line and up again. Only
            // the eye of an `e` is lower.
            Some((end, _)) if end.y > HIGH => {
                pen.pop();
                let across = line.iter().position(|(point, _)| point.y >= HIGH)?;
                if letter == 'e' {
                    1
                } else {
                    across
                }
            }
            Some(_) => 0,
        };
        pen.extend(&line[from..]);
        marks.extend(parts.map(|mark| shift(knots(mark), x)));
        x += advance;
    }
    // Dots and accents come after the word, as when writing by hand.
    let slanted = |knots: Vec<Knot>| -> Vec<Vec2> {
        let shaped: Vec<Knot> = knots
            .into_iter()
            .map(|(p, corner)| (vec2(p.x + p.y * SLANT, -p.y), corner))
            .collect();
        smooth(&shaped, true)
    };
    Some(std::iter::once(pen).chain(marks).map(slanted).collect())
}

fn signs(word: &str) -> Vec<Vec<Vec2>> {
    let mut strokes = Vec::new();
    let mut x = 0.0;
    for sign in word.chars() {
        let Some((_, path)) = SIGNS.iter().find(|entry| entry.0 == sign) else {
            continue;
        };
        // Kana are smaller than the other signs, around the same middle line.
        let size = if ('ぁ'..='ん').contains(&sign) {
            0.78
        } else {
            1.0
        };
        let origin = vec2(x, 50.0 * (1.0 - size));
        strokes.extend(path.split('|').map(|stroke| {
            smooth(&knots(stroke), false)
                .into_iter()
                .map(|point| point * size + origin)
                .collect()
        }));
        x += SIGN_ADVANCE * size;
    }
    strokes
}

/// A straight piece of the path, and how far along it is.
pub(super) struct Piece {
    pub(super) from: Vec2,
    pub(super) to: Vec2,
    pub(super) start: f32,
    pub(super) length: f32,
}

impl Ink {
    pub(super) fn new(word: &str) -> Self {
        let written = joined(word);
        // Words share a line: what hangs below it does not push them up.
        let (mut strokes, middle) = match written {
            Some(strokes) => (strokes, -44.0),
            None => (signs(word), 50.0),
        };
        let xs = strokes.iter().flatten().map(|point| point.x);
        let (left, right) = xs.fold((f32::MAX, f32::MIN), |(l, r), x| (l.min(x), r.max(x)));
        let center = vec2((left + right) * 0.5, middle);
        let mut bounds = Rect::from_center_size(Vec2::ZERO, Vec2::ZERO);
        for point in strokes.iter_mut().flatten() {
            *point -= center;
            bounds.min = bounds.min.min(*point);
            bounds.max = bounds.max.max(*point);
        }
        let mut ink = Self {
            strokes,
            bounds,
            length: 0.0,
        };
        ink.length = ink.pieces().map(|p| p.start + p.length).fold(0.0, f32::max);
        ink
    }

    /// The path, in the order it is written.
    pub(super) fn pieces(&self) -> impl Iterator<Item = Piece> + '_ {
        let mut start = -LIFT;
        self.strokes.iter().flat_map(move |stroke| {
            start += LIFT;
            let pieces: Vec<Piece> = stroke
                .windows(2)
                .map(|pair| {
                    let length = (pair[1] - pair[0]).length();
                    start += length;
                    Piece {
                        from: pair[0],
                        to: pair[1],
                        start: start - length,
                        length,
                    }
                })
                .collect();
            pieces
        })
    }

    /// Where the pen is when `part` of the path is written.
    pub(super) fn pen(&self, part: f32) -> Vec2 {
        let along = part * self.length;
        let mut at = Vec2::ZERO;
        for piece in self.pieces().take_while(|piece| piece.start <= along) {
            let share = (along - piece.start) / piece.length.max(1e-6);
            at = piece.from.lerp(piece.to, share.min(1.0));
        }
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_greeting_has_all_its_signs() {
        for greeting in super::super::texts::GREETINGS {
            let known = |sign: char| {
                LETTERS.iter().any(|entry| entry.0 == sign)
                    || SIGNS.iter().any(|entry| entry.0 == sign)
                    || CYRILLIC.iter().any(|entry| entry.0 == sign)
            };
            assert!(greeting.word.chars().all(known), "{}", greeting.word);
            let ink = Ink::new(greeting.word);
            assert!(ink.strokes.iter().all(|stroke| stroke.len() > 1));
            assert!(ink.length > 200.0 && ink.length.is_finite());
        }
    }
}

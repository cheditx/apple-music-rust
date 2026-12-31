//! A greeting in one even line, written and wiped along its path. Where the line
//! meets itself the two are one shape: nothing shows of the way it was written.

use rust_glass::geometry::smoothstep;
use rust_glass::prelude::*;

use super::ink::{Ink, WIDTH};

/// Pixels left empty around the line.
const MARGIN: f32 = 2.0;
/// Times the pen is told apart when it comes back over a pixel.
const PASSES: usize = 4;
/// Path after which the pen over the same pixel is a new pass, not a bend.
const APART: f32 = WIDTH * 2.2;
/// Share of the path over which a greeting takes the place of another.
pub(super) const SOFT: f32 = 0.17;

/// The pen over a pixel: where along the path it first covers the most of it, and
/// how much that is.
#[derive(Clone, Copy, Default)]
struct Pass {
    at: f32,
    cover: f32,
}

/// What of the path shows.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Shown {
    Whole,
    /// Up to the round tip of the pen.
    Written(f32),
    /// Behind, or ahead of, a soft front.
    Arriving(f32),
    Leaving(f32),
}

pub(super) struct Word {
    pub(super) ink: Ink,
    /// Pixels to a unit of the path.
    pub(super) scale: f32,
    size: (u32, u32),
    /// The area of the picture, in units of the path.
    pub(super) area: Rect,
    /// The pixels the line covers, with the passes over each in the order they
    /// are written.
    lit: Vec<(usize, [Pass; PASSES])>,
}

impl Word {
    /// Draws the first `part` of the path.
    pub(super) fn new(ink: Ink, scale: f32, part: f32) -> Self {
        let reach = WIDTH * 0.5 * scale + 1.0;
        let end = part * ink.length;
        let pieces = || ink.pieces().take_while(move |piece| piece.start < end);
        let mut covered = Rect {
            min: ink.pen(0.0),
            max: ink.pen(0.0),
        };
        for piece in pieces() {
            for point in [piece.from, piece.to] {
                covered.min = covered.min.min(point);
                covered.max = covered.max.max(point);
            }
        }
        let area = covered.expand((reach + MARGIN) / scale);
        let pixels = |length: f32| (length * scale).ceil().max(1.0) as u32;
        let size = (pixels(area.width()), pixels(area.height()));
        let area = Rect {
            min: area.min,
            max: area.min + vec2(size.0 as f32, size.1 as f32) / scale,
        };

        let count = (size.0 * size.1) as usize;
        let mut passes = vec![[Pass::default(); PASSES]; count];
        // The pass each pixel is at, and where the pen was last seen from it.
        let mut latest = vec![0usize; count];
        let mut seen = vec![f32::MIN; count];
        for piece in pieces() {
            let from = (piece.from - area.min) * scale;
            let along = (piece.to - area.min) * scale - from;
            let square = along.dot(along).max(1e-9);
            let column = |x: f32| (x.max(0.0) as u32).min(size.0);
            let row = |y: f32| (y.max(0.0) as u32).min(size.1);
            let to = from + along;
            for y in row(from.y.min(to.y) - reach)..row(from.y.max(to.y) + reach + 1.0) {
                for x in column(from.x.min(to.x) - reach)..column(from.x.max(to.x) + reach + 1.0) {
                    let away = vec2(x as f32 + 0.5, y as f32 + 0.5) - from;
                    let share = (away.dot(along) / square).clamp(0.0, 1.0);
                    let distance = (away - along * share).length();
                    if distance >= reach {
                        continue;
                    }
                    let index = (y * size.0 + x) as usize;
                    let at = piece.start + piece.length * share;
                    let again = seen[index] > f32::MIN && at - seen[index] > APART;
                    if again && latest[index] + 1 < PASSES {
                        latest[index] += 1;
                    }
                    seen[index] = at;
                    let pass = &mut passes[index][latest[index]];
                    let cover = (reach - 0.5 - distance).clamp(0.0, 1.0);
                    if cover > pass.cover {
                        *pass = Pass {
                            at: at / ink.length,
                            cover,
                        };
                    }
                }
            }
        }
        let covered = |passes: &[Pass; PASSES]| passes.iter().any(|pass| pass.cover > 0.0);
        let lit = passes.into_iter().enumerate();
        Self {
            ink,
            scale,
            size,
            area,
            lit: lit.filter(|(_, passes)| covered(passes)).collect(),
        }
    }

    /// The picture of what is `shown`: its size and its pixels.
    pub(super) fn picture(&self, shown: Shown) -> (u32, u32, Vec<u8>) {
        let (width, height) = self.size;
        let mut rgba = [255, 255, 255, 0].repeat((width * height) as usize);
        let mut show = |index: usize, cover: f32| {
            let alpha = &mut rgba[index * 4 + 3];
            *alpha = (*alpha).max((cover * 255.0 + 0.5) as u8);
        };
        for (index, passes) in &self.lit {
            for pass in passes {
                show(*index, pass.cover * seen_at(shown, pass.at));
            }
        }
        // The end of the line is round.
        if let Shown::Written(part) = shown {
            let radius = WIDTH * 0.5 * self.scale;
            let tip = (self.ink.pen(part) - self.area.min) * self.scale;
            let span = |middle: f32, end: u32| {
                let near = |at: f32| (at.max(0.0) as u32).min(end);
                near(middle - radius - 1.0)..near(middle + radius + 2.0)
            };
            for y in span(tip.y, height) {
                for x in span(tip.x, width) {
                    let away = (vec2(x as f32, y as f32) + vec2(0.5, 0.5) - tip).length();
                    let cover = (radius + 0.5 - away).clamp(0.0, 1.0);
                    show((y * width + x) as usize, cover);
                }
            }
        }
        (width, height, rgba)
    }
}

/// How much of a point `at` this share of the path is there.
fn seen_at(shown: Shown, at: f32) -> f32 {
    match shown {
        Shown::Whole => 1.0,
        Shown::Written(part) => f32::from(at <= part),
        Shown::Arriving(front) => smoothstep(0.0, 1.0, (front - at) / SOFT),
        Shown::Leaving(front) => 1.0 - smoothstep(0.0, 1.0, (front - at) / SOFT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(word: &Word, shown: Shown) -> usize {
        let (_, _, rgba) = word.picture(shown);
        rgba.chunks_exact(4).filter(|pixel| pixel[3] > 100).count()
    }

    #[test]
    fn a_greeting_takes_the_place_of_another_along_its_path() {
        let word = Word::new(Ink::new("hello"), 1.2, 1.0);
        let whole = lit(&word, Shown::Whole);
        assert!(whole > 3000);
        assert_eq!(lit(&word, Shown::Written(1.0)), whole);
        assert_eq!(lit(&word, Shown::Arriving(1.0 + SOFT)), whole);
        assert_eq!(lit(&word, Shown::Arriving(0.0)), 0);
        assert_eq!(lit(&word, Shown::Leaving(0.0)), whole);
        assert_eq!(lit(&word, Shown::Leaving(1.0 + SOFT)), 0);
        let half = lit(&word, Shown::Written(0.5));
        assert!(half > whole / 4 && half < whole * 3 / 4);
    }

    #[test]
    fn the_line_is_one_shape_where_the_pen_comes_back() {
        for greeting in ["hello", "merhaba", "ahoj", "你好"] {
            let word = Word::new(Ink::new(greeting), 1.2, 1.0);
            let (width, _, rgba) = word.picture(Shown::Whole);
            let pieces: Vec<_> = word.ink.pieces().collect();
            for (index, pixel) in rgba.chunks_exact(4).enumerate() {
                let index = index as u32;
                let at = vec2((index % width) as f32 + 0.5, (index / width) as f32 + 0.5);
                let at = word.area.min + at / word.scale;
                let inside = pieces.iter().any(|piece| {
                    let along = piece.to - piece.from;
                    let share = (at - piece.from).dot(along) / along.dot(along).max(1e-9);
                    let near = piece.from + along * share.clamp(0.0, 1.0);
                    (at - near).length() < WIDTH * 0.5 - 1.0
                });
                assert!(!inside || pixel[3] == 255, "{greeting} at {at:?}");
            }
        }
    }
}

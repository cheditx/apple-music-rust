//! The words of the greeting and the drop that writes the first of them, at each
//! moment of their time on screen.

use std::sync::LazyLock;
use std::thread::JoinHandle;

use rust_glass::geometry::smoothstep;
use rust_glass::prelude::*;

use super::ink::{self, Ink};
use super::look;
use super::picture::{Picture, Pixels};
use super::texts::GREETINGS;
use super::wake::{APPLE, DROP, SPAN};
use super::word::{Shown, Word, SOFT};
use crate::glass::logo;

/// Seconds from the start: the apple turns into the drop.
pub(super) const TURN: (f64, f64) = (1.1, 1.37);
/// Seconds each greeting has, the first takes to be written and the others to
/// take the place of the one before.
pub(super) const CYCLE: f64 = 3.45;
const WRITE: f64 = 1.8;
const SWAP: f64 = 0.75;
/// How much larger the first strokes are, and how soon they are as the others.
const NEAR: f32 = 4.8;
const RECEDE: f32 = 7.5;
/// Under this size the whole greeting is shown, no longer its first strokes.
const NEAR_ENOUGH: f32 = 1.5;
/// Share of the path written by then, and a little more.
const OPENING: f32 = 0.26;
/// How much finer they are drawn, as they are shown large.
const LARGE: f32 = 3.0;
/// Width of the first greeting, in units of its path. It is 0.43 of the width of
/// an iPhone, and the others are as large.
const HELLO: f32 = 334.0;

/// A greeting made for a window: its place among them, the size of the window
/// and the pixels of a point.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Made {
    pub(super) turn: usize,
    pub(super) window: Vec2,
    pub(super) density: f32,
}

/// A greeting made on another thread, to be there when its turn comes.
struct Next {
    made: Made,
    large: f32,
    word: JoinHandle<Word>,
}

/// The greeting and the images it is made of.
#[derive(Default)]
pub(super) struct Hello {
    pub(super) woke_at: Option<f64>,
    /// The current greeting and the one before, or the next.
    words: [Option<(Made, Word)>; 2],
    /// The first strokes of the first one, large.
    opening: Option<(Made, Word)>,
    next: Option<Next>,
    /// Makes the apple, to have it when it turns into the drop.
    apple: Option<JoinHandle<()>>,
    drop: Picture,
    drawn: [Picture; 2],
}

impl Hello {
    /// Forgets the images, once the greeting is gone.
    pub(super) fn release(&mut self, ctx: &mut Context) {
        let mut gone = std::mem::take(self);
        gone.drop.release(ctx);
        gone.drawn.iter_mut().for_each(|drawn| drawn.release(ctx));
    }

    fn prepare(&mut self, made: Made, large: f32, part: f32) {
        let same = |next: &Next| next.made == made && next.large == large;
        if !self.next.as_ref().is_some_and(same) {
            let word = std::thread::spawn(move || greeting(made, large, part));
            self.next = Some(Next { made, large, word });
        }
    }

    /// Goes to the start of a greeting, or to a moment before or after it.
    #[cfg(test)]
    pub(super) fn go_to(&mut self, now: f64, turn: usize, since: f64) {
        self.woke_at = Some(now - TURN.1 - turn as f64 * CYCLE - since);
    }
}

fn greeting(made: Made, large: f32, part: f32) -> Word {
    let ink = Ink::new(GREETINGS[made.turn % GREETINGS.len()].word);
    let width = (made.window.x * 0.43).min(made.window.y * 0.45);
    let longest = made.window.x * 0.86 / (ink.bounds.width() + ink::WIDTH);
    let scale = (width / HELLO).min(longest);
    Word::new(ink, scale * made.density * large, part)
}

impl Hello {
    /// The apple, then the drop it runs together into.
    pub(super) fn draw_apple(
        &mut self,
        ui: &mut Ui,
        made: Made,
        center: Vec2,
        elapsed: f64,
        there: f32,
    ) {
        ui.ctx.request_repaint();
        self.prepare(made, LARGE, OPENING);
        self.apple.get_or_insert_with(|| {
            std::thread::spawn(|| {
                LazyLock::force(&APPLE);
            })
        });
        let scale = word(&mut self.words, &mut self.next, made).scale;
        let drop = ink::WIDTH * scale / made.density * (1.0 + NEAR);
        let width = drop * 0.5 / DROP;
        let turned = ((elapsed - TURN.0) / (TURN.1 - TURN.0)) as f32;
        if turned <= 0.0 {
            let come = smoothstep(0.0, 0.2, elapsed as f32);
            logo::draw_apple(ui, center, width, look::text().fade(come * there));
            return;
        }
        let side = (width * SPAN * made.density).round().max(8.0) as u32;
        let turned = smoothstep(0.0, 1.0, turned);
        let what = ("welcome-drop", side, turned.to_bits());
        let image = self.drop.show(ui.ctx, what, || APPLE.picture(side, turned));
        let place = Rect::from_center_size(center, Vec2::splat(side as f32 / made.density));
        let whole = rect(0.0, 0.0, 1.0, 1.0);
        ui.painter().image(
            place,
            Corner::Radius(0.0),
            image,
            whole,
            look::text().fade(there),
        );
    }

    /// The greeting `since` seconds after its first stroke.
    pub(super) fn draw(&mut self, ui: &mut Ui, made: Made, center: Vec2, since: f64, there: f32) {
        if made.turn == 0 {
            let written = (since / WRITE).min(1.0) as f32;
            let near = 1.0 + NEAR * (-RECEDE * since as f32).exp();
            if written < 1.0 {
                self.draw_writing(ui, made, center, (written, near), there);
                return;
            }
        } else if since < SWAP {
            // The new one is written right behind the old one that goes.
            let front = (since / SWAP) as f32 * (1.0 + 2.0 * SOFT);
            let before = Made {
                turn: made.turn - 1,
                ..made
            };
            self.draw_word(ui, before, center, Shown::Leaving(front), there);
            self.draw_word(ui, made, center, Shown::Arriving(front - SOFT), there);
            ui.ctx.request_repaint();
            return;
        }
        self.draw_word(ui, made, center, Shown::Whole, there);
        let turn = made.turn + 1;
        self.prepare(Made { turn, ..made }, 1.0, 1.0);
    }

    /// The first greeting while the drop writes it, seen from `near` at first.
    fn draw_writing(
        &mut self,
        ui: &mut Ui,
        made: Made,
        center: Vec2,
        (written, near): (f32, f32),
        there: f32,
    ) {
        ui.ctx.request_repaint();
        let points = word(&mut self.words, &mut self.next, made).scale / made.density;
        let word = if near > NEAR_ENOUGH {
            kept(&mut self.opening, &mut self.next, made, LARGE, OPENING)
        } else {
            self.opening = None;
            word(&mut self.words, &mut self.next, made)
        };
        // It starts where the drop was, and moves to its place.
        let start = word.ink.pen(0.0);
        let far = (near - 1.0) / NEAR;
        let origin = (center + start * points).lerp(center, far) - start * points * near;
        let (min, max) = (word.area.min, word.area.max);
        let place = Rect {
            min: origin + min * points * near,
            max: origin + max * points * near,
        };
        let what = ("welcome-writing", written.to_bits(), word.scale.to_bits());
        let make = || word.picture(Shown::Written(written));
        let picture = &mut self.drawn[0];
        paint(ui, picture, place, there, what, make);
    }

    pub(super) fn draw_word(
        &mut self,
        ui: &mut Ui,
        made: Made,
        center: Vec2,
        shown: Shown,
        there: f32,
    ) {
        let word = word(&mut self.words, &mut self.next, made);
        let points = word.scale / made.density;
        // One pixel of the image is one of the screen.
        let snap = |value: f32| (value * made.density).round() / made.density;
        let corner = center + word.area.min * points;
        let size = word.area.size() * points;
        let place = rect(snap(corner.x), snap(corner.y), size.x, size.y);
        let (kind, front) = match shown {
            Shown::Whole => (0, 0.0),
            Shown::Written(part) => (1, part),
            Shown::Arriving(front) => (2, front),
            Shown::Leaving(front) => (3, front),
        };
        let what = (made.turn, kind, front.to_bits(), word.scale.to_bits());
        let picture = &mut self.drawn[made.turn % 2];
        paint(ui, picture, place, there, what, || word.picture(shown));
    }
}

/// The greeting in `slot`, made again for another window.
fn kept<'a>(
    slot: &'a mut Option<(Made, Word)>,
    next: &mut Option<Next>,
    made: Made,
    large: f32,
    part: f32,
) -> &'a Word {
    slot.take_if(|(of, _)| *of != made);
    let make = || {
        let ready = next.take_if(|next| next.made == made && next.large == large);
        let word = ready.and_then(|next| next.word.join().ok());
        (made, word.unwrap_or_else(|| greeting(made, large, part)))
    };
    &slot.get_or_insert_with(make).1
}

fn word<'a>(
    words: &'a mut [Option<(Made, Word)>; 2],
    next: &mut Option<Next>,
    made: Made,
) -> &'a Word {
    kept(&mut words[made.turn % 2], next, made, 1.0, 1.0)
}

fn paint(
    ui: &mut Ui,
    picture: &mut Picture,
    place: Rect,
    there: f32,
    what: impl std::hash::Hash,
    make: impl FnOnce() -> Pixels,
) {
    let image = picture.show(ui.ctx, ("welcome-word", what), make);
    let whole = rect(0.0, 0.0, 1.0, 1.0);
    ui.painter().image(
        place,
        Corner::Radius(0.0),
        image,
        whole,
        look::text().fade(there),
    );
}

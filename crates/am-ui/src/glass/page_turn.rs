//! From one page to the next in the macOS 27 look. On a Mac a page opened is
//! there at once and the one gone back to fades in. In a narrow window they move
//! as on an iPhone: a page slides over the one it was opened from and away again
//! with Back, or comes out of the cover that was pressed and goes back into it.

use rust_glass::paint::Feather;
use rust_glass::prelude::*;
use rust_glass::{PaintMark, PaintedImage, Pose, Snapshot};

use super::{phone::TABS, GlassApp};
use crate::theme::{self, colors, Metrics};
use crate::{App, Screen};

mod zoom;
use zoom::Zoom;

/// Measured on Music for macOS 27.2 and for iOS 27.
const FADE: f64 = 0.23;
const SLIDE: f64 = 0.5;
/// How stiff the springs are: 95 % of the way in 0.26 and 0.24 seconds.
const SLIDES: f64 = 18.0;
const GROWS: f64 = 20.0;
/// How far the page below goes, and how dark it gets.
const BELOW: f32 = 0.3;
const DIM: f32 = 0.22;
/// Least side of the picture of a card.
const CARD: f32 = 100.0;
const CORNER: f32 = 26.0;
/// All that one page paints over the background.
const REGIONS: [&str; 2] = ["page-content", "compact-back"];

#[derive(Clone, Copy)]
enum Kind {
    Fade,
    Open,
    Grow(PaintedImage),
    Close,
    Shrink(PaintedImage),
}

pub(super) struct Turn {
    old: Snapshot,
    kind: Kind,
    start: f64,
}

/// The pages open now, each with how many were behind it and the cover it came
/// out of.
pub(super) type Covers = Vec<(Screen, usize, PaintedImage)>;

/// One frame of it, from before the new page is drawn until after.
pub(super) struct Turning {
    /// How far it is, from 0 to 1.
    there: f32,
    /// Where the new page starts, and what holds it.
    mark: PaintMark,
    mask: u32,
}

fn is_tab(screen: &Screen) -> bool {
    TABS.iter().any(|(_, _, page)| page == screen)
}

/// A spring without a bounce.
fn spring(stiffness: f64, time: f64) -> f32 {
    let at = stiffness * time;
    (1.0 - (1.0 + at) * (-at).exp()) as f32
}

impl GlassApp {
    /// Keeps the page just left to take it away. `before` is where it was.
    pub(super) fn plan_turn(
        &mut self,
        ui: &mut Ui,
        app: &App,
        (before, depth): (&Screen, usize),
        metrics: Metrics,
    ) {
        self.page_turn = None;
        if ui.ctx.theme.reduce_motion || !theme::golden() || self.lyrics_view.transition.moving() {
            return;
        }
        let returned = app.history.len() < depth;
        let kind = if !metrics.compact {
            if !returned {
                return;
            }
            Kind::Fade
        } else if returned {
            // The tabs are side by side, not one over the other.
            if is_tab(before) {
                return;
            }
            let opened = |(page, at, _): &&(Screen, usize, _)| page == before && *at == depth;
            match self.opened_covers.iter().find(opened) {
                Some((.., cover)) => Kind::Shrink(*cover),
                None => Kind::Close,
            }
        } else if is_tab(&app.screen) {
            return;
        } else {
            Kind::Open
        };
        let old = ui.ctx.last_painted(&REGIONS);
        let kind = match kind {
            Kind::Open => {
                let now = app.history.len();
                self.opened_covers.retain(|(_, at, _)| *at < now);
                match ui.ctx.pressed_picture(&REGIONS, CARD) {
                    Some(cover) => {
                        self.opened_covers.push((app.screen.clone(), now, cover));
                        Kind::Grow(cover)
                    }
                    None => kind,
                }
            }
            _ => kind,
        };
        let start = ui.ctx.time;
        self.page_turn = Some(Turn { old, kind, start });
    }

    /// Before the new page is drawn.
    pub(super) fn begin_turn(&mut self, ui: &mut Ui) -> Option<Turning> {
        let turn = self.page_turn.as_ref()?;
        let time = ui.ctx.time - turn.start;
        let (there, over) = match turn.kind {
            Kind::Fade => ((time / FADE) as f32, time >= FADE),
            Kind::Grow(_) | Kind::Shrink(_) => (spring(GROWS, time), time >= SLIDE),
            Kind::Open | Kind::Close => (spring(SLIDES, time), time >= SLIDE),
        };
        if over || !ui.ctx.can_replay(&turn.old) {
            self.page_turn = None;
            return None;
        }
        ui.ctx.request_repaint();
        ui.send_to_back();
        // A mask comes before those it holds.
        let mask = if let Kind::Grow(card) = turn.kind {
            let zoom = Zoom::opening(there);
            let frame = zoom.frame(card.rect, ui.ctx.screen);
            zoom.mask(ui, frame)
        } else {
            0
        };
        let mark = ui.paint_mark();
        Some(Turning { there, mark, mask })
    }

    /// After it: the new page goes where it is now, over or under the old one.
    pub(super) fn end_turn(&mut self, ui: &mut Ui, app: &App, turning: Option<Turning>) {
        let (Some(turn), Some(turning)) = (&mut self.page_turn, turning) else {
            return;
        };
        let Turning { there, mark, mask } = turning;
        if let Kind::Shrink(cover) = turn.kind {
            turn.kind = match ui.same_image(mark, &cover) {
                Some(cover) => Kind::Shrink(cover),
                // It is no longer on the page.
                None if turn.start == ui.ctx.time => Kind::Close,
                None => turn.kind,
            };
        }
        let window = ui.ctx.screen;
        let width = window.width();
        let clip = std::mem::replace(&mut ui.clip, window);
        let ground = |ui: &mut Ui| ui.painter().fill(window, 0.0, colors::canvas(app.dark));
        let dim = |ui: &mut Ui, dark: f32| ui.painter().fill(window, 0.0, Color::black(dark));
        let old = |ui: &mut Ui| {
            ground(ui);
            ui.replay(&turn.old);
        };
        if !matches!(turn.kind, Kind::Fade) {
            // What is behind the page moves with it.
            ui.paint_below(mark, |ui| {
                ground(ui);
                ui.repeat_background();
            });
        }
        match turn.kind {
            Kind::Open => {
                ui.pose_since(mark, Pose::moved(vec2(width * (1.0 - there), 0.0)));
                ui.paint_below(mark, |ui| {
                    let mark = ui.paint_mark();
                    old(ui);
                    ui.pose_since(mark, Pose::moved(vec2(-BELOW * width * there, 0.0)));
                    dim(ui, DIM * there);
                });
            }
            Kind::Grow(card) => {
                let zoom = Zoom::opening(there);
                let frame = zoom.frame(card.rect, window);
                ui.pose_since(mark, zoom.page(frame, window, mask));
                ui.paint_below(mark, |ui| {
                    let (pose, dark) = zoom.behind(window);
                    let mark = ui.paint_mark();
                    old(ui);
                    ui.pose_since(mark, pose);
                    ui.paint_below(mark, ground);
                    dim(ui, dark);
                });
                zoom.cover(ui, &card, frame, mask);
            }
            Kind::Shrink(card) => {
                let zoom = Zoom::closing(there);
                let frame = zoom.frame(card.rect, window);
                let (pose, dark) = zoom.behind(window);
                ui.pose_since(mark, pose);
                ui.paint_below(mark, ground);
                dim(ui, dark);
                let mask = zoom.mask(ui, frame);
                let mark = ui.paint_mark();
                old(ui);
                ui.pose_since(mark, zoom.page(frame, window, mask));
                zoom.cover(ui, &card, frame, mask);
            }
            Kind::Close => {
                let back = vec2(-BELOW * width * (1.0 - there), 0.0);
                ui.pose_since(mark, Pose::moved(back));
                dim(ui, DIM * (1.0 - there));
                let away = vec2(width * there, 0.0);
                // Round as soon as it is on its way.
                let round = CORNER * (there * 6.0).min(1.0);
                let mask = held(ui, window.translate(away), round);
                let mark = ui.paint_mark();
                old(ui);
                let pose = Pose {
                    mask,
                    ..Pose::moved(away)
                };
                ui.pose_since(mark, pose);
            }
            Kind::Fade => {
                let mark = ui.paint_mark();
                old(ui);
                ui.pose_since(mark, Pose::faded(1.0 - there));
            }
        }
        ui.clip = clip;
    }
}

/// A mask of `frame` with corners of this radius.
fn held(ui: &mut Ui, frame: Rect, round: f32) -> u32 {
    let clip = std::mem::replace(&mut ui.clip, ui.ctx.screen);
    let mut painter = ui.painter();
    let mask = painter.add_mask(frame, round, false, Feather::default());
    ui.clip = clip;
    mask
}

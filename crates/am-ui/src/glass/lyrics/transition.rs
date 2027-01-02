//! Lyrics is a full-bleed page outside the shared page scroll area. Dissolve
//! only the page that just left. The live player, lyrics and sidebar keep
//! their real positions and input throughout.

use crate::theme::{colors, sidebar_width, spacing, Metrics};
use rust_glass::paint::Feather;
use rust_glass::prelude::*;
use rust_glass::{Pose, Snapshot};

#[derive(Default)]
pub(in crate::glass) struct Transition {
    open: bool,
    frame: u64,
    area: Rect,
    scale: f32,
    shown: Spring,
    old: Option<Snapshot>,
}

impl Transition {
    pub(in crate::glass) fn moving(&self) -> bool {
        self.old.is_some()
    }

    pub(in crate::glass) fn step(
        &mut self,
        ctx: &mut Context,
        metrics: Metrics,
        open: bool,
        covered: bool,
    ) -> bool {
        let left = if metrics.sidebar {
            sidebar_width() + 1.0
        } else {
            0.0
        };
        let right = metrics.content_x + metrics.content_width + spacing::XL;
        let area = rect(left, 0.0, right - left, ctx.screen.height());
        let changed = self.open != open;
        let continuous =
            self.frame + 1 == ctx.frame && self.area == area && self.scale == ctx.pixels_per_point;
        let visible = !covered && !ctx.is_hidden();
        self.frame = if visible { ctx.frame } else { 0 };
        self.area = area;
        self.scale = ctx.pixels_per_point;
        self.open = open;
        let target = if open { 1.0 } else { 0.0 };
        if continuous && visible && !ctx.theme.reduce_motion {
            if changed {
                // The dissolve itself is on a separate layer. Reversing never
                // takes another copy of the outgoing picture and its fade.
                let region = if open { "page-content" } else { "lyrics-page" };
                self.old = Some(ctx.last_painted(&[region]));
            }
            // Time spent idle before a click isn't part of the animation.
            let dt = if changed {
                ctx.dt.min(1. / 60.)
            } else {
                ctx.dt
            };
            if self.old.as_ref().is_some_and(|old| ctx.can_replay(old))
                && self.shown.step(target, Tuning::new(0.15, 1.0), dt)
            {
                ctx.request_repaint();
                return true;
            }
        }
        self.old = None;
        self.shown.set(target);
        false
    }

    pub(in crate::glass) fn paint(&self, ctx: &mut Context) {
        let Some(old) = &self.old else { return };
        let screen = ctx.screen;
        let id = Id::new("lyrics-dissolve");
        let layer = ctx.layer(id, Order::Content);
        let mut ui = Ui::new(ctx, layer, id, screen);
        let page = self.area;
        let edge = Feather {
            left: if page.min.x > 0.0 { 48.0 } else { 0.0 },
            ..Feather::default()
        };
        let mask = ui.painter().add_mask(page, 0.0, false, edge);
        let mark = ui.paint_mark();
        if self.open {
            let canvas = colors::canvas(ui.ctx.theme.dark);
            ui.painter().fill(page, 0.0, canvas);
        }
        ui.replay(old);
        let opacity = if self.open {
            1.0 - self.shown.value
        } else {
            self.shown.value
        };
        ui.pose_since(
            mark,
            Pose {
                mask,
                ..Pose::faded(opacity)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &mut Context,
        turn: &mut Transition,
        width: f32,
        open: bool,
        covered: bool,
    ) -> f32 {
        ctx.begin_frame(vec2(width, 800.), 1., ctx.time + 1. / 60., &[]);
        let metrics = Metrics::new(width, 800.);
        let moving = turn.step(ctx, metrics, open, covered);
        let name = if open { "lyrics-page" } else { "page-content" };
        let area = ctx.screen;
        region(ctx, name, area, |ui| {
            ui.send_to_back();
            ui.painter()
                .fill(area, 0., if open { Color::BLACK } else { Color::WHITE });
        });
        if moving {
            turn.paint(ctx);
        }
        ctx.end_frame();
        turn.shown.value
    }

    #[test]
    fn lyrics_reverse_from_the_current_frame_then_release_the_old_page() {
        let mut ctx = Context::new();
        for width in [390., 1280., 1920., 3440.] {
            let mut turn = Transition::default();
            let mut step = |open| frame(&mut ctx, &mut turn, width, open, false);
            assert_eq!(step(false), 0.);
            let first = step(true);
            let second = step(true);
            assert!(first > 0. && second > first && second < 1.);
            let back = step(false);
            assert!(back > 0. && back < 1. && step(false) < back);
            for open in [true, false] {
                let mut value = step(open);
                for _ in 0..15 {
                    let next = step(open);
                    assert!(if open { next >= value } else { next <= value });
                    value = next;
                }
                assert_eq!(value, if open { 1. } else { 0. });
            }
            assert!(!turn.moving() && !ctx.wants_repaint());
        }
    }

    #[test]
    fn restoration_resize_occlusion_and_reduce_motion_skip_the_dissolve() {
        let mut ctx = Context::new();
        let mut turn = Transition::default();
        assert_eq!(frame(&mut ctx, &mut turn, 1280., true, false), 1.);
        assert!(frame(&mut ctx, &mut turn, 1280., false, false) > 0.);
        assert_eq!(frame(&mut ctx, &mut turn, 390., false, false), 0.);
        assert_eq!(frame(&mut ctx, &mut turn, 390., true, true), 1.);
        assert_eq!(frame(&mut ctx, &mut turn, 390., false, false), 0.);
        assert!(frame(&mut ctx, &mut turn, 390., true, false) < 1.);
        ctx.theme.reduce_motion = true;
        assert_eq!(frame(&mut ctx, &mut turn, 390., false, false), 0.);
        assert!(!turn.moving() && !ctx.wants_repaint());
    }
}

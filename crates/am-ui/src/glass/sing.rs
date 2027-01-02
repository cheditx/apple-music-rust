//! The button of Sing, at the bottom right of the lyrics, and the slider that
//! grows out of it to turn the singer down.

use rust_glass::geometry::lerp;
use rust_glass::prelude::*;

use super::GlassApp;
use crate::lang::tr;
use crate::sing::{Action, FIRST_LEVEL, SUPPORTED};
use crate::{App, Message};

/// The side of the button, and how tall the slider is.
const SIDE: f32 = 40.0;
const TALL: f32 = 144.0;
/// The width of the microphone.
const MIC: f32 = 23.0;
/// Seconds the slider stays open with nothing done to it.
const STAYS: f64 = 4.0;
/// A press shorter than this, in points, on the microphone turns Sing off.
const TAP: f32 = 4.0;

#[derive(Default)]
pub(super) struct SingView {
    open: bool,
    /// When the slider was last touched.
    touched: f64,
    /// Where a press began.
    pressed: Option<Vec2>,
    moved: bool,
}

impl GlassApp {
    /// Draws the button with its lower right corner at `corner`.
    pub(super) fn sing_control(&mut self, ui: &mut Ui, app: &App, corner: Vec2) {
        if !SUPPORTED {
            return;
        }
        let sing = app.services.engine.sing();
        if sing.take_failure().is_some() {
            self.sing_view.open = false;
            self.send(Message::Sing(Action::Failed));
        }
        let now = ui.ctx.time;
        let engaged = sing.is_engaged();
        if !engaged {
            self.sing_view.open = false;
        }
        let open = ui.ctx.animate_bool(
            Id::new("sing-open"),
            self.sing_view.open,
            Tuning::new(0.38, 0.82),
        );
        let height = lerp(SIDE, TALL, open);
        let area = rect(corner.x - SIDE, corner.y - height, SIDE, height);
        let id = ui.make_id("sing");
        let response = ui.interact(id, area, Sense::Drag);
        let name = tr("Lower the singer's voice");
        if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Button, area) {
            node.label(name);
        }
        if response.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
        }

        let mut level = sing.level();
        let pointer = response.pointer.filter(|_| response.held);
        if let Some(pointer) = pointer {
            let start = *self.sing_view.pressed.get_or_insert(pointer);
            self.sing_view.moved |= (pointer.y - start.y).abs() > TAP;
            self.sing_view.touched = now;
            if self.sing_view.open && open > 0.9 && self.sing_view.moved {
                level = ((area.max.y - pointer.y) / area.height()).clamp(0.0, 1.0);
                self.send(Message::Sing(Action::Level(level)));
            }
        } else if let Some(start) = self.sing_view.pressed.take() {
            // Let go.
            let tapped = !std::mem::take(&mut self.sing_view.moved);
            if tapped && !self.sing_view.open {
                if !engaged {
                    let first = if level >= 0.999 { FIRST_LEVEL } else { level };
                    self.send(Message::Sing(Action::Level(first)));
                    self.send(Message::Sing(Action::Turn(true)));
                }
                self.sing_view.open = true;
            } else if tapped && start.y > area.max.y - SIDE {
                // The microphone of the open slider turns Sing off.
                self.sing_view.open = false;
                self.send(Message::Sing(Action::Turn(false)));
            } else if tapped {
                // Anywhere else on it, the level goes there.
                level = ((area.max.y - start.y) / area.height()).clamp(0.0, 1.0);
                self.send(Message::Sing(Action::Level(level)));
            }
        }
        let wheel = ui
            .scroll_wheel(ui.make_id("sing-wheel"), area, false, true)
            .y;
        if wheel != 0.0 && self.sing_view.open {
            self.sing_view.touched = now;
            level = (level + wheel.signum() * 0.1).clamp(0.0, 1.0);
            self.send(Message::Sing(Action::Level(level)));
        }
        if self.sing_view.open {
            if !response.hovered && !response.held && now - self.sing_view.touched > STAYS {
                self.sing_view.open = false;
                // The singer back as loud as before: nothing is left to do.
                if level >= 0.999 {
                    self.send(Message::Sing(Action::Turn(false)));
                }
            }
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(250));
        }

        // The voice is being looked for, and isn't there yet.
        let waiting = engaged && level < 1.0 && !sing.is_covering();
        if waiting {
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(33));
        }
        let pulse = if waiting {
            0.55 + 0.45 * (now as f32 * 5.0).sin().abs()
        } else {
            1.0
        };

        let corner_radius = Corner::Radius(SIDE * 0.5);
        let centre = vec2(area.center().x, area.max.y - SIDE * 0.5);
        let mut painter = ui.painter();
        painter.shadow(area, corner_radius, 16.0, Color::black(0.22));
        // Glass of the color of the song, more of it while Sing is on.
        let tint = crate::song_tone::song(Color::gray(0.5));
        let strength = if engaged { 0.85 } else { 0.55 };
        painter.fill(area, corner_radius, tint.alpha(strength));
        painter.fill(
            area,
            corner_radius,
            Color::white(if engaged { 0.12 } else { 0.04 }),
        );
        painter.stroke(
            area,
            corner_radius,
            1.0,
            Color::white(if engaged { 0.55 } else { 0.18 }),
        );
        if open > 0.01 {
            // As much white as the singer is loud, from the bottom up.
            let top = area.max.y - area.height() * level;
            let filled = painter.add_mask(
                rect(area.min.x, top, SIDE, area.max.y - top),
                Corner::Radius(0.0),
                false,
                rust_glass::paint::Feather::default(),
            );
            painter.with_mask(filled, |painter| {
                painter.fill(area, corner_radius, Color::white(0.96 * open));
            });
            // The microphone is dark on the white and light above it.
            super::icons::SING.draw_width(ui, centre, Color::white(pulse), MIC);
            let mut painter = ui.painter();
            painter.with_mask(filled, |painter| {
                painter.fill(
                    Rect::from_center_size(centre, vec2(SIDE - 4.0, SIDE - 4.0)),
                    Corner::Radius(SIDE),
                    Color::white(0.96 * open),
                );
            });
            let uncovered = ((centre.y + MIC * 0.5 - top) / MIC).clamp(0.0, 1.0);
            if uncovered > 0.0 {
                let deep = tint.lerp(Color::BLACK, 0.35);
                let grey = deep.alpha(open * uncovered);
                super::icons::SING.draw_width(ui, centre, grey, MIC);
            }
        } else {
            super::icons::SING.draw_width(ui, centre, Color::white(pulse), MIC);
        }
    }
}

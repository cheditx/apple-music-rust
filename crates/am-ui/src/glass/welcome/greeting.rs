//! The greeting, as an iPhone shows it when it is first turned on: the apple
//! becomes a drop, the drop writes a word, and a word in another language takes
//! its place from time to time. Dragged up, it opens the app.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::geometry::{lerp, smoothstep};
use rust_glass::input::Key;
use rust_glass::prelude::*;

use super::hello::{Made, CYCLE, TURN};
use super::parts::describe;
use super::texts::GREETINGS;
use super::word::Shown;
use super::{look, GlassApp, Step};
use crate::top_albums::TopAlbumsMessage;
use crate::Message;

/// Share of the window the greeting has to be dragged to open.
const OPEN_AT: f32 = 0.25;
/// Upward speed, in windows a second, that opens it whatever the distance.
const OPEN_SPEED: f32 = 0.9;

/// What is on screen a while after the start.
struct Moment {
    /// Greetings written before this one, and seconds since it started. Less
    /// than zero: the apple is still there.
    turn: usize,
    since: f64,
}

impl Moment {
    fn at(elapsed: f64, still: bool) -> Self {
        let since = if still { elapsed } else { elapsed - TURN.1 };
        let turn = (since / CYCLE).max(0.0) as usize;
        Self {
            turn,
            since: since - turn as f64 * CYCLE,
        }
    }

    fn hint(&self) -> &'static str {
        GREETINGS[self.turn % GREETINGS.len()].hint
    }
}

impl GlassApp {
    pub(super) fn draw_greeting(&mut self, ui: &mut Ui, area: Rect, active: bool) {
        let height = area.height().max(1.0);
        let id = Id::new("welcome-greeting");
        let still = ui.ctx.theme.reduce_motion;
        let now = ui.ctx.time;
        let elapsed = now - *self.welcome.hello.woke_at.get_or_insert(now);
        let moment = Moment::at(elapsed, still);

        // It follows the pointer, and lets the page behind it through.
        let response = ui.interact(id, area, Sense::Drag);
        ui.ctx.focusable(id);
        describe(ui, id, Role::Button, area, moment.hint());
        let dt = ui.ctx.dt.max(1e-3);
        let state = &mut self.welcome;
        if response.held && !state.opened {
            ui.ctx.cursor = Cursor::Grab;
            let step = -response.delta.y / height;
            let lifted = (state.lift.value + step).clamp(0.0, 1.0);
            state.lift.set(lifted);
            let blend = (dt * 18.0).min(1.0);
            state.speed = lerp(state.speed, step / dt, blend);
        } else {
            if response.released {
                state.opened |= state.lift.value > OPEN_AT || state.speed > OPEN_SPEED;
                state.speed = 0.0;
            }
            if active {
                let keys = [Key::Enter, Key::Space, Key::Up]
                    .into_iter()
                    .any(|key| ui.ctx.input.take_key(key));
                state.opened |= keys || ui.ctx.input.scroll.y < -1.0;
            }
            let target = if state.opened { 1.0 } else { 0.0 };
            if state.lift.step(target, Tuning::new(0.5, 1.0), dt) {
                ui.ctx.request_repaint();
            }
        }
        let lift = state.lift.value;
        if state.opened && lift > 0.996 {
            state.step = Step::Language;
            state.hello.release(ui.ctx);
            ui.ctx.set_focus(None);
            ui.ctx.request_repaint();
            self.send(Message::TopAlbums(TopAlbumsMessage::Wanted));
            return;
        }

        let there = 1.0 - smoothstep(0.08, 0.75, lift);
        // The page behind comes through as this one goes.
        ui.painter().fill(area, 0.0, look::page().fade(there));
        let hello = &mut self.welcome.hello;
        let lifted = area.translate(vec2(0.0, -lift * height));
        let center = lifted.center() - vec2(0.0, height * 0.03);
        let window = Made {
            turn: moment.turn,
            window: area.size(),
            density: ui.ctx.pixels_per_point.max(0.5),
        };
        if moment.since < 0.0 {
            hello.draw_apple(ui, window, center, elapsed, there);
        } else if still {
            let come = smoothstep(0.0, 0.4, moment.since as f32);
            hello.draw_word(ui, window, center, Shown::Whole, come * there);
        } else {
            hello.draw(ui, window, center, moment.since, there);
        }
        invite(ui, lifted, &moment, still, there);
    }
}

/// The bar at the bottom and, over it, how to open: both rise when a greeting
/// starts, then the bar sinks back and the words go.
fn invite(ui: &mut Ui, area: Rect, moment: &Moment, still: bool, there: f32) {
    let since = moment.since as f32;
    let foot = vec2(area.center().x, area.max.y - 20.0);
    let (come, rise, up) = if still {
        if since < 0.4 {
            ui.ctx.request_repaint();
        }
        (smoothstep(0.0, 0.4, since), 1.0, 0.0)
    } else {
        if since < 2.6 {
            ui.ctx.request_repaint();
        }
        let come = smoothstep(0.12, 0.52, since) * (1.0 - smoothstep(2.25, 2.55, since));
        let up = smoothstep(0.0, 0.45, since) * (1.0 - smoothstep(0.6, 2.1, since));
        let late = 1.0 - ((since - 0.12) / 0.4).clamp(0.0, 1.0);
        (come, 1.0 - late * late, up)
    };
    let wait = std::time::Duration::from_secs_f64((CYCLE - moment.since).clamp(0.01, CYCLE));
    ui.ctx.request_repaint_after(wait);
    let style = TextStyle::new(17.0).weight(Weight::Medium);
    let layout = ui.layout_text(moment.hint(), &style);
    let line = Rect::from_center_size(foot - vec2(0.0, 42.0 * rise), vec2(area.width(), 24.0));
    let bar = Rect::from_center_size(foot - vec2(0.0, 14.0 * up), vec2(140.0, 5.0));
    let shown = there * smoothstep(-0.4, 0.0, if still { 0.0 } else { since });
    let mut painter = ui.painter();
    painter.text_centered(line, &layout, look::text().fade(come * there), 1.0);
    painter.fill(bar, Corner::Capsule, look::text().fade(shown));
}

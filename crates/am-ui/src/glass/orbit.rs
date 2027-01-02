//! The "Moving sound" side of the effects panel: the ready movements, a view
//! from above of where the sound is, and the graph of how its speed changes.

use am_core::effect::Effect;
use am_core::orbit::{Ease, Orbit, Path};
use rust_glass::prelude::*;
use rust_glass::widgets::segmented::Segmented;

use super::effects::{pill, slider, Pressed};
use super::GlassApp;
use crate::lang::tr;
use crate::song_sound::SoundMsg;
use crate::theme::colors;
use crate::{widgets, App, Message};

const GAP: f32 = 6.0;
const PILL: f32 = 34.0;

/// Stronger and stronger movements. They change nothing else, so they go with
/// any speed and reverb.
const PRESETS: [(&str, Orbit); 5] = [
    ("4D", Orbit::new(Path::Sides, 12.0, 0.6)),
    ("5D", Orbit::new(Path::Circle, 14.0, 0.65)),
    ("6D", Orbit::new(Path::Circle, 11.0, 0.8)),
    ("7D", Orbit::new(Path::Eight, 12.0, 0.9)),
    ("8D", Orbit::new(Path::Circle, 9.0, 1.0)),
];

/// Whether this is one of them.
pub(super) fn is_preset(orbit: Orbit) -> bool {
    PRESETS.iter().any(|(_, its)| *its == orbit)
}

impl GlassApp {
    pub(super) fn orbit_panel(&mut self, ui: &mut Ui, app: &App, effect: Effect) {
        let width = ui.available_width();
        let orbit = effect.orbit;

        let row = ui.allocate(vec2(width, PILL));
        let wide = (width - GAP * 5.0) / 6.0;
        let all = std::iter::once((tr("Off"), Orbit::default())).chain(PRESETS);
        for (index, (name, its)) in all.enumerate() {
            let at = row.min + vec2(index as f32 * (wide + GAP), 0.0);
            let area = rect(at.x, at.y, wide, PILL);
            // Apart from the pills of the ready effects, which count from zero.
            if pill(ui, 100 + index, area, name, its == orbit, false) == Pressed::Chosen {
                let effect = Effect {
                    orbit: its,
                    ..effect
                };
                self.send(Message::Sound(SoundMsg::Effect(effect)));
            }
        }

        let mut new = orbit;
        ui.space(2.0);
        let side = (width - GAP * 2.0) * 0.5;
        let views = ui.allocate(vec2(width, side));
        let head = rect(views.min.x, views.min.y, side, side);
        let graph = rect(views.max.x - side, views.min.y, side, side);
        let lap = app.services.engine.lap();
        seen_from_above(ui, head, orbit, lap);
        curve(ui, graph, &mut new);
        // The dot has to move while the song does.
        if !orbit.is_off() && app.transport == am_audio::Transport::Playing {
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(33));
        }

        let paths = [Path::Sides, Path::Circle, Path::Eight];
        let names = [tr("Side to side"), tr("Circle"), tr("Figure eight")];
        // None of them is chosen while the sound stands still.
        let mut at = paths
            .iter()
            .position(|path| *path == orbit.path)
            .unwrap_or(usize::MAX);
        let before = at;
        ui.add(Segmented::new(&mut at, &names).width(width).fit());
        if at != before {
            new.path = paths[at.min(2)];
        }

        if !orbit.is_off() {
            let value = format!("{:.0} s", orbit.seconds);
            let mut seconds = orbit.seconds;
            let (least, most) = Orbit::SECONDS;
            if slider(ui, tr("Time for a lap"), &value, &mut seconds, least..=most) {
                new.seconds = seconds.round();
            }
            let value = format!("{:.0}%", orbit.width * 100.0);
            let mut out = orbit.width;
            if slider(
                ui,
                tr("Distance from the head"),
                &value,
                &mut out,
                0.0..=1.0,
            ) {
                new.width = (out * 100.0).round() / 100.0;
            }

            let eases = [Ease::Even, Ease::In, Ease::Out, Ease::InOut, Ease::Custom];
            let names = [tr("Even"), "In", "Out", "In-Out", tr("Custom")];
            let mut at = eases.iter().position(|ease| *ease == new.ease).unwrap_or(0);
            let before = at;
            ui.add(Segmented::new(&mut at, &names).width(width).fit());
            if at != before {
                new.ease = eases[at.min(4)];
            }
            let soft = ui.surface.secondary_color();
            let line = ui.allocate(vec2(width, 15.0));
            widgets::text(
                ui,
                line.min,
                tr("Best with headphones"),
                12.0,
                Weight::Regular,
                soft,
            );
        }

        if new != orbit {
            let effect = Effect {
                orbit: new,
                ..effect
            };
            self.send(Message::Sound(SoundMsg::Effect(effect)));
        }
    }
}

/// The head, the way of the sound around it, and where the sound is now.
fn seen_from_above(ui: &mut Ui, area: Rect, orbit: Orbit, lap: Option<f32>) {
    let ink = ui.surface.text_color();
    let tint = crate::song_tone::accent(colors::SYSTEM_BLUE);
    ui.painter().fill(area, 14.0, ink.alpha(0.06));
    let middle = area.center();
    let reach = area.width() * 0.5 - 12.0;
    let point = |(right, front): (f32, f32)| middle + vec2(right, -front) * reach;
    // The head, with its nose to the front and an ear on each side.
    let dot = |ui: &mut Ui, at: Vec2, radius: f32, color: Color| {
        let all = rect(at.x - radius, at.y - radius, radius * 2.0, radius * 2.0);
        ui.painter().fill(all, Corner::Capsule, color);
    };
    dot(ui, middle + vec2(0.0, -11.0), 3.5, ink.alpha(0.35));
    dot(ui, middle + vec2(-11.0, 0.0), 3.5, ink.alpha(0.35));
    dot(ui, middle + vec2(11.0, 0.0), 3.5, ink.alpha(0.35));
    dot(ui, middle, 11.0, ink.alpha(0.45));
    if orbit.is_off() {
        return;
    }
    let mut last = point(orbit.place(0.0));
    for step in 1..=72 {
        let next = point(orbit.place(step as f32 / 72.0));
        ui.painter().line(last, next, 1.5, ink.alpha(0.2));
        last = next;
    }
    let lap = lap.unwrap_or(0.0);
    for (behind, alpha) in [(0.06, 0.2), (0.03, 0.45), (0.0, 1.0)] {
        let at = point(orbit.place(lap - behind));
        dot(ui, at, 4.0 + 3.0 * alpha, tint.alpha(alpha));
    }
}

/// Time to the right, way to the top. The two handles can be dragged, which
/// makes the curve the user's own.
fn curve(ui: &mut Ui, area: Rect, orbit: &mut Orbit) {
    let ink = ui.surface.text_color();
    let tint = crate::song_tone::accent(colors::SYSTEM_BLUE);
    ui.painter().fill(area, 14.0, ink.alpha(0.06));
    let inside = rect(
        area.min.x + 14.0,
        area.min.y + 14.0,
        area.width() - 28.0,
        area.height() - 28.0,
    );
    let point = |x: f32, y: f32| {
        vec2(
            inside.min.x + x * inside.width(),
            inside.max.y - y * inside.height(),
        )
    };
    ui.painter()
        .line(point(0.0, 0.0), point(1.0, 1.0), 1.0, ink.alpha(0.12));
    let mut last = point(0.0, 0.0);
    for step in 1..=32 {
        let x = step as f32 / 32.0;
        let next = point(x, orbit.eased(x));
        ui.painter().line(last, next, 2.0, tint);
        last = next;
    }
    if orbit.is_off() {
        return;
    }

    let id = ui.make_id("orbit-curve");
    let response = ui.interact(id, area, Sense::Drag);
    if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Button, area) {
        node.label(tr("Speed curve"));
    }
    let [x1, y1, x2, y2] = orbit.handles();
    if let Some(pointer) = ui.ctx.input.pointer.filter(|_| response.held) {
        // The handle taken at the press is kept until it is let go.
        if response.pressed {
            let second = (pointer - point(x2, y2)).length() < (pointer - point(x1, y1)).length();
            ui.ctx.set(id, second);
        }
        let x = ((pointer.x - inside.min.x) / inside.width()).clamp(0.0, 1.0);
        let y = ((inside.max.y - pointer.y) / inside.height()).clamp(0.0, 1.0);
        let mut handles = orbit.handles();
        let first = if ui.ctx.get::<bool>(id) { 2 } else { 0 };
        (handles[first], handles[first + 1]) = (x, y);
        // A press alone changes nothing: only a handle that moves does.
        if handles != orbit.handles() && !response.pressed {
            (orbit.ease, orbit.curve) = (Ease::Custom, handles);
        }
    }
    for (from, x, y) in [((0.0, 0.0), x1, y1), ((1.0, 1.0), x2, y2)] {
        let at = point(x, y);
        ui.painter()
            .line(point(from.0, from.1), at, 1.0, ink.alpha(0.3));
        let all = rect(at.x - 6.0, at.y - 6.0, 12.0, 12.0);
        ui.painter().fill(all, Corner::Capsule, ink.alpha(0.9));
    }
}

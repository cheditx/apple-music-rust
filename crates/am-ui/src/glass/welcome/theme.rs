//! The choice between light, dark and what Windows uses.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use super::appearance as look;
use super::miniature::{self, Cover, COVERS, LARGEST, TALL};
use super::parts::{back_button, column, describe, footer, heading, proceed_button, FOOTER};
use super::texts::Language;
use super::{GlassApp, Step};
use crate::theme::colors;
use crate::{App, Appearance, Message};

impl GlassApp {
    pub(super) fn draw_theme(&mut self, ui: &mut Ui, app: &App, area: Rect, active: bool) {
        let texts = self.welcome.texts();
        let mut chosen = None;
        let covers: Vec<Cover> = (0..COVERS)
            .map(|index| {
                let album = app.top_albums.list.get(index);
                let image = album.and_then(|album| self.artwork(Some(&album.artwork)));
                let id = Id::new(("welcome-cover", index));
                let shown = ui.ctx.animate_bool(id, image.is_some(), Tuning::SMOOTH);
                Cover {
                    album,
                    image,
                    shown: shown.clamp(0.0, 1.0),
                }
            })
            .collect();
        column(ui, area, "welcome-theme", 860.0, FOOTER, |ui| {
            heading(ui, texts.theme_title, texts.theme_text);
            ui.space(38.0);
            chosen = choices(ui, texts, app.appearance(), &covers);
        });
        let proceed = footer(ui, area, |ui| {
            proceed_button(ui, texts.proceed, true, false)
        });
        let back = back_button(ui, area, texts.back);
        if !active {
            return;
        }
        if let Some(appearance) = chosen {
            self.send(Message::SetAppearance(appearance));
        }
        // A choice reached with Tab takes the Enter for itself.
        let entered = chosen.is_none() && ui.ctx.input.take_key(Key::Enter);
        if proceed || entered {
            self.welcome.step = Step::Account;
            ui.ctx.set_focus(None);
            ui.ctx.request_repaint();
        } else if back {
            self.welcome.step = Step::Language;
        }
    }
}

/// The app in each appearance, side by side. Returns the one that was clicked.
fn choices(
    ui: &mut Ui,
    texts: &Language,
    current: Appearance,
    covers: &[Cover],
) -> Option<Appearance> {
    let mut options = vec![
        (Appearance::Light, texts.light, 1.0),
        (Appearance::Dark, texts.dark, 0.0),
    ];
    // Only Windows tells which one it uses.
    if cfg!(any(windows, test)) {
        options.push((Appearance::System, texts.auto, 0.5));
    }
    let count = options.len() as f32;
    let gap = (ui.available_width() * 0.04).min(26.0);
    let width = ((ui.available_width() - gap * (count - 1.0)) / count).min(LARGEST);
    let row = ui.allocate(vec2(ui.available_width(), width * TALL + 72.0));
    let left = row.center().x - (width * count + gap * (count - 1.0)) * 0.5;
    let mut chosen = None;
    for (index, (appearance, label, split)) in options.into_iter().enumerate() {
        let x = left + index as f32 * (width + gap);
        let place = rect(x, row.min.y, width, row.height());
        let id = ui.make_id(("appearance", index));
        let response = ui.interact(id, place, Sense::Click);
        ui.ctx.focusable(id);
        describe(ui, id, Role::RadioButton, place, label);
        if response.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let on = current == appearance;
        let on = ui.ctx.animate_bool(id.with("on"), on, Tuning::SNAP);
        let on = on.clamp(0.0, 1.0);
        let held = response.held;
        let held = ui.ctx.animate_bool(id.with("held"), held, Tuning::PRESS);

        let size = width * (0.94 - 0.03 * held);
        let middle = vec2(place.center().x, row.min.y + width * TALL * 0.5);
        let art = Rect::from_center_size(middle, vec2(size, size * TALL));
        miniature::draw(ui, art, split, covers);
        let ring = art.expand(4.0);
        let round = miniature::corner(size) + 4.0;
        let chosen_ring = colors::SYSTEM_BLUE.fade(on);
        ui.painter().stroke(ring, round, 2.5, chosen_ring);

        let name = ui.layout_text(label, &TextStyle::new(17.0));
        let top = row.min.y + width * TALL + 12.0;
        let line = rect(x - gap * 0.5, top, width + gap, 22.0);
        ui.painter().text_centered(line, &name, look::text(), 1.0);

        let center = vec2(place.center().x, line.max.y + 18.0);
        let mark = Rect::from_center_size(center, vec2(24.0, 24.0));
        let mut painter = ui.painter();
        let ring = look::disabled().fade(1.0 - on);
        painter.stroke(mark.shrink(1.0), Corner::Capsule, 1.5, ring);
        painter.fill(mark, Corner::Capsule, colors::SYSTEM_BLUE.fade(on));
        painter.icon(center, 15.0, Icon::Check, Color::white(on));
        ui.focus_ring(id, place.expand(4.0), 18.0);
        if response.clicked {
            chosen = Some(appearance);
        }
    }
    chosen
}

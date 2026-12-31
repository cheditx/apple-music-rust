//! What the pages of the welcome are made of: texts, fields, buttons and the
//! scrolling column.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;

use super::appearance as look;
use crate::chrome::TITLE_BAR;
use crate::theme::colors;

/// Widest column of text and fields, in points.
pub(super) const COLUMN: f32 = 400.0;
/// Room for the large button at the bottom of a page.
pub(super) const FOOTER: f32 = 112.0;
/// The strip of the way back, above the column.
const TOP: f32 = TITLE_BAR + 40.0;
/// Height of a field and of a large button.
pub(super) const FIELD: f32 = 52.0;

/// Names a widget for screen readers.
pub(super) fn describe(ui: &mut Ui, id: Id, role: Role, area: Rect, label: &str) {
    if let Some(node) = ui.access(id, role, area) {
        node.label(label);
    }
}

pub(super) fn paragraph(ui: &mut Ui, text: &str, size: f32, weight: Weight, color: Color) {
    let style = TextStyle::new(size)
        .weight(weight)
        .wrap(ui.available_width());
    let layout = ui.layout_text(text, &style);
    let area = ui.allocate(vec2(ui.available_width(), layout.size.y));
    let id = ui.next_id();
    describe(ui, id, Role::Label, area, text);
    ui.painter().text(area.min, &layout, color);
}

/// What a page is about: its title and, right below, what it asks.
pub(super) fn heading(ui: &mut Ui, title: &str, text: &str) {
    paragraph(ui, title, 22.0, Weight::Bold, look::text());
    ui.space(2.0);
    paragraph(ui, text, 22.0, Weight::Regular, look::secondary());
}

/// What went wrong.
pub(super) fn failure(ui: &mut Ui, text: &str) {
    paragraph(ui, text, 15.0, Weight::Medium, colors::DANGER);
}

/// A field in `area`, which its group fills.
pub(super) fn field(ui: &mut Ui, name: &str, area: Rect, edit: TextEdit) -> Response {
    const INSET: f32 = 20.0;
    let around = ui.make_id(("field", name));
    let around = ui.interact(around, area, Sense::Click);
    let width = area.width() - INSET * 2.0;
    let inner = rect(area.min.x + INSET, area.min.y, width, area.height());
    let response = ui.in_rect(name, inner, |ui| ui.add(edit.frameless().width(width)));
    if around.clicked {
        ui.ctx.set_focus(Some(response.id));
    }
    response
}

/// Blue text that reacts to a click.
pub(super) fn link(ui: &mut Ui, text: &str, size: f32) -> bool {
    link_after(ui, 0.0, text, size).0
}

/// The same after the mark of what there is to know.
pub(super) fn info_link(ui: &mut Ui, text: &str, size: f32) -> bool {
    let (clicked, corner, color) = link_after(ui, 24.0, text, size);
    let disc = rect(corner.x, corner.y + size * 0.65 - 9.0, 18.0, 18.0);
    ui.painter().fill(disc, Corner::Capsule, color);
    let letter = ui.layout_text("i", &TextStyle::new(13.0).weight(Weight::Bold));
    ui.painter().text_centered(disc, &letter, Color::WHITE, 1.0);
    clicked
}

/// Leaves `left` free before the text. Returns whether it was clicked, where it
/// starts and its color.
fn link_after(ui: &mut Ui, left: f32, text: &str, size: f32) -> (bool, Vec2, Color) {
    let style = TextStyle::new(size).wrap(ui.available_width() - left);
    let layout = ui.layout_text(text, &style);
    let area = vec2(left + layout.size.x, layout.size.y + 12.0);
    let response = ui.allocate_response(area, Sense::Click);
    ui.ctx.focusable(response.id);
    describe(ui, response.id, Role::Button, response.rect, text);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let held = ui
        .ctx
        .animate_bool(response.id.with("held"), response.held, Tuning::SNAP);
    let color = colors::SYSTEM_BLUE.fade(1.0 - 0.6 * held);
    let corner = response.rect.min + vec2(0.0, 6.0);
    ui.painter().text(corner + vec2(left, 0.0), &layout, color);
    ui.focus_ring(response.id, response.rect, 8.0);
    (response.clicked, corner, color)
}

pub(super) fn spinner(ui: &mut Ui, center: Vec2, color: Color) {
    let turn = (ui.ctx.time * 5.5) as f32 % std::f32::consts::TAU;
    ui.painter()
        .arc(center, 9.0, 2.4, turn, 4.4, color.alpha(0.1), color);
    ui.ctx.request_repaint();
}

/// A button as wide as the page: `strong` ones are blue. The words give way to a
/// spinner while it is `busy`.
fn wide_button(ui: &mut Ui, text: &str, strong: bool, enabled: bool, busy: bool) -> bool {
    let response = ui.allocate_response(vec2(ui.available_width(), FIELD), Sense::Click);
    let id = response.id;
    let mut follow =
        |part: &str, on: bool, tuning: Tuning| ui.ctx.animate_bool(id.with(part), on, tuning);
    let on = follow("on", enabled && strong, Tuning::SMOOTH).clamp(0.0, 1.0);
    let held = follow("held", enabled && response.held, Tuning::PRESS).clamp(0.0, 1.0);
    let lit = follow("lit", enabled && response.hovered, Tuning::SNAP).clamp(0.0, 1.0);
    let waits = follow("busy", busy, Tuning::SMOOTH).clamp(0.0, 1.0);

    let place = response.rect.expand2(vec2(3.0, 1.5) * -held);
    let blue = colors::SYSTEM_BLUE.lerp(Color::WHITE, 0.1 * lit);
    let grey = look::cell().lerp(look::cell_pressed(), 0.5 + 0.4 * lit);
    let fill = grey.lerp(blue, on).lerp(Color::BLACK, 0.12 * held);
    ui.painter().fill(place, Corner::Capsule, fill);
    if waits > 0.01 {
        spinner(ui, place.center(), look::secondary().fade(waits));
    }
    let style = TextStyle::new(17.0).weight(Weight::Semibold);
    let layout = ui.layout_text(text, &style);
    let quiet = if strong {
        look::disabled()
    } else {
        look::text()
    };
    let ink = quiet.lerp(Color::WHITE, on).fade(1.0 - waits);
    let fitted = ((place.width() - 32.0) / layout.size.x.max(1.0)).min(1.0);
    ui.painter()
        .text_centered(place, &layout, ink, fitted * (1.0 - 0.02 * held));
    if !enabled || busy {
        return false;
    }
    ui.ctx.focusable(id);
    describe(ui, id, Role::Button, response.rect, text);
    ui.focus_ring(id, response.rect, Corner::Capsule);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    response.clicked
}

/// The large button of a page.
pub(super) fn proceed_button(ui: &mut Ui, text: &str, enabled: bool, busy: bool) -> bool {
    wide_button(ui, text, true, enabled, busy)
}

/// The one that does not go on.
pub(super) fn quiet_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    wide_button(ui, text, false, enabled, false)
}

/// A round button of glass with an arrow, at the top of a page.
pub(super) fn back_button(ui: &mut Ui, area: Rect, name: &str) -> bool {
    let place = rect(area.min.x + 16.0, area.min.y + TITLE_BAR + 2.0, 40.0, 40.0);
    let height = std::mem::replace(&mut ui.ctx.theme.control_height, 40.0);
    let response = ui.in_rect("back", place, |ui| {
        ui.add(Button::icon_only(Icon::ChevronLeft))
    });
    ui.ctx.theme.control_height = height;
    ui.ctx.access_label(response.id, name);
    response.clicked()
}

/// The scrolling column of a page, below the way back and above `footer`. What
/// is shorter than the window sits a little above its middle.
pub(super) fn column(
    ui: &mut Ui,
    area: Rect,
    id: &'static str,
    widest: f32,
    footer: f32,
    f: impl FnOnce(&mut Ui),
) {
    let view = Rect {
        min: area.min + vec2(0.0, TOP),
        max: area.max - vec2(0.0, footer),
    };
    let width = (area.width() - 48.0).clamp(120.0, widest);
    let measured = Id::new(id).with("height");
    let height: Option<f32> = ui.ctx.try_get(measured);
    let above = height.map_or(8.0, |height| {
        let above = ((view.height() - height - 28.0) * 0.42).max(8.0);
        ui.ctx
            .animate(measured.with("above"), above, Tuning::SMOOTH)
    });
    ui.in_rect(id, view, |ui| {
        ScrollArea::new()
            .id(id)
            .content_width(width)
            .insets(4.0, 24.0)
            .fade(16.0, 24.0)
            .show(ui, |ui| {
                ui.spacing = 0.0;
                ui.space(above);
                let top = ui.next_pos().y;
                f(ui);
                let now = ui.next_pos().y - top;
                // Rounding makes it differ a little with the place of the column.
                if height.is_none_or(|height| (height - now).abs() > 0.01) {
                    ui.ctx.set(measured, now);
                    ui.ctx.request_repaint();
                }
            });
    });
}

/// The place of the large button, at the bottom of a page.
pub(super) fn footer<R>(ui: &mut Ui, area: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    let width = (area.width() - 48.0).clamp(120.0, COLUMN);
    let place = rect(
        area.center().x - width * 0.5,
        area.max.y - FOOTER + 20.0,
        width,
        FIELD,
    );
    ui.in_rect("footer", place, f)
}

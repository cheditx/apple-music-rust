//! The menus of macOS 27, see [`Theme::desktop_menu`](crate::Theme::desktop_menu):
//! rows as tall as a line of text, in a panel as wide as their words. Measured
//! on Music at one pixel per point. How they come and go is in [`panel`].

use super::{MARKS, MenuItem, chevron, slid_onto};
use crate::accessibility::Role;
use crate::color::Color;
use crate::context::{Response, Sense};
use crate::geometry::{Rect, Vec2, vec2};
use crate::icon::Icon;
use crate::text::{TextStyle, Weight};
use crate::ui::Ui;
use crate::widgets::submenu::MenuHost;

mod panel;
#[cfg(test)]
mod tests;

pub(crate) use panel::Host;
pub(super) use panel::show;

/// Room between the edge of a menu and its rows.
const PAD: f32 = 5.0;
const ROW: f32 = 24.0;
const ROW_CORNER: f32 = 7.0;
const TEXT: f32 = 13.0;
/// From the edge of a row to its words, and what a check mark or an icon before
/// them takes.
const START: f32 = 11.0;
const CHECKS: f32 = 13.0;
const ICON: f32 = 22.0;
/// What a menu leaves free after its widest row, and the same when one of its
/// rows leads to more.
const END: f32 = 11.0;
const MORE: f32 = 64.0;
/// A menu above a control stands this far from it.
const ABOVE: f32 = 12.0;

/// The height of a line between two rows, with the room around it.
const LINE: f32 = 11.0;
/// The name of the rows under it: its height, how low its middle is, its size
/// and how much of the ink of the menu it keeps.
const HEADING: f32 = 23.0;
const HEADING_MIDDLE: f32 = 14.0;
const HEADING_TEXT: f32 = 11.0;
const HEADING_INK: f32 = 0.29;

/// The color of the chosen row of the menu that `ui` is in, if that is one of
/// a Mac.
pub(super) fn highlight(ui: &mut Ui) -> Option<Color> {
    Host::with(ui, |_| ())?;
    ui.ctx.theme.desktop_menu
}

/// Room for the check marks of a menu in which a row can have one.
fn checks(ui: &mut Ui, checkable: bool) -> f32 {
    if MenuHost::check_column(ui, checkable) > 0.0 { CHECKS } else { 0.0 }
}

/// Draws the line that [`Ui::separator`] asked for since the last row. Two of
/// them are one, and there is none above the first row or below the last.
fn line(ui: &mut Ui) {
    if Host::line_due(ui) {
        let r = ui.allocate(vec2(ui.available_width(), LINE));
        let left = START + checks(ui, false);
        let area = Rect { min: r.min + vec2(left, 5.0), max: vec2(r.max.x - START, r.min.y + 6.0) };
        let color = ui.surface.separator_color();
        ui.painter().fill(area, 0.0, color);
    }
}

/// The name of the rows that follow it in a menu of a Mac.
pub fn menu_heading(ui: &mut Ui, name: &str) {
    line(ui);
    let r = ui.allocate(vec2(ui.available_width(), HEADING));
    let layout = ui.layout_text(name, &TextStyle::new(HEADING_TEXT).weight(Weight::Semibold));
    Host::note(ui, START + layout.size.x, false);
    let ink = ui.surface.text_color().fade(HEADING_INK);
    let at = vec2(r.min.x + START, r.min.y + HEADING_MIDDLE - layout.size.y * 0.5);
    ui.painter().text(at, &layout, ink);
}

/// Below the control and in line with its left side, or above it where there
/// is no room.
fn place(anchor: Rect, size: Vec2, screen: Rect) -> Rect {
    let gap = if anchor.is_positive() { ABOVE } else { 0.0 };
    let above = anchor.min.y - gap - size.y;
    let below = anchor.max.y + size.y <= screen.max.y - 8.0 || above < 8.0;
    let y = if below { anchor.max.y } else { above };
    // Its outline is one pixel wide.
    Rect::from_min_size(vec2(anchor.min.x.round(), y.round()), size).clamp_inside(screen.shrink(8.0))
}

pub(super) fn row(item: MenuItem<'_>, ui: &mut Ui, highlight: Color) -> Response {
    line(ui);
    let mut r = ui.allocate_response(vec2(ui.available_width(), ROW), Sense::Click);
    let checked = item.checked == Some(true);
    ui.menu_row(r.id, r.rect, item.label, checked);
    if let Some(n) = ui.access(r.id, Role::MenuItem, r.rect) {
        n.label(item.label);
        if checked {
            n.selected(true);
        }
    }
    r.clicked |= slid_onto(ui, &r);
    let lit = Host::lit(ui, &r);
    let ink = if lit { Color::WHITE } else { ui.surface.text_color() };
    if lit {
        ui.painter().fill(r.rect, ROW_CORNER, highlight);
    }
    let middle = r.rect.center().y;
    let mut x = START + checks(ui, item.checked.is_some());
    if checked {
        let at = vec2(r.rect.min.x + START + 1.7, middle);
        ui.painter().icon_with_stroke(at, 13.0, Icon::Check, ink, MARKS);
    }
    if let Some(icon) = item.icon {
        ui.painter().icon(vec2(r.rect.min.x + x + 6.5, middle), 14.0, icon, ink);
        x += ICON;
    }
    let style = TextStyle::new(TEXT);
    let shortcut = ui.layout_text(item.shortcut, &style);
    let after = match (item.chevron, shortcut.size.x) {
        (true, _) => 26.0,
        (false, 0.0) => 0.0,
        (false, width) => width + 20.0,
    };
    let whole = ui.text_min_width(item.label, &style);
    Host::note(ui, x + whole + if item.chevron { 0.0 } else { after }, item.chevron);
    let room = r.rect.width() - x - after - START + 1.0;
    let label = ui.layout_text(item.label, &style.truncate(room));
    let mut p = ui.painter();
    p.text(vec2(r.rect.min.x + x, middle - label.size.y * 0.5), &label, ink);
    if item.chevron {
        chevron(&mut p, vec2(r.rect.max.x - 18.4, middle), 12.5, 0.0, ink);
    }
    let at = vec2(r.rect.max.x - START - shortcut.size.x, middle - shortcut.size.y * 0.5);
    p.text(at, &shortcut, ink.fade(0.55));
    r
}

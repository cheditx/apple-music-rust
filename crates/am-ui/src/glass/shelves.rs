//! The rows of cards of Home, New and Radio, with the sizes measured on Music
//! for macOS 27.2.

mod pick;

use am_applemusic::home::HomeSection;
use rust_glass::accessibility::Role;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::{scroll_offset, scroll_to};

use super::GlassApp;
use crate::lang::tr;
use crate::theme::{self, colors, Metrics};
use crate::{widgets, App, Message, Screen};

const GAP: f32 = 16.0;
/// The row of the title of a shelf, and the middle of the title in it.
const TITLE: Vec2 = vec2(42.3, 17.3);
/// What is left free on the right, besides the margin of the page, so that the
/// next card shows.
const PEEK: f32 = 16.0;
const ARROW: Vec2 = vec2(28.0, 52.0);
/// Large cards in a window as narrow as a phone.
const NARROW: f32 = 240.0;

/// How many large and small cards a page shows: three and four in windows of 980
/// and 1090 points, four and five at 1433. Where it changes is an estimate.
fn columns(room: f32) -> (usize, usize) {
    let large = 3 + ((room - 688.0).max(0.0) / 340.0) as usize;
    (large, large + 1)
}

fn width_of(room: f32, count: usize) -> f32 {
    (room + GAP) / count as f32 - GAP
}

/// A cover with the two lines under it.
fn small_card(ui: &Ui, metrics: Metrics) -> Vec2 {
    let room = ui.available_width() - PEEK;
    let width = match metrics.compact {
        true => super::phone::CARD,
        false => width_of(room, columns(room).1),
    };
    vec2(width, width + widgets::CARD_WORDS)
}

impl GlassApp {
    /// A row of cards that scrolls sideways out of both edges of the window,
    /// under the sidebar too. With a mouse two arrows show over it.
    pub(super) fn strip(
        &mut self,
        ui: &mut Ui,
        key: usize,
        count: usize,
        card: Vec2,
        mut draw: impl FnMut(&mut Self, &mut Ui, usize),
    ) {
        const ID: &str = "strip";
        let start = ui.next_pos();
        let width = ui.available_width();
        let view = rect(0.0, start.y, ui.ctx.screen.width(), card.y);
        let after = view.max.x - start.x - width;
        let total = start.x + count as f32 * (card.x + GAP) - GAP + after;
        let step = card.x + GAP;
        let clip = ui.clip;
        ui.in_rect(("strip", key), view, |ui| {
            let most = (total - view.width()).max(0.0);
            let offset = scroll_offset(ui, ID).x.clamp(0.0, most);
            ScrollArea::horizontal()
                .id(ID)
                .width(view.width())
                .height(card.y)
                .hide_bars()
                .show(ui, |ui| {
                    ui.spacing = 0.0;
                    // The shadows of the cards end further down than the row.
                    ui.clip.max.y = clip.max.y.min(view.max.y + 60.0);
                    let row = ui.allocate(vec2(total, card.y));
                    for index in 0..count {
                        let x = row.min.x + start.x + index as f32 * step;
                        let area = rect(x, row.min.y, card.x, card.y);
                        if area.max.x > view.min.x && area.min.x < view.max.x {
                            ui.in_rect(("card", index), area, |ui| draw(self, ui, index));
                        }
                    }
                });
            let page = rect(start.x - GAP, view.min.y, view.max.x, card.y);
            let over = ui.ctx.input.pointer.is_some_and(|at| page.contains(at));
            let over = over && most >= 1.0 && view.intersects(&ui.clip);
            let whole = (width / step).floor().max(1.0) * step;
            let middle = view.center().y;
            // They stand on the edge of the first card and of the one that peeks.
            let end = (start.x + whole).min(view.max.x - ARROW.x);
            for (x, name, to, shown) in [
                (start.x, tr("Previous"), offset - whole, offset > 1.0),
                (end, tr("Next"), offset + whole, offset < most - 1.0),
            ] {
                let id = ui.make_id(("strip-arrow", name));
                let shown = over && shown;
                let there = ui.ctx.animate_bool(id.with("shown"), shown, Tuning::SNAP);
                if there < 0.01 {
                    continue;
                }
                let area = Rect::from_center_size(vec2(x, middle), ARROW);
                let clicked = shown && ui.interact(id, area, Sense::Click).clicked;
                ui.ctx.access_label(id, name);
                arrow(ui, area, x == start.x, there);
                if clicked {
                    scroll_to(ui, ID, vec2(to.clamp(0.0, most), 0.0));
                    ui.ctx.request_repaint();
                }
            }
        });
        ui.allocate(vec2(width, card.y));
    }

    /// A shelf of albums, playlists, stations or videos, under its title.
    pub(super) fn draw_card_shelf(
        &mut self,
        ui: &mut Ui,
        app: &App,
        metrics: Metrics,
        key: usize,
        section: &HomeSection,
        videos: bool,
    ) {
        let spacing = std::mem::replace(&mut ui.spacing, 0.0);
        // The songs played last have a page of their own to go to.
        let page = section.recent.then_some(Screen::History);
        self.shelf_title(ui, &section.title, page);
        let items = &section.items;
        let room = ui.available_width() - PEEK;
        let large = columns(room).0;
        if section.hero {
            let width = match metrics.compact {
                true => NARROW,
                false => width_of(room, large),
            };
            let card = vec2(width, width * 4.0 / 3.0);
            self.strip(ui, key, items.len(), card, |me, ui, index| {
                me.pick_card(ui, app, &items[index], card);
            });
        } else if videos {
            let width = match metrics.compact {
                true => (room * 0.8).min(300.0),
                false => width_of(room, large),
            };
            let card = vec2(width, width * 9.0 / 16.0 + 52.0);
            self.strip(ui, key, items.len(), card, |me, ui, index| {
                me.draw_wide_card(ui, "", &items[index], 16.0 / 9.0);
            });
        } else {
            let card = small_card(ui, metrics);
            self.strip(ui, key, items.len(), card, |me, ui, index| {
                me.draw_home_card(ui, app, &items[index]);
            });
        }
        ui.spacing = spacing;
    }

    /// The stations made in this app, whatever Apple sent.
    pub(super) fn draw_station_shelf(&mut self, ui: &mut Ui, app: &App, metrics: Metrics) {
        let stations = app.stations();
        if stations.is_empty() {
            return;
        }
        let spacing = std::mem::replace(&mut ui.spacing, 0.0);
        self.shelf_title(ui, tr("Stations"), Some(Screen::Stations));
        let card = small_card(ui, metrics);
        let key = super::home::STATIONS_SHELF_PAGE;
        self.strip(ui, key, stations.len(), card, |me, ui, index| {
            me.station_card(ui, app, &stations[index]);
        });
        ui.spacing = spacing;
    }

    /// The title of a shelf, with a mark when it leads to `page`. Gives its row.
    pub(super) fn shelf_title(&mut self, ui: &mut Ui, name: &str, page: Option<Screen>) -> Rect {
        let dark = widgets::on_dark(ui);
        let row = ui.allocate(vec2(ui.available_width(), TITLE.x));
        // As wide as at 15 on a Mac, which brings the letters closer.
        let style = TextStyle::new(14.6).weight(Weight::Semibold);
        let title = ui.layout_text(name, &style.truncate(row.width() - 20.0));
        let middle = row.min.y + TITLE.y;
        let at = vec2(row.min.x, middle - title.size.y * 0.5);
        ui.painter().text(at, &title, colors::label(dark));
        let area = rect(at.x, at.y, title.size.x + 20.0, title.size.y);
        let id = ui.make_id(("shelf-title", name));
        let Some(page) = page else {
            if let Some(node) = ui.access(id, Role::Label, area) {
                node.label(name);
            }
            return row;
        };
        let response = ui.interact(id, area, Sense::Click);
        ui.ctx.focusable(id);
        ui.ctx.access_label(id, name);
        ui.focus_ring(id, area, Corner::Radius(4.0));
        let ink = colors::secondary(dark);
        let point = vec2(area.max.x - 7.0, middle);
        let painter = &mut ui.painter();
        painter.line(point + vec2(-2.5, -5.0), point + vec2(2.5, 0.0), 1.8, ink);
        painter.line(point + vec2(2.5, 0.0), point + vec2(-2.5, 5.0), 1.8, ink);
        if response.clicked {
            self.send(Message::Navigate(page));
        }
        row
    }
}

fn arrow(ui: &mut Ui, area: Rect, back: bool, there: f32) {
    let dark = ui.ctx.theme.dark;
    let glass = Glass::new(
        area,
        Corner::Radius(area.width() * 0.5),
        theme::raised(dark),
    );
    ui.painter().glass(&glass.presence(there));
    let side = if back { -1.0 } else { 1.0 };
    let (center, ink) = (area.center(), colors::label(dark).alpha(there * 0.85));
    let tip = center + vec2(3.0 * side, 0.0);
    for end in [-14.0, 14.0] {
        let end = center + vec2(-3.0 * side, end);
        ui.painter().line(tip, end, 2.2, ink);
    }
}

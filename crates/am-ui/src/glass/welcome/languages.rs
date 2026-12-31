//! The choice of the language.

use std::f32::consts::TAU;

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;

use super::parts::{column, describe, COLUMN};
use super::{appearance as look, GlassApp, Step, LANGUAGES};
use crate::theme::colors;
use crate::top_albums::TopAlbumsMessage;
use crate::Message;

const ROW: f32 = 52.0;
/// Rounding of the list.
const ROUND: f32 = 26.0;
/// The globe of the setup, made of lines.
fn globe(ui: &mut Ui, center: Vec2, radius: f32) {
    const PIECES: usize = 48;
    let mut painter = ui.painter();
    let mut path = |point: &dyn Fn(f32) -> Vec2| {
        for piece in 0..PIECES {
            let at = |piece: usize| center + point(piece as f32 / PIECES as f32) * radius;
            painter.line(at(piece), at(piece + 1), 2.6, colors::SYSTEM_BLUE);
        }
    };
    for width in [1.0f32, 0.5] {
        path(&|t| vec2((t * TAU).cos() * width, (t * TAU).sin()));
    }
    path(&|t| vec2(0.0, t * 2.0 - 1.0));
    for height in [0.0f32, -0.5, 0.5] {
        let half = (1.0 - height * height).sqrt();
        path(&|t| vec2((t * 2.0 - 1.0) * half, height));
    }
}

impl GlassApp {
    pub(super) fn draw_languages(&mut self, ui: &mut Ui, area: Rect, active: bool) {
        let mut chosen = None;
        column(ui, area, "welcome-languages", COLUMN, 0.0, |ui| {
            let top = ui.allocate(vec2(ui.available_width(), 80.0));
            globe(ui, top.center(), 36.0);
            ui.space(34.0);
            let size = vec2(ui.available_width(), ROW * LANGUAGES.len() as f32);
            let list = ui.allocate(size);
            ui.painter().fill(list, ROUND, look::cell());
            let mask = ui
                .painter()
                .add_mask(list, ROUND, false, Default::default());
            for index in 0..LANGUAGES.len() {
                let top = list.min.y + index as f32 * ROW;
                let row = rect(list.min.x, top, list.width(), ROW);
                if language_row(ui, row, index, mask) && active {
                    chosen = Some(index);
                }
            }
        });
        if let Some(index) = chosen {
            self.welcome.language = index;
            self.welcome.step = Step::Theme;
            self.send(Message::TopAlbums(TopAlbumsMessage::Wanted));
            ui.ctx.set_focus(None);
            self.send(Message::SetLanguage(LANGUAGES[index].tag.into()));
        }
    }
}

fn language_row(ui: &mut Ui, row: Rect, index: usize, mask: u32) -> bool {
    let name = LANGUAGES[index].name;
    let id = ui.make_id(("language", index));
    let response = ui.interact(id, row, Sense::Click);
    ui.ctx.focusable(id);
    describe(ui, id, Role::Button, row, name);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let lit = if response.held {
        1.0
    } else if response.hovered {
        0.4
    } else {
        0.0
    };
    let lit = ui.ctx.animate(id.with("lit"), lit, Tuning::SNAP);
    if lit > 0.003 {
        ui.painter().with_mask(mask, |painter| {
            painter.fill(row, 0.0, look::cell_pressed().fade(lit));
        });
    }
    let layout = ui.layout_text(name, &TextStyle::new(17.0).weight(Weight::Medium));
    let left = row.min.x + 20.0;
    let at = vec2(left, row.center().y - layout.size.y * 0.5);
    ui.painter().text(at, &layout, look::text());
    let arrow = vec2(row.max.x - 22.0, row.center().y);
    ui.painter()
        .icon(arrow, 15.0, Icon::ChevronRight, look::disabled());
    if index > 0 {
        let line = rect(left, row.min.y, row.max.x - left - 20.0, 1.0);
        ui.painter().fill(line, 0.0, look::line());
    }
    ui.focus_ring(id, row.shrink(2.0), ROUND - 2.0);
    response.clicked
}

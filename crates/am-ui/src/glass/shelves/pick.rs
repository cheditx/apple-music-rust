//! A large card of Home: a picture three by four with its words over it.

use am_applemusic::home::{HomeItem, ItemKind};
use rust_glass::prelude::*;

use super::GlassApp;
use crate::theme::{colors, rounded};
use crate::{widgets, App};

impl GlassApp {
    /// A picture three by four, with what it is written over its lower part.
    pub(super) fn pick_card(&mut self, ui: &mut Ui, app: &App, item: &HomeItem, size: Vec2) {
        let response = ui.allocate_response(size, Sense::Click);
        let area = response.rect;
        let corner = Corner::Radius(rounded::COVER);
        let pick = &item.pick;
        ui.ctx.focusable(response.id);
        ui.ctx.access_label(response.id, &item.title);
        let visible = area.intersects(&ui.clip);
        let artwork = pick.tall.as_ref().or(item.artwork.as_ref());
        self.request_card_artwork(visible, artwork);
        if response.clicked() {
            self.open_home_item(item);
        }
        if !visible {
            return;
        }
        // Fitted to the light around the cards of a Mac, within a level of 255.
        let shadow = area.translate(vec2(0.0, 14.5)).shrink(12.0);
        ui.painter()
            .shadow(shadow, Corner::Radius(39.0), 27.7, Color::black(0.3));
        let motion = pick.motion.as_deref();
        let image = motion
            .and_then(|motion| self.motion_cover(ui.ctx, motion, size.x))
            .or_else(|| self.listed_artwork(artwork));
        if pick.tall.is_some() {
            widgets::cover(ui, area, image, rounded::COVER, app.dark);
        } else if crate::collections::own_playlist(&item.id) {
            // A playlist of the listener: its cover on a plain card.
            ui.painter().fill(area, corner, Color::hex(0x222224));
            const WORDS: f32 = 117.0;
            let side = (size.x - 32.0).min(size.y - WORDS);
            let left = area.center().x - side * 0.5;
            let cover = rect(left, area.min.y + 16.0, side, side);
            widgets::cover(ui, cover, image, rounded::SMALL_COVER, true);
        } else {
            extended(ui, area, image, app.dark);
        }
        let edge = if app.dark {
            Color::white(0.1)
        } else {
            Color::black(0.05)
        };
        ui.painter().stroke(area, corner, 1.0, edge);
        words(ui, area, item);
        ui.focus_ring(response.id, area, corner);
    }
}

/// The square cover, running on under the words and darker there.
fn extended(ui: &mut Ui, area: Rect, image: Option<ImageId>, dark: bool) {
    let corner = Corner::Radius(rounded::COVER);
    let side = area.width();
    let cover = rect(area.min.x, area.min.y, side, side);
    ui.painter()
        .fill(area, corner, colors::label(dark).alpha(0.08));
    if let Some(image) = image {
        // The last rows of the picture, drawn out to the bottom.
        let end = rect(0.0, 0.96, 1.0, 0.04);
        ui.painter().image(area, corner, image, end, Color::WHITE);
        let whole = rect(0.0, 0.0, 1.0, 1.0);
        ui.painter()
            .image(cover, corner, image, whole, Color::WHITE);
        let square = rect(area.min.x, cover.max.y - 14.0, side, 14.0);
        ui.painter()
            .image(square, Corner::Radius(0.0), image, end, Color::WHITE);
    }
    let shade = rect(
        area.min.x,
        cover.max.y - 60.0,
        side,
        area.max.y - cover.max.y + 60.0,
    );
    let (from, to) = (Color::black(0.0), Color::black(0.72));
    ui.painter()
        .gradient(shade, corner, from, to, vec2(0.0, 1.0));
}

/// From the last line up: what it is about, its title and why it is here.
fn words(ui: &mut Ui, area: Rect, item: &HomeItem) {
    const INSET: f32 = 16.0;
    const LINE: f32 = 19.0;
    let pick = &item.pick;
    let room = area.width() - 2.0 * INSET;
    let about = match (&pick.notes, &item.kind) {
        (Some(notes), ItemKind::Playlist | ItemKind::Station) => Some(notes.clone()),
        // What a station says of itself is why it is here.
        (_, ItemKind::Station) if pick.reason.is_some() => None,
        _ => Some(crate::glass::home::subtitle(item)),
    };
    // The picture of a mix has its name on it.
    let named = pick.tall.is_some() && pick.notes.is_some() && item.kind == ItemKind::Playlist;
    let small = |weight| TextStyle::new(12.0).weight(weight);
    let mut middle = area.max.y - 24.6;
    let mut put = |ui: &mut Ui, text: &str, style: TextStyle, most: usize, ink: Color| {
        for line in lines(ui, text, &style, room, most).iter().rev() {
            let line = ui.layout_text(line, &style.truncate(room));
            let at = vec2(area.min.x + INSET, middle - line.size.y * 0.5);
            ui.painter().text(at, &line, ink);
            middle -= LINE;
        }
        middle -= 2.0;
    };
    if let Some(about) = about {
        let most = if named { 3 } else { 2 };
        put(ui, &about, small(Weight::Regular), most, Color::white(0.95));
    }
    if !named {
        let style = TextStyle::new(13.0).weight(Weight::Semibold);
        put(ui, &item.title, style, 2, Color::WHITE);
    }
    if let Some(reason) = &pick.reason {
        put(ui, reason, small(Weight::Regular), 1, Color::white(0.72));
    }
}

/// `text` cut between words into lines of `room`; the last one keeps the rest.
fn lines(ui: &mut Ui, text: &str, style: &TextStyle, room: f32, most: usize) -> Vec<String> {
    let mut done = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = match line.is_empty() {
            true => word.to_string(),
            false => format!("{line} {word}"),
        };
        let full = !line.is_empty() && ui.layout_text(&longer, style).size.x > room;
        if full && done.len() + 1 < most {
            done.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = longer;
        }
    }
    done.push(line);
    done
}

//! What stands under the songs of an album or a playlist.

use am_core::{Album, Track};
use rust_glass::prelude::*;

use super::{text_link, Page};
use crate::glass::playlists::{length, long_date, track_count};
use crate::glass::GlassApp;
use crate::lang::tr;
use crate::theme::spacing;
use crate::{App, Message};

/// The words start where the numbers of the songs do on a Mac.
const INSET: f32 = 12.0;

/// Release date, size and rights, under the last song.
/// `more` follows the count of the songs on its line; `asking` keeps the place
/// of the rights until they arrive.
pub(in crate::glass) fn album_footer(
    ui: &mut Ui,
    page: Page,
    album: Option<&Album>,
    tracks: &[Track],
    more: &[String],
    asking: bool,
) {
    let mut lines = Vec::new();
    if let Some(date) = album.and_then(|a| long_date(a.release_date.as_deref()?)) {
        lines.push(date);
    }
    let millis: u64 = tracks.iter().filter_map(|t| t.duration_ms).sum();
    let mut count = format!("{}, {}", track_count(tracks.len()), length(millis / 60_000));
    for part in more {
        count = format!("{count} · {part}");
    }
    lines.push(count);
    match album.and_then(|a| a.about.copyright.clone()) {
        Some(rights) => lines.push(rights),
        None if asking => lines.push(" ".into()),
        None => {}
    }
    footer_lines(ui, page, &lines);
}

/// The small lines at the end of the page, one under the other.
pub(in crate::glass) fn footer_lines(ui: &mut Ui, page: Page, lines: &[String]) {
    let spacing = std::mem::replace(&mut ui.spacing, 0.0);
    ui.space(page.of(36.0, spacing::LG));
    let inset = page.of(INSET, 0.0);
    let width = ui.available_width();
    for text in lines {
        let style = TextStyle::new(13.0).wrap((width - inset).max(1.0));
        let layout = ui.layout_text(text, &style);
        let height = layout.size.y.max(page.of(18.0, 0.0));
        let area = ui.allocate(vec2(width, height));
        ui.painter()
            .text(area.min + vec2(inset, 0.0), &layout, page.soft());
    }
    ui.spacing = spacing;
}

impl GlassApp {
    /// The way to the songs of the album that the library doesn't have.
    pub(super) fn rest_of_album(&self, ui: &mut Ui, app: &App, page: Page) {
        let Some(catalog) = app.rest_of_album() else {
            return;
        };
        let label = tr("Show Complete Album");
        ui.space(page.of(22.0, spacing::MD));
        let layout = ui.layout_text(label, &TextStyle::new(13.0));
        let line = ui.allocate(vec2(ui.available_width(), layout.size.y));
        let at = line.min + vec2(page.of(INSET, 0.0), 0.0);
        let area = rect(at.x, at.y, layout.size.x, layout.size.y).expand(4.0);
        let link = text_link(ui, "complete-album", area, label);
        let color = if link.hovered { page.soft() } else { page.ink };
        ui.painter().text(at, &layout, color);
        if link.clicked() {
            self.send(Message::OpenAlbum(catalog));
        }
    }
}

//! The page of a catalog artist, laid out as Apple Music does: the head, what
//! the artist pinned beside the top songs, then one row per kind of release,
//! the similar artists last. It is dark whatever the appearance of the app.

mod featured;
mod ground;
mod head;
mod menu;
#[cfg(test)]
mod preview;
mod shelves;
mod songs;

use crate::lang::{fill, tr};
use am_applemusic::artist::{
    ArtistCard, ArtistPage, ArtistShelf, CardLink, CardShape, Featured, Heading,
};
use rust_glass::accessibility::Role;
use rust_glass::prelude::*;

use super::album::{bar, line, navigation, round, round_of, Page, ABOVE, BUTTON, MAC_BUTTON};
use super::GlassApp;
use crate::collection_menu::CollectionMessage;
use crate::theme::{colors, rounded, spacing, Metrics};
use crate::widgets;
use crate::{App, Message};
pub(super) use ground::middle;
use ground::soft;
use shelves::{artist_heading, few_lines, Row};

/// Between two cards, and between two columns.
const GAP: f32 = 16.0;

fn open(link: &CardLink) -> Message {
    match link {
        CardLink::Album(id) => Message::OpenAlbum(id.clone()),
        CardLink::Playlist(id) => Message::OpenPlaylist(id.clone()),
        CardLink::Station(id) => Message::PlayStation(id.clone()),
        CardLink::Artist { id, name } => Message::OpenArtistPage {
            id: id.clone(),
            name: name.clone(),
        },
        CardLink::Web(url) => Message::OpenLink(url.clone()),
    }
}

/// A block of text on as many lines as it needs.
fn paragraph(ui: &mut Ui, text: &str, size: f32, color: Color) {
    let width = ui.available_width();
    let layout = ui.layout_text(text, &TextStyle::new(size).wrap(width));
    let area = ui.allocate(vec2(width, layout.size.y));
    ui.painter().text(area.min, &layout, color);
}

impl GlassApp {
    pub(super) fn draw_artist(&mut self, ui: &mut Ui, app: &App, metrics: Metrics, name: &str) {
        let Some(page) = app.artists.pages.get(name) else {
            return;
        };
        let spacing = std::mem::replace(&mut ui.spacing, 0.0);
        let colors = self.draw_artist_head(ui, app, metrics, page);
        if app.artists.info.as_deref() == Some(page.name.as_str()) {
            draw_artist_info(ui, app, page);
            ui.space(spacing::XL);
        }
        self.draw_first_block(ui, app, metrics, colors, page);
        for (index, shelf) in page.shelves.iter().enumerate() {
            // Row 0 is the top songs.
            self.draw_artist_shelf(ui, app, metrics, colors, page, index + 1, shelf);
        }
        ui.spacing = spacing;
    }

    /// The release the artist pinned, with the top songs at its side where
    /// there is room for both.
    fn draw_first_block(
        &mut self,
        ui: &mut Ui,
        app: &App,
        metrics: Metrics,
        colors: Page,
        page: &ArtistPage,
    ) {
        let room = ui.available_width();
        // Only with an account is there a library to add to.
        let account = page.favourite.is_some();
        let featured = page.featured.as_ref();
        if metrics.compact {
            if let Some(featured) = featured {
                self.draw_featured(ui, app, colors, page, featured, account);
                ui.space(spacing::XL);
            }
            self.draw_top_songs(ui, app, colors, page, 1);
            return;
        }
        // The web player shows two of them at 840, three at 1120, four at 2238.
        let columns = match room {
            ..1000.0 => 2.0,
            ..1500.0 => 3.0,
            _ => 4.0,
        };
        // The columns fill the page and the space after the last one is in its
        // margin, where the next one shows.
        let pitch = if colors.mac { room } else { room + GAP } / columns;
        let start = ui.next_pos();
        let mut songs = rect(start.x, start.y, room, 0.0);
        let mut height = 0.0_f32;
        if let Some(featured) = featured {
            let area = rect(start.x, start.y, pitch - GAP, 0.0);
            let ((), size) = ui.in_rect_sized("featured", area, |ui| {
                self.draw_featured(ui, app, colors, page, featured, account)
            });
            height = size.y;
            songs.min.x += pitch;
        }
        let beside = columns as usize - usize::from(featured.is_some());
        let ((), size) = ui.in_rect_sized("top-songs", songs, |ui| {
            // What scrolls away does not pass over the release.
            ui.clip.min.x = ui.clip.min.x.max(songs.min.x - spacing::SM);
            if !colors.mac {
                ui.clip.max.x = ui.clip.max.x.min(songs.max.x + spacing::SM);
            }
            self.draw_top_songs(ui, app, colors, page, beside);
        });
        ui.allocate(vec2(room, height.max(size.y)));
    }
}

fn draw_artist_info(ui: &mut Ui, app: &App, page: &ArtistPage) {
    widgets::section_title(ui, &fill("About {0}", &[&page.name]), app.dark);
    if let Some(bio) = &page.bio {
        paragraph(ui, bio, 14.0, colors::label(app.dark));
        ui.space(spacing::MD);
    }
    let facts = [
        (tr("From"), &page.origin),
        (tr("Born"), &page.born),
        (tr("Genre"), &page.genre),
    ];
    for (label, value) in facts {
        if let Some(value) = value {
            paragraph(
                ui,
                &format!("{label}: {value}"),
                13.0,
                colors::secondary(app.dark),
            );
        }
    }
}

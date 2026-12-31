//! What the artist pinned, or their latest release.

use super::*;

const COVER: f32 = 160.0;

impl GlassApp {
    pub(super) fn draw_featured(
        &mut self,
        ui: &mut Ui,
        app: &App,
        page: Page,
        artist: &ArtistPage,
        featured: &Featured,
        account: bool,
    ) {
        let card = &featured.card;
        let heading = match &featured.heading {
            Heading::Pinned => fill("Pinned by {0}", &[&artist.name]),
            Heading::Latest => tr("Latest Release").to_string(),
            Heading::Other(title) => title.clone(),
        };
        artist_heading(ui, page, &heading, None);
        ui.space(10.0);
        let width = ui.available_width();
        let response = ui.allocate_response(vec2(width, COVER), Sense::Click);
        ui.ctx.focusable(response.id);
        ui.ctx.access_label(response.id, &card.title);
        let area = response.rect;
        let art = rect(area.min.x, area.min.y, COVER, COVER);
        self.artist_picture(ui, card, art, Corner::Radius(rounded::COVER), &response);

        let addable = match &card.link {
            CardLink::Album(id) => Some(("albums", id)),
            CardLink::Playlist(id) => Some(("playlists", id)),
            _ => None,
        }
        .filter(|_| account);
        let left = art.max.x + GAP;
        let badge = if card.explicit { 20.0 } else { 0.0 };
        let room = (area.max.x - left - badge).max(40.0);
        let date = super::super::playlists::long_date(&featured.date);
        let date = date.unwrap_or_else(|| featured.date.clone());
        let about = match featured.tracks {
            Some(1) => tr("1 song").to_string(),
            Some(count) => fill("{0} songs", &[&count]),
            None => card.subtitle.clone(),
        };
        let (small, title, below) = if page.mac {
            let title = TextStyle::new(13.0).weight(Weight::Semibold);
            (12.0, (3.0, title), 12.0)
        } else {
            (11.0, (2.0, TextStyle::new(15.0)), 15.0)
        };
        let lines: Vec<_> = [
            (&date, (2.0, TextStyle::new(small)), soft(page)),
            (&card.title, title, page.ink),
            (&about, (2.0, TextStyle::new(below)), soft(page)),
        ]
        .into_iter()
        .filter(|(text, ..)| !text.is_empty())
        .map(|(text, (most, style), color)| (few_lines(ui, text, room, most, style), color))
        .collect();
        let side = if page.mac { 28.0 } else { BUTTON };
        let button = if addable.is_some() { side + 8.0 } else { 0.0 };
        let height: f32 = lines.iter().map(|(line, _)| line.size.y + 1.0).sum();
        let mut y = area.center().y - (height + button) * 0.5;
        for (index, (line, color)) in lines.iter().enumerate() {
            if index == 1 && card.explicit {
                let (at, size) = if page.mac {
                    // After the last word.
                    let (x, top, height) = line.caret(usize::MAX);
                    (vec2(left + x + 5.0, y + top + height * 0.5 - 5.0), 10.0)
                } else {
                    let middle = y + line.size.y * 0.5;
                    (vec2(area.max.x - 14.0, middle - 5.5), 11.0)
                };
                crate::glyphs::EXPLICIT.draw(ui, at, size, soft(page));
            }
            ui.painter().text(vec2(left, y), line, *color);
            y += line.size.y + 1.0;
        }

        let mut opened = response.clicked();
        if let Some((kind, id)) = addable {
            let added = app.added_to_library(id);
            let (name, icon) = if added {
                (tr("Added to the library"), Icon::Check)
            } else {
                (tr("Add to Library"), Icon::Plus)
            };
            let at = rect(left, y + 8.0, side, side);
            let add = ui.row_in_rect("release-add", at, |ui| round_of(ui, page, name, side, 0.12));
            let size = if page.mac { 14.0 } else { 16.0 };
            ui.painter().icon(add.rect.center(), size, icon, page.ink);
            if add.clicked() {
                opened = false;
                if !added {
                    let id = id.clone();
                    self.send(Message::Collection(CollectionMessage::AddToLibrary {
                        kind,
                        id,
                    }));
                }
            }
        }
        ui.focus_ring(response.id, area, Corner::Radius(rounded::COVER));
        if opened {
            self.send(open(&card.link));
        }
    }
}

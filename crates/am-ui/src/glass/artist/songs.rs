//! The top songs, three to a column.

use super::*;

const ROWS: usize = 3;
/// With the line under it, a row takes 60.
const HEIGHT: f32 = 59.0;
const COVER: f32 = 40.0;
/// Where the titles start, after the covers.
const TITLES: f32 = COVER + GAP;

impl GlassApp {
    pub(super) fn draw_top_songs(
        &mut self,
        ui: &mut Ui,
        app: &App,
        page: Page,
        artist: &ArtistPage,
        columns: usize,
    ) {
        if artist.top.is_empty() {
            return;
        }
        let count = artist.top.len().div_ceil(ROWS);
        let row = Row {
            artist: &artist.name,
            index: 0,
            columns,
            count,
        };
        // The next column shows at the edge: on a phone in the room of these,
        // and in a large window in the margin of the page.
        let room = match page.mac {
            true => ui.available_width(),
            false => ui.available_width() - spacing::XL + GAP,
        };
        let width = room / columns as f32 - GAP;
        let card = vec2(width, ROWS as f32 * (HEIGHT + 1.0));
        self.artist_row(
            ui,
            app,
            page,
            tr("Top Songs"),
            &row,
            card,
            |me, ui, column| {
                ui.spacing = 0.0;
                let start = column * ROWS;
                let end = (start + ROWS).min(artist.top.len());
                for index in start..end {
                    me.draw_top_song(ui, app, page, artist, index);
                    if index + 1 < end {
                        line(ui, page, TITLES);
                    }
                }
            },
        );
    }

    fn draw_top_song(
        &mut self,
        ui: &mut Ui,
        app: &App,
        page: Page,
        artist: &ArtistPage,
        index: usize,
    ) {
        let track = &artist.top[index];
        let width = ui.available_width();
        let mut row = ui.allocate_response(vec2(width, HEIGHT), Sense::Click);
        ui.ctx.focusable(row.id);
        ui.ctx.access_label(row.id, &track.title);
        let menu_open = ui.ctx.popup_open(row.id.with("ctx"));
        if menu_open || (row.hovered && !track.info.unavailable) {
            ui.painter().fill(
                row.rect.expand2(vec2(6.0, -3.0)),
                Corner::Radius(8.0),
                page.ink.alpha(0.07),
            );
        }
        ui.focus_ring(row.id, row.rect, Corner::Radius(8.0));
        let opacity = ui.opacity;
        if track.info.unavailable {
            ui.opacity = opacity * widgets::UNAVAILABLE;
        }
        let min = row.rect.min;
        let art = rect(min.x, min.y + 10.0, COVER, COVER);
        let image = self.listed_artwork(track.artwork.as_ref());
        widgets::cover(ui, art, image, rounded::SMALL_COVER, app.dark);
        let visible = row.rect.intersects(&ui.clip);
        self.request_visible_artwork(visible, track.artwork.as_ref());
        let active = app.now.as_ref().is_some_and(|now| now.id == track.id);
        if active {
            let playing = app.transport == am_audio::Transport::Playing;
            widgets::playing_cover(ui, art, playing);
        }

        let dots = rect(
            row.rect.max.x - 32.0,
            row.rect.center().y - 16.0,
            32.0,
            32.0,
        );
        let more = ui.interact(row.id.with("more"), dots, Sense::Click);
        ui.ctx.focusable(more.id);
        ui.ctx
            .access_label(more.id, fill("Options for {0}", &[&track.title]));
        if more.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            ui.painter()
                .fill(dots, Corner::Capsule, page.ink.alpha(0.12));
        }
        ui.focus_ring(more.id, dots, Corner::Capsule);
        ui.painter()
            .icon(dots.center(), 17.0, Icon::Ellipsis, page.ink.alpha(0.8));

        let left = min.x + TITLES;
        let room = (dots.min.x - 10.0 - left).max(40.0);
        let badge = if track.info.explicit { 16.0 } else { 0.0 };
        let title = widgets::fitted(&track.title, room - badge, 13.0);
        let weight = if active {
            Weight::Semibold
        } else {
            Weight::Regular
        };
        let layout = ui.layout_text(&title, &TextStyle::new(13.0).weight(weight));
        ui.painter()
            .text(vec2(left, min.y + 13.5), &layout, page.ink);
        if track.info.explicit {
            let middle = min.y + 13.5 + layout.size.y * 0.5;
            let at = vec2(left + layout.size.x + 5.0, middle - 5.0);
            crate::glyphs::EXPLICIT.draw(ui, at, 10.0, soft(page));
        }
        let year = artist.top_years.get(index).map_or("", String::as_str);
        let subtitle = if year.is_empty() {
            track.album.clone()
        } else {
            format!("{} · {year}", track.album)
        };
        widgets::text(
            ui,
            vec2(left, min.y + 31.0),
            &widgets::fitted(&subtitle, room, 12.0),
            12.0,
            Weight::Regular,
            soft(page),
        );
        ui.opacity = opacity;

        if crate::glass::song_click::play(ui, app, &row, track, None) {
            self.send(Message::PlayTracks {
                tracks: artist.top.clone(),
                start: index,
            });
        }
        // The dots open the same menu as the secondary button.
        row.secondary_clicked |= more.clicked() || more.secondary_clicked;
        if visible || menu_open {
            self.track_menu(ui, &row, track, app);
        }
    }
}

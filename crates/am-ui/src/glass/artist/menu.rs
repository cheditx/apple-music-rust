//! The buttons of the page, and the menu of the artist.

use super::*;
use crate::glyphs::{INFO, PLAY_DISC, TICKETS};

impl GlassApp {
    /// The options of a large page, which stay at the top of the window.
    pub(super) fn artist_bar(&mut self, ui: &mut Ui, app: &App, page: Page, artist: &ArtistPage) {
        let count = 1 + usize::from(artist.url.is_some());
        let width = MAC_BUTTON * count as f32;
        self.top_bar(ui, app, page, true, width, |me, ui, pill| {
            bar::plate(ui, pill);
            if let Some(url) = &artist.url {
                let share = bar::button(ui, bar::slot(pill, 0.0), Icon::Share, tr("Share"));
                if share.clicked() {
                    share_link(ui, url);
                }
            }
            let last = bar::slot(pill, count as f32 - 1.0);
            let more = bar::button(ui, last, Icon::Ellipsis, tr("More Options"));
            me.artist_menu(ui, &more, artist);
        });
    }

    /// The same on a phone, at the top of the page. `corner` is the right one.
    pub(super) fn artist_corner(
        &mut self,
        ui: &mut Ui,
        page: Page,
        artist: &ArtistPage,
        corner: Vec2,
    ) {
        let wide = if artist.url.is_some() {
            2.0 * BUTTON + spacing::SM
        } else {
            BUTTON
        };
        let row = rect(corner.x - wide, corner.y, wide, BUTTON);
        ui.row_in_rect("artist-corner", row, |ui| {
            ui.spacing = spacing::SM;
            let ink = artist.url.as_ref().map(|url| {
                let ink = navigation::group(ui, page, row);
                let share = navigation::button(ui, page, Icon::Share, tr("Share"), Some(ink));
                if share.clicked() {
                    share_link(ui, url);
                }
                ink
            });
            let more = navigation::button(ui, page, Icon::Ellipsis, tr("More Options"), ink);
            self.artist_menu(ui, &more, artist);
        });
    }

    /// The play button stays at its place with or without the star.
    pub(super) fn artist_buttons(
        &mut self,
        ui: &mut Ui,
        app: &App,
        page: Page,
        artist: &ArtistPage,
        play: Rect,
    ) {
        let side = play.width();
        let beside = if page.mac { 62.0 } else { 84.0 };
        let small = |x: f32| {
            let size = if page.mac { MAC_BUTTON } else { BUTTON };
            Rect::from_center_size(play.center() + vec2(x, 0.0), Vec2::splat(size))
        };
        let info = ui.row_in_rect("artist-info", small(-beside), |ui| {
            small_button(ui, page, tr("Info"))
        });
        let fill = artist.tint.map_or(page.ink, Color::hex);
        // Over a page in the colors of the artist, all the buttons take theirs.
        let ink = if page.mac { fill } else { page.ink };
        let height = info.rect.height() * 0.41;
        let size = vec2(INFO.width(height), height);
        INFO.draw(ui, info.rect.center() - size * 0.5, height, ink);
        if info.clicked() {
            self.send(Message::ArtistInfo(artist.name.clone()));
        }

        let mark = if fill.luma() > 0.5 {
            Color::black(0.85)
        } else {
            Color::WHITE
        };
        ui.row_in_rect("artist-play", play, |ui| {
            ui.add_enabled(!artist.top.is_empty(), |ui| {
                let play = ui.allocate_response(play.size(), Sense::Click);
                ui.ctx.focusable(play.id);
                ui.ctx.access_label(play.id, tr("Play"));
                if play.hovered {
                    ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
                }
                let hover = ui
                    .ctx
                    .animate_bool(play.id.with("hover"), play.hovered, Tuning::SNAP);
                let held = ui
                    .ctx
                    .animate_bool(play.id.with("held"), play.held, Tuning::PRESS);
                let disc = play.rect.expand(hover * 1.5 - held * 3.0);
                if page.mac {
                    let grown = disc.width() / side;
                    PLAY_DISC.draw_growing(ui, play.rect.min, side, fill, grown);
                } else {
                    ui.painter().fill(disc, Corner::Capsule, fill);
                    let icon = 0.44 * disc.width();
                    ui.painter()
                        .icon(play.rect.center(), icon, Icon::Play, mark);
                }
                ui.focus_ring(play.id, play.rect, Corner::Capsule);
                if play.clicked() {
                    if app.shuffle {
                        self.send(Message::ToggleShuffle);
                    }
                    self.send(Message::PlayTracks {
                        tracks: artist.top.clone(),
                        start: 0,
                    });
                }
            });
        });

        if let Some(favourite) = artist.favourite {
            let (name, icon) = favourite_action(favourite);
            let star = ui.row_in_rect("artist-star", small(beside), |ui| {
                small_button(ui, page, name)
            });
            let size = star.rect.width() * 0.48;
            ui.painter().icon(star.rect.center(), size, icon, ink);
            if star.clicked() {
                self.send(Message::ToggleFavouriteArtist(artist.name.clone()));
            }
        }
    }

    /// Tells that concerts are to come, and opens their list. `area` gives its
    /// middle and its height.
    pub(super) fn concerts_badge(&mut self, ui: &mut Ui, page: Page, url: &str, area: Rect) {
        let name = tr("Upcoming Concerts");
        let style = TextStyle::new(12.0).weight(Weight::Semibold);
        let words = ui.layout_text(name, &style);
        const TICKET: f32 = 11.5;
        let icon = TICKETS.width(TICKET);
        let width = 7.0 + icon + 4.0 + words.size.x + 10.0;
        let area = rect(area.min.x - width * 0.5, area.min.y, width, area.height());
        let badge = ui.interact(ui.make_id("artist-concerts"), area, Sense::Click);
        ui.ctx.focusable(badge.id);
        ui.ctx.access_label(badge.id, name);
        if badge.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
        }
        let hover = ui
            .ctx
            .animate_bool(badge.id.with("hover"), badge.hovered, Tuning::SNAP);
        let corner = Corner::Radius(7.0);
        ui.painter()
            .fill(area, corner, Color::black(0.32 + 0.12 * hover));
        ui.painter().stroke(area, corner, 1.0, page.ink.alpha(0.1));
        let middle = area.center().y;
        let at = vec2(area.min.x + 7.0, middle - TICKET * 0.5);
        TICKETS.draw(ui, at, TICKET, page.ink);
        let at = vec2(at.x + icon + 4.0, middle - words.size.y * 0.5);
        ui.painter().text(at, &words, page.ink);
        ui.focus_ring(badge.id, area, corner);
        if badge.clicked() {
            self.send(Message::OpenLink(url.to_string()));
        }
    }

    fn artist_menu(&mut self, ui: &mut Ui, target: &Response, artist: &ArtistPage) {
        let menu = target.id.with("ctx");
        let mut target = *target;
        target.secondary_clicked |= target.clicked;
        context_menu(ui.ctx, &target, 300.0, |ui| {
            let item = |ui: &mut Ui, label: &str, icon: Icon| {
                let clicked = ui.add(MenuItem::new(label).icon(icon)).clicked();
                if clicked {
                    ui.ctx.set_popup(menu, false);
                }
                clicked
            };
            ui.add_enabled(!artist.top.is_empty(), |ui| {
                if item(ui, tr("Play Shuffled"), Icon::Play) {
                    self.send(Message::PlayShuffled(artist.top.clone()));
                }
                if item(ui, tr("Play Next"), Icon::Forward) {
                    self.send(Message::Collection(CollectionMessage::QueueNext(
                        artist.top.clone(),
                    )));
                }
                if item(ui, tr("Add to Queue"), Icon::Layers) {
                    self.send(Message::QueueAdd(artist.top.clone()));
                }
            });
            if let Some(favourite) = artist.favourite {
                let (name, icon) = favourite_action(favourite);
                if item(ui, name, icon) {
                    self.send(Message::ToggleFavouriteArtist(artist.name.clone()));
                }
            }
            if let Some(url) = &artist.url {
                if item(ui, tr("Share"), Icon::Share) {
                    share_link(ui, url);
                }
            }
        });
    }
}

/// A round button beside the play button. In a large window it is a glass one
/// hardly sees, with a thin rim.
fn small_button(ui: &mut Ui, page: Page, name: &str) -> Response {
    if !page.mac {
        return round(ui, page, name);
    }
    let button = round_of(ui, page, name, MAC_BUTTON, 0.035);
    ui.painter()
        .stroke(button.rect, Corner::Capsule, 1.0, page.ink.alpha(0.1));
    button
}

fn favourite_action(favourite: bool) -> (&'static str, Icon) {
    if favourite {
        (tr("Remove from Favourites"), Icon::Star)
    } else {
        (tr("Add to Favourites"), Icon::StarOutline)
    }
}

fn share_link(ui: &mut Ui, url: &str) {
    ui.ctx.copy_text(url.to_string());
    ui.ctx.toast(Some(Icon::Check), tr("Link copied"));
}

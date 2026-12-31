//! The head of the page. In a large window it is the round portrait over its
//! own colors, or a picture as wide as the page for the artists who have one;
//! in a small one the portrait melts into the page, as on the iPhone. The
//! sizes were measured on the app of iOS 27 and on the web player.

use super::ground::ratio;
use super::*;
use crate::theme::SIDEBAR_WIDTH;

/// From the top of the window to the round portrait, and its size.
const PORTRAIT: (f32, f32) = (54.0, 190.0);
/// The room of the logo, which keeps its shape in it.
const LOGO: Vec2 = vec2(280.0, 94.0);
/// The height of a name in letters.
const LETTERS: f32 = 48.0;
/// Between the portrait, the concerts, the name and the buttons.
const UNDER_PORTRAIT: f32 = 17.0;
const UNDER_CONCERTS: f32 = 13.0;
const OVER_BUTTONS: f32 = 15.0;
const CONCERTS: f32 = 23.0;
const PLAY: f32 = 56.0;
/// Share of the melting portrait above the name, which covers its last part.
const NAME_AT: f32 = 0.78;
const MELTING_APART: f32 = 14.0;
const MELTING_PLAY: f32 = 72.0;

/// From the top of the window to the middle of the buttons over a wide picture.
/// Fits the three widths measured: 840, 1180 and 2298.
fn buttons_over(width: f32) -> f32 {
    (254.0 + 0.253 * width).clamp(420.0, 655.0)
}

impl GlassApp {
    pub(super) fn draw_artist_head(
        &mut self,
        ui: &mut Ui,
        app: &App,
        metrics: Metrics,
        artist: &ArtistPage,
    ) -> Page {
        let portrait = artist.portrait.as_ref();
        let (page, loaded) = self.page_colors(app, portrait);
        if metrics.sidebar {
            let paper = self.artist_paper(artist).unwrap_or(page.paper);
            let mac = true;
            return self.large_head(ui, app, Page { paper, mac, ..page }, artist);
        }
        let width = ui.available_width();
        let origin = ui.next_pos();
        let middle = origin.x + width * 0.5;
        let motion = artist.animated.then(|| format!("artists/{}", artist.id));
        let motion = motion.as_deref();
        let id = &artist.id;
        let tall = self.album_backdrop(
            ui, metrics, id, motion, portrait, loaded, page, middle, false,
        );
        self.page_back(ui, app, page, origin);
        let corner = vec2(origin.x + width, origin.y);
        self.artist_corner(ui, page, artist, corner);

        let name_at = origin.y - ABOVE + NAME_AT * tall;
        let area = rect(origin.x, name_at, width, LOGO.y);
        self.artist_name(ui, page, artist, area);
        let play = rect(
            middle - MELTING_PLAY * 0.5,
            area.max.y + MELTING_APART,
            MELTING_PLAY,
            MELTING_PLAY,
        );
        self.artist_buttons(ui, app, page, artist, play);
        ui.allocate(vec2(width, play.max.y - origin.y));
        ui.space(spacing::LG);
        page
    }

    fn large_head(&mut self, ui: &mut Ui, app: &App, page: Page, artist: &ArtistPage) -> Page {
        let width = ui.available_width();
        let origin = ui.next_pos();
        let middle = origin.x + width * 0.5;
        let top = origin.y - ABOVE;
        let name = match &artist.logo {
            Some(logo) => logo_size(logo, width).y,
            None => LETTERS,
        };
        let play = if let Some(wide) = &artist.wide {
            let room = ui.ctx.screen.width() - SIDEBAR_WIDTH;
            let buttons = buttons_over(room);
            let picture = rect(SIDEBAR_WIDTH, top, room, buttons + 112.0);
            self.wide_ground(ui, &artist.id, wide, picture);
            top + buttons - PLAY * 0.5
        } else {
            let (from, side) = PORTRAIT;
            let area = rect(middle - side * 0.5, top + from, side, side);
            self.round_portrait(ui, artist, area);
            let concerts = match artist.concerts {
                Some(_) => CONCERTS + UNDER_CONCERTS,
                None => 0.0,
            };
            area.max.y + UNDER_PORTRAIT + concerts + name + OVER_BUTTONS
        };
        let play = rect(middle - PLAY * 0.5, play, PLAY, PLAY);
        let name = rect(origin.x, play.min.y - OVER_BUTTONS - name, width, name);
        self.artist_name(ui, page, artist, name);
        if let Some(url) = &artist.concerts {
            let bottom = name.min.y - UNDER_CONCERTS;
            let badge = rect(middle, bottom - CONCERTS, 0.0, CONCERTS);
            self.concerts_badge(ui, page, url, badge);
        }
        self.artist_buttons(ui, app, page, artist, play);
        self.artist_bar(ui, app, page, artist);
        ui.allocate(vec2(width, play.max.y - origin.y));
        ui.space(36.0);
        page
    }

    /// The portrait in a circle, and its light over the whole window.
    fn round_portrait(&mut self, ui: &mut Ui, artist: &ArtistPage, area: Rect) {
        let image = self.large_artwork(artist.portrait.as_ref());
        let shown = appeared(ui, &artist.id, image.is_some());
        self.portrait_ground(ui, artist, shown);
        let area = area.shrink((1.0 - shown) * 12.0);
        ui.painter()
            .fill(area, Corner::Capsule, Color::white(0.08 * (1.0 - shown)));
        if let Some(image) = image {
            let uv = rect(0.0, 0.0, 1.0, 1.0);
            ui.painter()
                .image(area, Corner::Capsule, image, uv, Color::white(shown));
        }
        ui.painter()
            .stroke(area, Corner::Capsule, 1.0, Color::white(0.12 * shown));
    }

    /// The logo of the artist, or the name in letters for those without one.
    fn artist_name(&mut self, ui: &mut Ui, page: Page, artist: &ArtistPage, area: Rect) {
        let id = ui.make_id("artist-name");
        if let Some(node) = ui.access(id, Role::Label, area) {
            node.label(&artist.name);
        }
        let logo = artist.logo.as_ref();
        if let (Some(logo), Some(image)) = (logo, self.large_artwork(logo)) {
            let place = Rect::from_center_size(area.center(), logo_size(logo, area.width()));
            let there = ui.ctx.animate_bool(id.with("logo"), true, Tuning::SNAP);
            let uv = rect(0.0, 0.0, 1.0, 1.0);
            ui.painter()
                .image(place, 0.0, image, uv, Color::white(there));
            return;
        }
        let size = if area.width() < 560.0 { 36.0 } else { 40.0 };
        let name = widgets::fitted(&artist.name, area.width(), size);
        let layout = ui.layout_text(&name, &TextStyle::new(size).weight(Weight::Bold));
        let left = area.center().x - layout.size.x * 0.5;
        let at = vec2(left, area.max.y - layout.size.y);
        // A logo on its way leaves its place empty, unless it never comes.
        let waited = match logo {
            Some(_) => ui
                .ctx
                .animate_bool(id.with("late"), true, Tuning::new(6.0, 1.0)),
            None => 1.0,
        };
        let ink = page.ink.alpha(((waited - 0.7) / 0.3).clamp(0.0, 1.0));
        ui.painter().text(at, &layout, ink);
    }
}

/// The logo keeps its shape in the room it has.
fn logo_size(logo: &am_core::Artwork, room: f32) -> Vec2 {
    let shape = ratio(logo);
    let width = LOGO.x.min(LOGO.y * shape).min(room);
    vec2(width, width / shape)
}

/// From 0 to 1 once the picture of the page of `id` has arrived.
pub(super) fn appeared(ui: &mut Ui, id: &str, arrived: bool) -> f32 {
    let id = Id::new(("artist-page", id));
    let shown = ui.ctx.animate_bool(id, arrived, Tuning::new(0.5, 1.0));
    shown.clamp(0.0, 1.0)
}

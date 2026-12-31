//! The rows of releases, videos and artists, which scroll sideways or unfold.

use super::*;

/// What is left free on the right, so that the next card shows.
const PEEK: f32 = 16.0;
/// Two lines of title and one under it, or one and two.
const WORDS: f32 = 56.0;
const TITLE: f32 = 12.5;

/// One row of the page: the top songs are the first.
pub(super) struct Row<'a> {
    pub artist: &'a str,
    pub index: usize,
    /// How many cards show at once, and how many there are.
    pub columns: usize,
    pub count: usize,
}

/// How many covers a page shows: four in windows of about 1090 points, five at
/// 1433 as on a Mac, and never more than the six of the web player.
fn covers(room: f32) -> usize {
    (4 + ((room - 688.0).max(0.0) / 340.0) as usize).min(6)
}

/// `text` over this many lines at most, and the rest cut.
pub(super) fn few_lines(
    ui: &mut Ui,
    text: &str,
    width: f32,
    lines: f32,
    style: TextStyle,
) -> std::rc::Rc<rust_glass::text::TextLayout> {
    let text = widgets::fitted(text, width * (lines - 0.1 * (lines - 1.0)), style.size);
    ui.layout_text(&text, &style.wrap(width))
}

/// The title of a row. With `more` a mark tells that the row unfolds, and
/// whether it is; returns whether it was clicked.
pub(super) fn artist_heading(ui: &mut Ui, page: Page, name: &str, more: Option<bool>) -> bool {
    let row = ui.allocate(vec2(ui.available_width(), 24.0));
    let size = if page.mac { 15.0 } else { 17.0 };
    let style = TextStyle::new(size).weight(Weight::Semibold);
    let title = ui.layout_text(name, &style.truncate(row.width() - 22.0));
    let middle = row.min.y + 10.0;
    let at = vec2(row.min.x, middle - title.size.y * 0.5);
    ui.painter().text(at, &title, page.ink);
    let area = rect(at.x, at.y, title.size.x + 22.0, title.size.y);
    let id = ui.make_id(("artist-heading", name));
    let Some(open) = more else {
        if let Some(node) = ui.access(id, Role::Label, area) {
            node.label(name);
        }
        return false;
    };
    let response = ui.interact(id, area, Sense::Click);
    ui.ctx.focusable(id);
    ui.ctx.access_label(id, name);
    ui.focus_ring(id, area, Corner::Radius(4.0));
    if response.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    // It points to the right, and down once the row is unfolded.
    let turn = ui.ctx.animate_bool(id.with("open"), open, Tuning::SNAP);
    let (sin, cos) = (turn * std::f32::consts::FRAC_PI_2).sin_cos();
    let center = vec2(area.max.x - 10.0, middle + 1.0);
    let point = |x: f32, y: f32| center + vec2(x * cos - y * sin, x * sin + y * cos);
    for end in [-5.0, 5.0] {
        let (tip, end) = (point(2.5, 0.0), point(-2.5, end));
        ui.painter().line(tip, end, 1.8, soft(page));
    }
    response.clicked
}

impl GlassApp {
    /// A heading and its cards: side by side out of the edge of the page, or
    /// all of them under each other once unfolded.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn artist_row(
        &mut self,
        ui: &mut Ui,
        app: &App,
        page: Page,
        title: &str,
        row: &Row<'_>,
        card: Vec2,
        mut draw: impl FnMut(&mut Self, &mut Ui, usize),
    ) {
        let key = (row.artist.to_string(), row.index);
        let open = app.artists.unfolded.contains(&key);
        let more = (row.count > row.columns).then_some(open);
        // Each artist has its own place in the row.
        let strip = Id::new(&key).0 as usize;
        if artist_heading(ui, page, title, more) {
            self.send(Message::UnfoldArtistRow(key.0, key.1));
        }
        ui.space(if row.index == 0 { 0.0 } else { 14.0 });
        if !open {
            self.strip(ui, strip, row.count, card, draw);
            return;
        }
        let width = ui.available_width();
        for first in (0..row.count).step_by(row.columns) {
            let line = ui.allocate(vec2(width, card.y));
            if !line.intersects(&ui.clip) {
                continue;
            }
            for index in first..(first + row.columns).min(row.count) {
                let x = line.min.x + (index - first) as f32 * (card.x + GAP);
                let area = rect(x, line.min.y, card.x, card.y);
                ui.in_rect(("unfolded", index), area, |ui| draw(self, ui, index));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_artist_shelf(
        &mut self,
        ui: &mut Ui,
        app: &App,
        metrics: Metrics,
        page: Page,
        artist: &ArtistPage,
        index: usize,
        shelf: &ArtistShelf,
    ) {
        ui.space(if index == 1 { 45.0 } else { 38.0 });
        let room = ui.available_width() - PEEK;
        let columns = match (shelf.shape, metrics.compact) {
            (CardShape::Cover, false) => covers(room),
            (CardShape::Video | CardShape::Noted, false) => covers(room) - 1,
            (CardShape::Circle, false) => covers(room) + 1,
            (CardShape::Video, true) => (room / 260.0) as usize,
            (_, true) => (room / super::super::phone::CARD) as usize,
        }
        .max(1);
        let width = (room + GAP) / columns as f32 - GAP;
        let (picture, words) = match shelf.shape {
            CardShape::Cover | CardShape::Noted => (width, WORDS),
            CardShape::Video => (width * 9.0 / 16.0, WORDS),
            CardShape::Circle => (width, 30.0),
        };
        let row = Row {
            artist: &artist.name,
            index,
            columns,
            count: shelf.cards.len(),
        };
        let title = crate::lang::known(shelf.title.clone());
        let size = vec2(width, picture + words);
        self.artist_row(ui, app, page, &title, &row, size, |me, ui, index| {
            me.draw_artist_card(ui, page, &shelf.cards[index], shelf.shape, size, picture);
        });
    }

    fn draw_artist_card(
        &mut self,
        ui: &mut Ui,
        page: Page,
        card: &ArtistCard,
        shape: CardShape,
        size: Vec2,
        picture: f32,
    ) {
        let response = ui.allocate_response(size, Sense::Click);
        ui.ctx.focusable(response.id);
        ui.ctx.access_label(response.id, &card.title);
        let min = response.rect.min;
        let area = rect(min.x, min.y, size.x, picture);
        let round = shape == CardShape::Circle;
        let corner = if round {
            Corner::Capsule
        } else {
            Corner::Radius(rounded::COVER)
        };
        self.artist_picture(ui, card, area, corner, &response);
        let top = area.max.y + 7.0;
        if round {
            let title = widgets::fitted(&card.title, size.x, TITLE);
            let layout = ui.layout_text(&title, &TextStyle::new(TITLE));
            let at = vec2(area.center().x - layout.size.x * 0.5, top);
            ui.painter().text(at, &layout, page.ink);
        } else {
            let badge = if card.explicit { 20.0 } else { 0.0 };
            let title = few_lines(ui, &card.title, size.x - badge, 2.0, TextStyle::new(TITLE));
            ui.painter().text(vec2(min.x, top), &title, page.ink);
            if card.explicit {
                let at = vec2(area.max.x - 12.0, top + 2.5);
                crate::glyphs::EXPLICIT.draw(ui, at, 10.0, soft(page));
            }
            let below = few_lines(ui, &card.subtitle, size.x, 2.0, TextStyle::new(12.0));
            let at = vec2(min.x, top + title.size.y);
            ui.painter().text(at, &below, soft(page));
        }
        if response.clicked() {
            self.send(open(&card.link));
        }
    }

    /// The cover, still or portrait of `card`, which lights up under the
    /// pointer.
    pub(super) fn artist_picture(
        &mut self,
        ui: &mut Ui,
        card: &ArtistCard,
        area: Rect,
        corner: Corner,
        response: &Response,
    ) {
        if response.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
        }
        let image = self.listed_artwork(card.artwork.as_ref());
        self.request_card_artwork(area.intersects(&ui.clip), card.artwork.as_ref());
        let shown = ui
            .ctx
            .animate_bool(response.id.with("arrived"), image.is_some(), Tuning::SNAP);
        ui.painter().fill(area, corner, colors::grouped(true));
        if let Some(image) = image {
            let uv = rect(0.0, 0.0, 1.0, 1.0);
            let color = Color::white(shown.clamp(0.0, 1.0));
            ui.painter().image(area, corner, image, uv, color);
        }
        let hover = ui
            .ctx
            .animate_bool(response.id.with("hover"), response.hovered, Tuning::SNAP);
        if hover > 0.01 {
            ui.painter().fill(area, corner, Color::white(hover * 0.08));
        }
        ui.focus_ring(response.id, area, corner);
    }
}

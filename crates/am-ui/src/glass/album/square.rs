//! The head of an album or a playlist on a Mac: the cover beside the title, with
//! the sizes measured on Music for macOS 27.2.
use super::*;
use crate::theme::rounded;

const SIDE: f32 = 269.5;
/// From the top of the window to the cover.
const TOP: f32 = 52.5;
const GAP: f32 = 32.0;
const TITLE: f32 = 26.0;
/// From the end of the description to the buttons, and its size and lines.
const NOTES: (f32, f32, usize) = (22.0, 13.0, 3);
/// Every button of the row: shuffle, play, add and download.
const ACTIONS: f32 = MAC_PLAY + 3.0 * (MAC_BUTTON + MAC_GAP);
pub(super) const MIN_WIDTH: f32 = SIDE + GAP + ACTIONS;

impl GlassApp {
    pub(super) fn square_head(
        &mut self,
        ui: &mut Ui,
        app: &App,
        head: &Head<'_>,
        page: Page,
        loaded: bool,
    ) {
        let origin = ui.next_pos();
        let screen = ui.ctx.screen;
        let width = ui.available_width();
        let cover = rect(origin.x, origin.y - ABOVE + TOP, SIDE, SIDE);
        // The color of the page runs under the sidebar and tints it.
        let shown = ui
            .ctx
            .animate_bool(
                Id::new(("album-page", head.id)),
                loaded,
                Tuning::new(0.5, 1.0),
            )
            .clamp(0.0, 1.0);
        let whole = screen.expand(crate::theme::BEYOND);
        ui.ctx
            .background()
            .fill(whole, 0.0, page.paper.alpha(shown));
        self.page_bar(ui, app, head, page);
        if cover.intersects(&ui.clip) {
            let image = head
                .motion
                .as_deref()
                .and_then(|key| self.motion_cover(ui.ctx, key, SIDE))
                .or_else(|| self.large_artwork(app.page_artwork()));
            ui.painter().shadow(
                cover.translate(vec2(0.0, 6.0)).shrink(2.0),
                rounded::COVER,
                16.0,
                Color::black(0.22),
            );
            let opacity = ui.opacity;
            if loaded && image.is_some() {
                ui.opacity *= shown;
            }
            widgets::cover(ui, cover, image, rounded::COVER, page.dark());
            ui.opacity = opacity;
            // A dark cover would melt into a dark page.
            if page.dark() {
                let corner = Corner::Radius(rounded::COVER);
                ui.painter().stroke(cover, corner, 1.0, Color::white(0.1));
            }
        }
        let end = if head.title.is_empty() {
            cover.max.y
        } else {
            let left = cover.max.x + GAP;
            let room = rect(left, cover.min.y, width - SIDE - GAP, SIDE);
            self.square_words(ui, app, head, page, room)
        };
        ui.allocate(vec2(width, end - origin.y));
        ui.space(19.5);
    }

    /// The buttons end with the cover, the description stands over them and the
    /// titles in the middle of what is left. Returns where the buttons end.
    fn square_words(
        &mut self,
        ui: &mut Ui,
        app: &App,
        head: &Head<'_>,
        page: Page,
        room: Rect,
    ) -> f32 {
        let anchor = Anchor::Leading(room.min.x);
        let coming = head.release.and_then(Coming::of);
        if let Some(when) = &coming {
            countdown(ui, page, room.min, room.width(), when.seconds);
        }
        let style = TextStyle::new(TITLE).weight(Weight::Bold);
        let title = ui.layout_text(head.title, &style.wrap(room.width()));
        let named = !head.subtitle.is_empty() && head.subtitle != tr("Playlist");
        let one = ui.layout_text("A", &TextStyle::new(TITLE)).size.y;
        let artist = if named { one } else { 0.0 };
        let badge = if coming.is_some() { 30.0 } else { 0.0 };
        // Under the name of a playlist there is nothing on a Mac.
        let playlist = matches!(app.screen, crate::Screen::Playlist(_));
        let facts = if playlist { &[][..] } else { &head.facts };
        let facts_height = if facts.is_empty() { 0.0 } else { 20.0 };
        let block = badge + title.size.y + artist + facts_height;

        let notes = head.about.as_deref().filter(|text| !text.is_empty());
        let (space, size, most) = NOTES;
        let notes_height = notes.map_or(0.0, |text| {
            let (full, line) = measured(ui, text, size, room.width());
            full.min(line * most as f32)
        });
        let below = if notes.is_some() {
            notes_height + space
        } else {
            0.0
        };
        let free = SIDE - MAC_BUTTON - below;
        let mut y = room.min.y + ((free - block) * 0.5).max(0.0);
        if let Some(when) = &coming {
            release_badge(ui, page, anchor, y, &when.label);
            y += badge;
        }
        ui.painter().text(vec2(room.min.x, y), &title, page.ink);
        if named && head.tracks.iter().any(|track| track.info.explicit) {
            let at = vec2(title.size.x + 8.0, title.size.y * 0.5 - 7.0);
            if at.x + 14.0 < room.width() {
                glyphs::EXPLICIT.draw(ui, vec2(room.min.x, y) + at, 14.0, page.soft());
            }
        }
        y += title.size.y;
        if named {
            let name = widgets::fitted(head.subtitle, room.width(), TITLE);
            self.album_artist(ui, head.artist, page, anchor, y, &name);
            y += artist;
        }
        y += 4.0;
        if !facts.is_empty() {
            y += draw_facts(ui, page, anchor, y, facts);
        }
        // Long titles push the buttons and the songs down together.
        let buttons = (y + 8.0 + below).max(room.max.y - MAC_BUTTON);
        if let Some(text) = notes {
            let top = buttons - below;
            let area = rect(room.min.x, top, room.width(), notes_height);
            ui.in_rect("notes", area, |ui| {
                square_notes(ui, page, head, text, size, most);
            });
        }
        self.album_buttons(ui, app, page, anchor, buttons, head);
        buttons + MAC_BUTTON
    }
}

/// The first lines of the description; the whole of it opens over the page.
fn square_notes(ui: &mut Ui, page: Page, head: &Head<'_>, text: &str, size: f32, most: usize) {
    let id = Id::new(("album-notes", head.id));
    if clamped(ui, page, text, size, most) {
        ui.ctx.set(id, true);
    }
    let mut open: bool = ui.ctx.get(id);
    if !open {
        return;
    }
    modal(ui.ctx, id.with("card"), &mut open, 480.0, |ui| {
        ui.styled_text(
            head.title,
            TextStyle::new(17.0).weight(Weight::Bold),
            ui.surface.text_color(),
        );
        ui.space(spacing::SM);
        let height = (ui.ctx.screen.height() * 0.5).min(360.0);
        ScrollArea::new()
            .id("whole-notes")
            .max_height(height)
            .show(ui, |ui| {
                let width = ui.available_width();
                let layout = ui.layout_text(text, &TextStyle::new(13.0).wrap(width));
                let area = ui.allocate(layout.size);
                let ink = ui.surface.text_color();
                ui.painter().text(area.min, &layout, ink);
            });
    });
    ui.ctx.set(id, open);
}

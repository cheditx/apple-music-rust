//! Narrow windows, laid out like Music on an iPhone: five tabs, rows of covers
//! that scroll sideways and a library made of a list of pages.

use am_config::WindowButtons;
use rust_glass::accessibility::Action;
use rust_glass::input::Key;
use rust_glass::prelude::*;
use rust_glass::widgets::tab_bar::TabBar;

use super::GlassApp;
use crate::chrome::TITLE_BAR;
use crate::lang::tr;
use crate::theme::{colors, spacing, Metrics};
use crate::{widgets, App, Message, Screen};

pub(super) const TABS: [(Icon, &str, Screen); 5] = [
    (Icon::Home, "Home", Screen::Home),
    (Icon::Grid, "New", Screen::Browse),
    (Icon::Radio, "Radio", Screen::Radio),
    (Icon::MusicLibrary, "Library", Screen::Library),
    (Icon::Search, "Search", Screen::Search),
];

/// The pages behind the Library tab.
const LIBRARY: [(Icon, &str, Screen); 11] = [
    (Icon::Layers, "Queue", Screen::Queue),
    (Icon::Folder, "Playlists", Screen::Playlists),
    (Icon::User, "Artists", Screen::Artists),
    (Icon::Grid, "Albums", Screen::Albums),
    (Icon::Music, "Songs", Screen::Songs),
    (Icon::Heart, "Favourites", Screen::Favourites),
    (Icon::Download, "Downloaded", Screen::Downloaded),
    (Icon::Flash, "My Stations", Screen::Stations),
    (Icon::Eye, "History", Screen::History),
    (Icon::Calendar, "Recently Added", Screen::RecentlyAdded),
    (Icon::Window, "Local Songs", Screen::LocalSongs),
];

pub(super) const CARD: f32 = 156.0;
const ROW: f32 = 50.0;
const AVATAR: f32 = 36.0;
const BACK: f32 = 32.0;

/// The tab a page belongs to. The others keep the tab they were opened from.
pub(super) fn tab_of(screen: &Screen) -> Option<usize> {
    if matches!(screen, Screen::SmartPlaylist(_)) {
        return Some(3);
    }
    TABS.iter()
        .position(|(_, _, page)| page == screen)
        .or_else(|| {
            LIBRARY
                .iter()
                .any(|(_, _, page)| page == screen)
                .then_some(3)
        })
}

/// Pages one gets into from another page, without a way back of their own.
fn needs_back(app: &App) -> bool {
    match &app.screen {
        Screen::Settings => app.preferences.page.is_none(),
        Screen::Album(_)
        | Screen::Playlist(_)
        | Screen::DownloadedGroup(_)
        | Screen::Artist(_)
        | Screen::Diagnostics => false,
        screen => !TABS.iter().any(|(_, _, page)| page == screen),
    }
}

/// Where the arrow back goes in the strip of the title, clear of the window
/// buttons.
fn back_area(buttons: WindowButtons) -> Rect {
    let left = match buttons {
        WindowButtons::Mac => 88.0,
        WindowButtons::Windows | WindowButtons::System => 12.0,
    };
    rect(left, (TITLE_BAR - BACK) * 0.5, BACK, BACK)
}

/// The end of the strip taken by the arrow back, where the window isn't dragged.
pub(super) fn back_inset(app: &App, metrics: Metrics, buttons: WindowButtons) -> f32 {
    if metrics.compact && needs_back(app) {
        back_area(buttons).max.x + 4.0
    } else {
        0.0
    }
}

impl GlassApp {
    pub(super) fn draw_compact_tabs(&mut self, ctx: &mut Context, metrics: Metrics) {
        let mut selected = self.nav_index;
        let center = vec2(ctx.screen.center().x, metrics.tab_y + 33.0);
        let items = TABS.map(|(icon, name, _)| (icon, tr(name)));
        let bar = TabBar::new(&mut selected, &items).max_width(metrics.player_width);
        let id = Id::new("liquid-tabs");
        let changed = bar.show_at(ctx, id, center);
        // Another tap on the open tab goes back to its first page.
        let tapped = ctx.is_active(id)
            && ctx.input.released
            && ctx
                .input
                .pointer
                .is_some_and(|p| (p - ctx.input.press_origin).length() < 6.0);
        let asked = ctx.access_requested(id.with(("tab", selected)), &Action::Click)
            || (ctx.shows_focus(id)
                && (ctx.input.take_key(Key::Enter) || ctx.input.take_key(Key::Space)));
        if changed || tapped || asked {
            self.nav_index = selected;
            self.send(Message::Navigate(TABS[selected].2.clone()));
            ctx.request_relayout();
        }
    }

    /// The arrow back beside the window buttons.
    pub(super) fn draw_compact_back(&mut self, ctx: &mut Context, app: &App) {
        if !needs_back(app) {
            return;
        }
        let area = back_area(self.window_buttons);
        let dark = app.dark || app.screen == Screen::Lyrics;
        region(ctx, "compact-back", area, |ui| {
            let id = ui.make_id("back");
            let response = ui.interact(id, area, Sense::Click);
            ui.ctx.focusable(id);
            ui.ctx.access_label(id, tr("Back"));
            let ink = colors::label(dark);
            let fill = ink.alpha(if response.hovered { 0.16 } else { 0.08 });
            ui.painter().fill(area, Corner::Capsule, fill);
            ui.painter()
                .icon(area.center(), 17.0, Icon::ChevronLeft, ink);
            ui.focus_ring(id, area, Corner::Capsule);
            if response.clicked {
                self.send(if app.history.is_empty() {
                    Message::Navigate(Screen::Library)
                } else {
                    Message::Back
                });
            }
        });
    }

    /// The picture of the account at the end of the title of a tab.
    pub(super) fn compact_account(&mut self, ui: &mut Ui, app: &App) {
        if !TABS.iter().any(|(_, _, page)| *page == app.screen) {
            return;
        }
        let at = ui.next_pos();
        let left = at.x + ui.available_width() - AVATAR;
        let area = rect(left, at.y + 3.0, AVATAR, AVATAR);
        let id = ui.make_id("compact-account");
        let response = ui.interact(id, area, Sense::Click);
        ui.ctx.focusable(id);
        ui.ctx.access_label(id, tr("Account"));
        let avatar = app.avatar();
        self.request_visible_artwork(area.intersects(&ui.clip), avatar);
        let ink = colors::label(app.dark);
        match self.listed_artwork(avatar) {
            Some(image) => widgets::cover(ui, area, Some(image), AVATAR * 0.5, app.dark),
            None => {
                ui.painter().fill(area, Corner::Capsule, ink.alpha(0.1));
                ui.painter().icon(area.center(), 19.0, Icon::User, ink);
            }
        }
        if response.hovered {
            ui.painter().fill(area, Corner::Capsule, ink.alpha(0.1));
        }
        ui.focus_ring(id, area, Corner::Capsule);
        if response.clicked {
            self.send(Message::Navigate(Screen::Account));
        }
    }

    /// The Library tab: a list of pages, then the last albums.
    pub(super) fn draw_compact_library(&mut self, ui: &mut Ui, app: &App, metrics: Metrics) {
        widgets::page_title(ui, tr("Library"), None, app.dark);
        let (ink, soft) = (colors::label(app.dark), colors::secondary(app.dark));
        let tint = crate::song_tone::accent(colors::SYSTEM_BLUE);
        let width = ui.available_width();
        let list = ui.allocate(vec2(width, ROW * LIBRARY.len() as f32));
        for (index, (icon, name, screen)) in LIBRARY.iter().enumerate() {
            let row = rect(list.min.x, list.min.y + index as f32 * ROW, width, ROW);
            let id = ui.make_id(("library-row", index));
            let response = ui.interact(id, row, Sense::Click);
            ui.ctx.focusable(id);
            ui.ctx.access_label(id, tr(name));
            if response.hovered {
                let wash = row.expand2(vec2(8.0, 0.0));
                ui.painter()
                    .fill(wash, Corner::Radius(12.0), ink.alpha(0.06));
            }
            let middle = row.center().y;
            ui.painter()
                .icon(vec2(row.min.x + 14.0, middle), 22.0, *icon, tint);
            let style = TextStyle::new(18.0).truncate(width - 72.0);
            let label = ui.layout_text(tr(name), &style);
            let at = vec2(row.min.x + 42.0, middle - label.size.y * 0.5);
            ui.painter().text(at, &label, ink);
            let end = vec2(row.max.x - 8.0, middle);
            ui.painter().icon(end, 14.0, Icon::ChevronRight, soft);
            let line = rect(row.min.x + 42.0, row.max.y - 1.0, width - 42.0, 1.0);
            ui.painter().fill(line, Corner::Radius(0.0), ink.alpha(0.1));
            ui.focus_ring(id, row, Corner::Radius(12.0));
            if response.clicked {
                self.send(Message::Navigate(screen.clone()));
            }
        }
        ui.space(spacing::XXL);
        if !app.library.albums.is_empty() {
            widgets::section_title(ui, tr("Albums"), app.dark);
            self.draw_albums(ui, &app.library.albums, 12, metrics);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_of_the_library_belongs_to_its_tab() {
        assert_eq!(tab_of(&Screen::Home), Some(0));
        assert_eq!(tab_of(&Screen::Search), Some(4));
        for (_, _, page) in &LIBRARY {
            assert_eq!(tab_of(page), Some(3), "{page:?}");
        }
        assert_eq!(tab_of(&Screen::Settings), None);
    }

    #[test]
    fn the_arrow_back_stays_clear_of_the_window_buttons() {
        assert!(back_area(WindowButtons::Mac).min.x >= 84.0);
        for buttons in [WindowButtons::Mac, WindowButtons::Windows] {
            assert!(back_area(buttons).max.y <= TITLE_BAR);
        }
    }

    /// Every tab stays inside the window, and a tap opens its page even when the
    /// tab is the open one already.
    #[tokio::test]
    async fn the_tabs_fit_and_each_one_opens_its_page() {
        let mut app =
            crate::glass::preview_tests::preview_app(crate::glass::preview_tests::services().await);
        let (input, mut messages) = tokio::sync::mpsc::unbounded_channel();
        app.input = input;
        let mut ctx = Context::new();
        ctx.set_accessibility(true);
        let mut time = 0.0;
        for width in [320.0, 360.0, 390.0, 430.0, 500.0, 899.0] {
            let metrics = Metrics::new(width, 844.0);
            let mut frame = |ctx: &mut Context, events: &[rust_glass::input::Event]| {
                time += 1.0 / 60.0;
                ctx.begin_frame(vec2(width, 844.0), 1.0, time, events);
                app.draw_compact_tabs(ctx, metrics);
                ctx.end_frame();
            };
            frame(&mut ctx, &[]);
            let tabs = ctx.access_nodes().to_vec();
            assert_eq!(tabs.len(), TABS.len());
            for (index, tab) in tabs.iter().enumerate().rev() {
                use rust_glass::input::Event;
                assert_eq!(tab.label, tr(TABS[index].1));
                assert!(tab.rect.min.x >= 0.0 && tab.rect.max.x <= width);
                for _ in 0..2 {
                    frame(&mut ctx, &[Event::PointerMoved(tab.rect.center())]);
                    frame(&mut ctx, &[Event::PointerDown]);
                    frame(&mut ctx, &[Event::PointerUp]);
                    let sent = messages.try_recv();
                    assert!(matches!(sent, Ok(Message::Navigate(page)) if page == TABS[index].2));
                }
            }
        }
    }
}

//! The fixed frame of the window: grey sidebar, separator and window buttons.

use crate::lang::tr;
use rust_glass::prelude::*;
use std::collections::{BTreeSet, HashSet};

use super::{traffic_lights, GlassApp, PlaylistDeletion};
use crate::chrome::TITLE_BAR;
use crate::theme::{self, colors, SIDEBAR_WIDTH};
use crate::widgets;
use crate::{App, Message, Screen, SidebarSection};
use am_config::{Corners, WindowButtons};
use rust_glass::accessibility::Role;
use rust_glass::input::Key;
#[cfg(target_os = "linux")]
use rust_glass::winit::window::ResizeDirection;

// Measured on Music for macOS 27.2.
const ROW: f32 = 32.0;
const HEADER: f32 = 32.0;
const FOOTER: f32 = 58.0;
const INSET: f32 = 10.0;
/// Where the first row starts, under the window buttons.
const TOP: f32 = 54.0;
/// From the edge of a row to the middle of its icon, and to its words.
const ICON: f32 = 27.5;
const WORDS: f32 = 45.5;
/// How far each level of folders moves its rows to the right.
const INDENT: f32 = 14.0;
/// Deeper folders are drawn in line with this level, so names stay readable.
const DEEPEST: usize = 4;

enum Entry<'a> {
    Header(SidebarSection, f32),
    /// What is pinned, shown or hidden.
    Pins(bool),
    Item {
        icon: Icon,
        label: String,
        screen: Screen,
        artwork: Option<&'a am_core::Artwork>,
        /// How many folders it is inside.
        depth: usize,
    },
    /// A playlist folder, which shows or hides what it has inside.
    Folder {
        id: String,
        label: String,
        open: bool,
        depth: usize,
    },
}

impl<'a> Entry<'a> {
    fn item(icon: Icon, label: &str, screen: Screen) -> Self {
        Self::Item {
            icon,
            label: label.to_string(),
            screen,
            artwork: None,
            depth: 0,
        }
    }

    fn cover(mut self, artwork: Option<&'a am_core::Artwork>) -> Self {
        if let Self::Item { artwork: slot, .. } = &mut self {
            *slot = artwork;
        }
        self
    }

    fn inside(mut self, folders: usize) -> Self {
        if let Self::Item { depth, .. } = &mut self {
            *depth = folders;
        }
        self
    }

    fn height(&self) -> f32 {
        match self {
            Self::Header(..) => HEADER,
            Self::Item { .. } | Self::Folder { .. } | Self::Pins(_) => ROW,
        }
    }
}

/// The pages that can be left out of the sidebar, as they are saved and named.
/// Account and Settings stay: the way back is there.
pub(super) const HIDEABLE: [(&str, &str, Screen); 15] = [
    ("home", "Home", Screen::Home),
    ("new", "New", Screen::Browse),
    ("radio", "Radio", Screen::Radio),
    ("search", "Search", Screen::Search),
    ("recently-added", "Recently Added", Screen::RecentlyAdded),
    ("favourites", "Favourites", Screen::Favourites),
    ("history", "History", Screen::History),
    ("albums", "Albums", Screen::Albums),
    ("artists", "Artists", Screen::Artists),
    ("songs", "Songs", Screen::Songs),
    ("local-songs", "Local Songs", Screen::LocalSongs),
    ("downloaded", "Downloaded", Screen::Downloaded),
    ("add-song", "Add Song", Screen::ImportTrack),
    ("my-stations", "My Stations", Screen::Stations),
    ("create-playlist", "Create Playlist", Screen::NewPlaylist),
];

/// The name of the listener, hidden with the pages when only the photo stays.
pub(super) const ACCOUNT_NAME: &str = "account-name";

/// Leaves out the hidden pages, and the names left with nothing under them.
/// The playlists keep theirs: their rows are added by the account.
fn without_hidden<'a>(mut entries: Vec<Entry<'a>>, hidden: &BTreeSet<String>) -> Vec<Entry<'a>> {
    if hidden.is_empty() {
        return entries;
    }
    let gone = |screen: &Screen| {
        HIDEABLE
            .iter()
            .any(|(key, _, page)| page == screen && hidden.contains(*key))
    };
    entries.retain(|entry| !matches!(entry, Entry::Item { screen, .. } if gone(screen)));
    let mut index = 0;
    while index < entries.len() {
        let empty = matches!(entries[index], Entry::Header(section, _)
            if section != SidebarSection::Playlists)
            && matches!(entries.get(index + 1), None | Some(Entry::Header(..)));
        if empty {
            entries.remove(index);
        } else {
            index += 1;
        }
    }
    entries
}

/// Reveal rows from the top. Scroll extent, highlight, painting and hit
/// testing all use these heights, including the last partly visible row.
fn layout<'a>(entries: &'a [Entry<'a>]) -> impl Iterator<Item = (&'a Entry<'a>, f32)> {
    entries
        .chunk_by(|_, next| !matches!(next, Entry::Header(..)))
        .flat_map(|group| {
            let mut remaining = match group[0] {
                Entry::Header(_, fraction) => HEADER + ROW * (group.len() - 1) as f32 * fraction,
                _ => ROW * group.len() as f32,
            };
            group.iter().map(move |entry| {
                let height = remaining.min(entry.height());
                remaining -= height;
                (entry, height)
            })
        })
}

fn selected(app: &App, screen: &Screen) -> bool {
    match screen {
        Screen::Playlist(id) => app.showing_playlist(id),
        _ => *screen == app.screen,
    }
}

/// The row to light: the page on screen or, when it has no row of its own, the
/// one it was opened from. A pinned playlist is also in its folder: the first
/// row wins.
fn lit(app: &App, entries: &[Entry<'_>]) -> Option<usize> {
    let find = |wanted: &dyn Fn(&Screen) -> bool| {
        entries
            .iter()
            .position(|entry| matches!(entry, Entry::Item { screen, .. } if wanted(screen)))
    };
    find(&|screen| selected(app, screen)).or_else(|| {
        let inside = matches!(
            app.screen,
            Screen::Album(_) | Screen::Playlist(_) | Screen::Artist(_) | Screen::DownloadedGroup(_)
        );
        let opened = |page: &Screen| find(&|screen| screen == page);
        app.history.iter().rev().filter(|_| inside).find_map(opened)
    })
}

fn entries<'a>(ctx: &mut Context, app: &'a App, open: &HashSet<String>) -> Vec<Entry<'a>> {
    let mut header = |section| {
        let expanded = !app.collapsed_sections.contains(&section);
        let fraction = if ctx.theme.reduce_motion {
            f32::from(expanded)
        } else {
            ctx.animate_bool(Id::new(("sidebar-reveal", section)), expanded, Tuning::SNAP)
        };
        Entry::Header(section, fraction)
    };
    let mut entries = vec![
        Entry::item(Icon::Search, tr("Search"), Screen::Search),
        Entry::item(Icon::Home, tr("Home"), Screen::Home),
        Entry::item(Icon::Grid, tr("New"), Screen::Browse),
        Entry::item(Icon::Radio, tr("Radio"), Screen::Radio),
        header(SidebarSection::Library),
    ];
    let pins = pins(app);
    if !pins.is_empty() {
        let shown = !app.collapsed_sections.contains(&SidebarSection::Pins);
        entries.push(Entry::Pins(shown));
        entries.extend(pins.into_iter().filter(|_| shown));
    }
    entries.extend([
        Entry::item(Icon::Calendar, tr("Recently Added"), Screen::RecentlyAdded),
        Entry::item(Icon::User, tr("Artists"), Screen::Artists),
        Entry::item(Icon::Layers, tr("Albums"), Screen::Albums),
        Entry::item(Icon::Music, tr("Songs"), Screen::Songs),
        Entry::item(Icon::Heart, tr("Favourites"), Screen::Favourites),
        Entry::item(Icon::Eye, tr("History"), Screen::History),
        Entry::item(Icon::Window, tr("Local Songs"), Screen::LocalSongs),
        header(SidebarSection::Downloads),
        Entry::item(Icon::Download, tr("Downloaded"), Screen::Downloaded),
        Entry::item(Icon::Plus, tr("Add Song"), Screen::ImportTrack),
        header(SidebarSection::Stations),
        Entry::item(Icon::Flash, tr("My Stations"), Screen::Stations),
        header(SidebarSection::Playlists),
    ]);
    // A closed section needn't sort playlists, walk folders or request covers.
    if matches!(entries.last(), Some(Entry::Header(_, 0.0))) {
        return entries;
    }
    entries.extend([
        Entry::item(Icon::Folder, tr("All Playlists"), Screen::Playlists),
        Entry::item(Icon::Plus, tr("Create Playlist"), Screen::NewPlaylist),
    ]);
    entries.extend(app.smart.lists.iter().map(|playlist| {
        Entry::item(
            Icon::Filter,
            &playlist.name,
            Screen::SmartPlaylist(Some(playlist.id)),
        )
    }));
    entries.extend(app.visible_local_playlists().map(|playlist| {
        let id = crate::local_playlist_id(playlist.id);
        Entry::item(Icon::MusicLibrary, &playlist.name, Screen::Playlist(id))
    }));
    let row = |playlist: &'a am_core::Playlist, depth: usize| {
        let icon = if crate::collections::own_playlist(&playlist.id.0) {
            Icon::Heart
        } else {
            Icon::MusicLibrary
        };
        Entry::item(
            icon,
            &playlist.name,
            Screen::Playlist(playlist.id.0.clone()),
        )
        .inside(depth)
    };
    let filed: HashSet<&str> = app
        .playlist_folders
        .iter()
        .flat_map(|folder| folder.playlists.iter().map(String::as_str))
        .collect();
    push_folders(&mut entries, app, open, None, 0, &row);
    entries.extend(
        app.playlists
            .iter()
            .filter(|playlist| !filed.contains(playlist.id.0.as_str()))
            .map(|playlist| row(playlist, 0)),
    );
    entries
}

/// The playlists pinned on Apple's servers, in the order of the pins.
fn pins(app: &App) -> Vec<Entry<'_>> {
    let pinned = app.pinned_playlists.iter();
    let found = pinned.filter_map(|(id, _)| app.playlists.iter().find(|p| p.id.0 == *id));
    found
        .map(|playlist| {
            let screen = Screen::Playlist(playlist.id.0.clone());
            Entry::item(Icon::Pin, &playlist.name, screen)
                .cover(app.listed_playlist_art(playlist))
                .inside(1)
        })
        .collect()
}

/// The folders inside `parent`, each followed by its content when it is open.
fn push_folders<'a>(
    entries: &mut Vec<Entry<'a>>,
    app: &'a App,
    open: &HashSet<String>,
    parent: Option<&str>,
    depth: usize,
    row: &dyn Fn(&'a am_core::Playlist, usize) -> Entry<'a>,
) {
    for folder in &app.playlist_folders {
        if folder.parent.as_deref() != parent {
            continue;
        }
        let is_open = open.contains(&folder.id);
        entries.push(Entry::Folder {
            id: folder.id.clone(),
            label: folder.name.clone(),
            open: is_open,
            depth,
        });
        if !is_open {
            continue;
        }
        push_folders(entries, app, open, Some(&folder.id), depth + 1, row);
        for id in &folder.playlists {
            if let Some(playlist) = app.playlists.iter().find(|p| p.id.0 == *id) {
                entries.push(row(playlist, depth + 1));
            }
        }
    }
}

/// The words of a row, from the middle of their left side up to `end`.
fn row_name(ui: &mut Ui, at: Vec2, name: &str, end: f32, selected: bool, ink: Color) {
    let weight = if selected {
        Weight::Semibold
    } else {
        Weight::Regular
    };
    let style = TextStyle::new(13.0).weight(weight).truncate(end - at.x);
    let name = ui.layout_text(name, &style);
    ui.painter()
        .text(at - vec2(0.0, name.size.y * 0.5), &name, ink);
}

/// The rotating mark of a rust-glass submenu, sized for a sidebar label.
fn disclosure(ui: &mut Ui, center: Vec2, fraction: f32, ink: Color) {
    let mut painter = ui.painter();
    if fraction == 0.0 || fraction == 1.0 {
        let icon = if fraction == 0.0 {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        };
        painter.icon_with_stroke(center, 12.0, icon, ink, 3.2);
    } else {
        let (sin, cos) = (fraction * std::f32::consts::FRAC_PI_2).sin_cos();
        let tip = vec2(cos, sin) * 1.75;
        let side = vec2(-sin, cos) * 3.5;
        painter.line(center - tip + side, center + tip, 1.6, ink);
        painter.line(center + tip, center - tip - side, 1.6, ink);
    }
}

impl GlassApp {
    /// The shelves of the page run on under it and tint it.
    pub(super) fn draw_sidebar(&mut self, ctx: &mut Context, app: &App, height: f32) {
        let area = rect(0.0, 0.0, SIDEBAR_WIDTH, height);
        let entries = entries(ctx, app, &self.open_folders);
        let entries = without_hidden(entries, &app.services.config.lock().ui.hidden_sidebar);
        let separator = crate::song_tone::surface(if app.dark {
            colors::SEPARATOR_DARK
        } else {
            colors::SEPARATOR
        });
        // The native drag strip keeps its height even when the app scales down.
        let top = TOP.max(TITLE_BAR / ctx.zoom);
        let lyrics = matches!(app.screen, Screen::Lyrics);
        let tuning = Tuning::new(0.5, 1.0);
        let open = ctx.animate_bool(Id::new("sidebar-over-lyrics"), lyrics, tuning);
        Panel::new("sidebar", area)
            .corner(Corner::Radius(0.0))
            .material(theme::sidebar(app.dark, open))
            .padding(0.0)
            .show(ctx, |ui| {
                ui.spacing = 0.0;
                let edge = rect(area.max.x - 1.0, 0.0, 1.0, height);
                ui.painter().fill(edge, Corner::Radius(0.0), separator);
                let list = rect(0.0, top, SIDEBAR_WIDTH, (height - top - FOOTER).max(ROW));
                ui.in_rect("sidebar-list", list, |ui| {
                    ScrollArea::new()
                        .id("sidebar-scroll")
                        .show(ui, |ui| self.draw_entries(ui, app, &entries));
                });
                let footer = rect(0.0, height - FOOTER, SIDEBAR_WIDTH, FOOTER);
                let line = rect(0.0, footer.min.y, SIDEBAR_WIDTH, 1.0);
                ui.painter().fill(line, Corner::Radius(0.0), separator);
                self.draw_account_button(ui, app, footer);
            });
    }

    /// The listener at the bottom of the sidebar. Music has its settings in the
    /// menu bar of the Mac, which Windows has not: a gear leads to them here.
    fn draw_account_button(&mut self, ui: &mut Ui, app: &App, footer: Rect) {
        const PHOTO: f32 = 28.0;
        let label = crate::song_tone::text(if app.dark {
            colors::LABEL_DARK
        } else {
            colors::TEXT
        });
        let middle = footer.center().y;
        let row = rect(INSET, middle - 20.0, footer.width() - INSET * 2.0, 40.0);
        let gear = rect(row.max.x - 36.0, row.min.y, 36.0, row.height());
        let account = rect(row.min.x, row.min.y, gear.min.x - row.min.x, row.height());
        for (area, name, screen) in [
            (account, tr("Account"), Screen::Account),
            (gear, tr("Settings"), Screen::Settings),
        ] {
            let id = ui.make_id(("sidebar-footer", name));
            let response = ui.interact(id, area, Sense::Press);
            ui.ctx.focusable(id);
            ui.ctx.access_label(id, name);
            if response.hovered || app.screen == screen {
                let wash = label.alpha(if app.screen == screen { 0.12 } else { 0.06 });
                ui.painter().fill(area, Corner::Radius(8.0), wash);
            }
            ui.focus_ring(id, area, Corner::Radius(8.0));
            if response.clicked && screen != app.screen {
                self.send(Message::Navigate(screen));
            }
        }
        let ink = label.alpha(0.6);
        ui.painter().icon(gear.center(), 17.0, Icon::Gear, ink);
        let photo = Rect::from_center_size(vec2(32.0, middle), Vec2::splat(PHOTO));
        let avatar = app.avatar();
        self.request_visible_artwork(true, avatar);
        match self.listed_artwork(avatar) {
            Some(image) => widgets::cover(ui, photo, Some(image), PHOTO * 0.5, app.dark),
            None => {
                ui.painter().fill(photo, Corner::Capsule, label.alpha(0.1));
                ui.painter().icon(photo.center(), 17.0, Icon::User, ink);
            }
        }
        let name = app
            .profile
            .as_ref()
            .and_then(|profile| profile.name.as_deref());
        let hidden = app
            .services
            .config
            .lock()
            .ui
            .hidden_sidebar
            .contains(ACCOUNT_NAME);
        // It follows the setting alone: a name that arrives later is never seen
        // before the ink covers it.
        let tuning = Tuning::new(0.5, 1.0);
        let mut ink = ui.ctx.animate_bool(Id::new("account-ink"), hidden, tuning);
        if name.is_none() {
            ink = 0.0;
        }
        let style = TextStyle::new(13.0).weight(Weight::Medium);
        if ink > 0.01 {
            let start = vec2(53.0, middle);
            super::invisible_ink::draw(ui, start, &style, label, ink.min(1.0));
        }
        if ink < 0.99 {
            let room = account.max.x - 53.0;
            let name = ui.layout_text(name.unwrap_or(tr("Account")), &style.truncate(room));
            let at = vec2(53.0, middle - name.size.y * 0.5);
            let color = label.fade(1.0 - ink);
            if ink > 0.01 {
                ui.painter().text_soft(at, &name, color, 1.0, at, ink * 6.0);
            } else {
                ui.painter().text(at, &name, color);
            }
        }
    }

    /// Draws one column of entries, with a highlight that slides to the
    /// selected one.
    fn draw_entries(&mut self, ui: &mut Ui, app: &App, entries: &[Entry<'_>]) {
        let width = ui.available_width();
        let (label, secondary, selection) = if app.dark {
            (
                colors::LABEL_DARK,
                colors::LABEL_SECONDARY_DARK,
                colors::SELECTION_DARK,
            )
        } else {
            (colors::TEXT, colors::TEXT_SECONDARY, colors::SELECTION)
        };
        let label = crate::song_tone::text(label);
        let secondary = crate::song_tone::text(secondary);

        let mut offset = 0.0;
        let mut target = None;
        let mut moving = false;
        let lit = lit(app, entries);
        for (index, (entry, height)) in layout(entries).enumerate() {
            moving |= matches!(entry, Entry::Header(_, t) if *t > 0.0 && *t < 1.0);
            if height > 0.0 && lit == Some(index) {
                target = Some((offset, height));
            }
            offset += height;
        }
        let area = ui.allocate(vec2(width, offset));
        if let Some((target, height)) = target {
            let id = ui.make_id("sidebar-highlight");
            // Keep the highlight attached to its row during disclosure.
            let y = if moving || ui.ctx.theme.reduce_motion {
                ui.ctx.set(id, Spring::new(target));
                target
            } else {
                ui.ctx.animate(id, target, Tuning::SMOOTH)
            };
            let highlight = rect(
                area.min.x + INSET,
                area.min.y + y,
                width - INSET * 2.0,
                height,
            );
            ui.painter().fill(highlight, Corner::Radius(8.0), selection);
        }

        let mut top = area.min.y;
        let clip = ui.clip;
        for (index, (entry, height)) in layout(entries).enumerate() {
            if height == 0.0 {
                continue;
            }
            ui.clip = clip;
            if height < entry.height() {
                ui.clip.max.y = clip.max.y.min(top + height);
            }
            let row = rect(area.min.x + INSET, top, width - INSET * 2.0, entry.height());
            top += height;
            match entry {
                Entry::Header(section, fraction) => {
                    let title = match section {
                        SidebarSection::Library => tr("Library"),
                        SidebarSection::Pins => tr("Pins"),
                        SidebarSection::Downloads => tr("Downloads"),
                        SidebarSection::Stations => tr("Stations"),
                        SidebarSection::Playlists => tr("Playlists"),
                    };
                    let expanded = !app.collapsed_sections.contains(section);
                    let id = ui.make_id(("sidebar-section", section));
                    let response = ui.interact(id, row, Sense::Click);
                    ui.focusable(id);
                    if let Some(node) = ui.access(id, Role::Button, row) {
                        node.label(title).expanded(expanded);
                    }
                    let ink = if response.hovered || ui.ctx.shows_focus(id) {
                        label
                    } else {
                        secondary
                    };
                    let style = TextStyle::new(11.0).weight(Weight::Semibold);
                    let name = ui.layout_text(title, &style.truncate(row.width() - 34.0));
                    let middle = row.min.y + 22.0;
                    let at = vec2(row.min.x + 7.0, middle - name.size.y * 0.5);
                    ui.painter().text(at, &name, ink);
                    if response.hovered || !expanded || ui.ctx.shows_focus(id) {
                        disclosure(ui, vec2(row.max.x - 14.0, middle), *fraction, ink);
                    }
                    let ring = rect(row.min.x, row.min.y + 8.0, row.width(), HEADER - 8.0);
                    ui.focus_ring(id, ring, Corner::Radius(8.0));
                    let mut toggle = response.clicked;
                    if ui.ctx.shows_focus(id) {
                        // A key click in rust-glass leaves the key available to playback.
                        ui.ctx.input.take_key(Key::Space);
                        ui.ctx.input.take_key(Key::Enter);
                        toggle |= ui.ctx.input.take_key(Key::Left) && expanded;
                        toggle |= ui.ctx.input.take_key(Key::Right) && !expanded;
                    }
                    if toggle {
                        self.send(Message::ToggleSidebarSection(*section));
                    }
                }
                Entry::Pins(open) => {
                    let id = ui.make_id("sidebar-pins");
                    let response = ui.interact(id, row, Sense::Press);
                    ui.ctx.focusable(id);
                    ui.ctx.access_label(id, tr("Pins"));
                    if response.hovered {
                        ui.painter()
                            .fill(row, Corner::Radius(8.0), selection.fade(0.45));
                    }
                    let middle = row.center().y;
                    let mark = vec2(row.min.x + 8.0, middle);
                    disclosure(ui, mark, f32::from(*open), secondary);
                    let center = vec2(row.min.x + ICON, middle);
                    super::sidebar_icons::draw(ui, center, Icon::Pin, colors::SYSTEM_BLUE);
                    let at = vec2(row.min.x + WORDS, middle);
                    row_name(ui, at, tr("Pins"), row.max.x - 4.0, false, label);
                    ui.focus_ring(id, row, Corner::Radius(8.0));
                    if response.clicked {
                        self.send(Message::ToggleSidebarSection(SidebarSection::Pins));
                    }
                }
                Entry::Folder {
                    id: folder,
                    label: title,
                    open,
                    depth,
                } => {
                    let id = ui.make_id(("sidebar-folder", folder.as_str()));
                    let response = ui.interact(id, row, Sense::Press);
                    ui.ctx.focusable(response.id);
                    ui.ctx.access_label(response.id, title.as_str());
                    if response.hovered {
                        ui.painter()
                            .fill(row, Corner::Radius(8.0), selection.fade(0.45));
                    }
                    let left = row.min.x + INDENT * (*depth).min(DEEPEST) as f32;
                    let center = vec2(left + ICON, row.center().y);
                    ui.painter()
                        .icon(center, 17.0, Icon::Folder, colors::SYSTEM_BLUE);
                    row_name(
                        ui,
                        vec2(left + WORDS, row.center().y),
                        title,
                        row.max.x - 26.0,
                        false,
                        label,
                    );
                    let arrow = if *open {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    };
                    ui.painter().icon(
                        vec2(row.max.x - 14.0, row.center().y),
                        12.0,
                        arrow,
                        secondary,
                    );
                    ui.focus_ring(response.id, row, Corner::Radius(8.0));
                    self.folder_menu(ui, &response, app, folder);
                    if response.clicked {
                        if !self.open_folders.remove(folder) {
                            self.open_folders.insert(folder.clone());
                        }
                        ui.ctx.request_repaint();
                    }
                }
                Entry::Item {
                    icon,
                    label: title,
                    screen,
                    artwork,
                    depth,
                } => {
                    let left = row.min.x + INDENT * (*depth).min(DEEPEST) as f32;
                    let id = ui.make_id(("sidebar-item", index));
                    let response = ui.interact(id, row, Sense::Press);
                    ui.ctx.focusable(response.id);
                    ui.ctx.access_label(response.id, title.as_str());
                    let selected = lit == Some(index);
                    if response.hovered && !selected {
                        ui.painter()
                            .fill(row, Corner::Radius(8.0), selection.fade(0.45));
                    }
                    let cover = self.artwork(artwork.filter(|_| row.intersects(&ui.clip)));
                    let pin_pending = match screen {
                        Screen::Playlist(pid) => app.pin_operation_pending(pid),
                        _ => false,
                    };
                    if pin_pending {
                        widgets::draw_upload_badge(
                            ui,
                            vec2(left + ICON, row.center().y),
                            widgets::UploadBadge::Uploading,
                        );
                    } else if let Some(image) = cover {
                        widgets::cover(
                            ui,
                            rect(left + ICON - 11.0, row.center().y - 11.0, 22.0, 22.0),
                            Some(image),
                            // The picture of a person is round.
                            if *screen == Screen::Account {
                                11.0
                            } else {
                                5.0
                            },
                            app.dark,
                        );
                    } else {
                        let center = vec2(left + ICON, row.center().y);
                        super::sidebar_icons::draw(ui, center, *icon, colors::SYSTEM_BLUE);
                    }
                    row_name(
                        ui,
                        vec2(left + WORDS, row.center().y),
                        title,
                        row.max.x - 4.0,
                        selected,
                        label,
                    );
                    ui.focus_ring(response.id, row, Corner::Radius(8.0));
                    // The first press opens the page immediately. Require the same
                    // selected row on the second press in case the sidebar moved.
                    if response.double_clicked && !ui.ctx.input.touch && *screen == app.screen {
                        match screen {
                            Screen::Playlist(id) => self.send(Message::PlayPlaylist {
                                id: id.clone(),
                                shuffle: app.shuffle_by_default(id),
                            }),
                            Screen::SmartPlaylist(Some(id)) => self.play_open_smart_list(app, *id),
                            _ => {}
                        }
                    } else if response.clicked && *screen != app.screen {
                        // A playlist has to be loaded, not only shown.
                        self.send(match screen {
                            Screen::Playlist(id) => Message::OpenPlaylist(id.clone()),
                            screen => Message::Navigate(screen.clone()),
                        });
                    }
                    // Secondary click on a playlist: the menu offers to delete
                    // it, locally or on Apple's servers for account playlists.
                    if let Screen::Playlist(pid) = screen {
                        let menu = response.id.with("ctx");
                        // Only the open menu needs membership and pin neighbours.
                        context_menu(ui.ctx, &response, 220.0, |ui| {
                            let local = crate::collections::local_playlist_row(pid).is_some();
                            let account = app.playlists.iter().any(|p| p.id.0 == *pid);
                            if local || account {
                                let pid = pid.clone();
                                let pin_index =
                                    app.pinned_playlists.iter().position(|(id, _)| *id == pid);
                                let pinned = pin_index.is_some();
                                // The pins around this one, to move it up or down.
                                let (prev_pin, next_pin, pin_pos) = match pin_index {
                                    Some(i) => (
                                        i.checked_sub(1)
                                            .and_then(|p| app.pinned_playlists.get(p).cloned()),
                                        app.pinned_playlists.get(i + 1).cloned(),
                                        app.pinned_playlists[i].1.clone(),
                                    ),
                                    None => (None, None, None),
                                };
                                if ui.add(MenuItem::new(tr("Play")).icon(Icon::Play)).clicked() {
                                    self.send(Message::PlayPlaylist {
                                        id: pid.clone(),
                                        shuffle: false,
                                    });
                                    ui.ctx.set_popup(menu, false);
                                }
                                if ui
                                    .add(MenuItem::new(tr("Shuffle|action")).icon(Icon::Flash))
                                    .clicked()
                                {
                                    self.send(Message::PlayPlaylist {
                                        id: pid.clone(),
                                        shuffle: true,
                                    });
                                    ui.ctx.set_popup(menu, false);
                                }
                                if ui
                                    .add(MenuItem::new(tr("Open")).icon(Icon::Folder))
                                    .clicked()
                                {
                                    self.send(Message::OpenPlaylist(pid.clone()));
                                    ui.ctx.set_popup(menu, false);
                                }
                                if account {
                                    let entry =
                                        MenuItem::new(tr("Move to Folder…")).icon(Icon::Folder);
                                    if ui.add(entry).clicked() {
                                        self.ask_folder_of(&pid, title);
                                        ui.ctx.set_popup(menu, false);
                                    }
                                    let label = if pinned {
                                        tr("Unpin")
                                    } else {
                                        tr("Pin Playlist")
                                    };
                                    if ui.add(MenuItem::new(label).icon(Icon::Pin)).clicked() {
                                        self.send(Message::PlaylistEdit(
                                            crate::playlist_edit::PlaylistEdit::TogglePin {
                                                playlist: pid.clone(),
                                                pin: !pinned,
                                            },
                                        ));
                                        ui.ctx.set_popup(menu, false);
                                    }
                                    // Reordering the pins is shared with the
                                    // other clients through Apple's servers.
                                    if pinned
                                        && pin_index.is_some_and(|i| i > 0)
                                        && ui
                                            .add(MenuItem::new(tr("Move to Top")).icon(Icon::Pin))
                                            .clicked()
                                    {
                                        self.send(Message::PlaylistEdit(
                                            crate::playlist_edit::PlaylistEdit::MovePin {
                                                playlist: pid.clone(),
                                                after: "top".to_string(),
                                            },
                                        ));
                                        ui.ctx.set_popup(menu, false);
                                    }
                                    // Move the previous pin after this one: the
                                    // two swap their places.
                                    if let (Some((prev_id, _)), Some(pos)) = (&prev_pin, &pin_pos) {
                                        if ui
                                            .add(MenuItem::new(tr("Move Up")).icon(Icon::ChevronUp))
                                            .clicked()
                                        {
                                            self.send(Message::PlaylistEdit(
                                                crate::playlist_edit::PlaylistEdit::MovePin {
                                                    playlist: prev_id.clone(),
                                                    after: pos.clone(),
                                                },
                                            ));
                                            ui.ctx.set_popup(menu, false);
                                        }
                                    }
                                    // Move this pin after the next one: the two
                                    // swap their places.
                                    if let Some(next_pos) =
                                        next_pin.as_ref().and_then(|p| p.1.clone())
                                    {
                                        if ui
                                            .add(
                                                MenuItem::new(tr("Move Down"))
                                                    .icon(Icon::ChevronDown),
                                            )
                                            .clicked()
                                        {
                                            self.send(Message::PlaylistEdit(
                                                crate::playlist_edit::PlaylistEdit::MovePin {
                                                    playlist: pid.clone(),
                                                    after: next_pos,
                                                },
                                            ));
                                            ui.ctx.set_popup(menu, false);
                                        }
                                    }
                                }
                                if ui
                                    .add(
                                        MenuItem::new(tr("Delete")).icon(Icon::Trash).destructive(),
                                    )
                                    .clicked()
                                {
                                    self.playlist_deletion = Some(PlaylistDeletion {
                                        id: pid.clone(),
                                        name: title.to_string(),
                                        local,
                                    });
                                    self.track_deletion = None;
                                    ui.ctx.set_popup(menu, false);
                                }
                            }
                        });
                    }
                }
            }
        }
        ui.clip = clip;
    }

    /// Handles title-bar dragging and, on Linux, edge resizing without native
    /// decorations. The Mac window keeps its own frame, which resizes it.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) fn handle_window_input(&mut self, ctx: &mut Context, taken: f32) {
        if !ctx.input.pressed {
            return;
        }
        let Some(pointer) = ctx.input.pointer else {
            return;
        };
        let width = ctx.screen.width();
        #[cfg(target_os = "linux")]
        if !self.window_maximized {
            let height = ctx.screen.height();
            const BORDER: f32 = 6.0;
            let left = pointer.x < BORDER;
            let right = pointer.x >= width - BORDER;
            let top = pointer.y < BORDER;
            let bottom = pointer.y >= height - BORDER;
            let direction = match (left, right, top, bottom) {
                (true, _, true, _) => Some(ResizeDirection::NorthWest),
                (_, true, true, _) => Some(ResizeDirection::NorthEast),
                (true, _, _, true) => Some(ResizeDirection::SouthWest),
                (_, true, _, true) => Some(ResizeDirection::SouthEast),
                (true, _, _, _) => Some(ResizeDirection::West),
                (_, true, _, _) => Some(ResizeDirection::East),
                (_, _, true, _) => Some(ResizeDirection::North),
                (_, _, _, true) => Some(ResizeDirection::South),
                _ => None,
            };
            if let Some(direction) = direction {
                ctx.resize_window(direction);
                return;
            }
        }
        if pointer.y >= TITLE_BAR || self.window_buttons == WindowButtons::System {
            return;
        }
        let (left, right) = title_insets(self.window_buttons);
        let left = left.max(taken);
        let drag = rect(left, 0.0, (width - left - right).max(0.0), TITLE_BAR);
        if drag.contains(pointer)
            && (self.window_buttons != WindowButtons::Mac
                || !traffic_lights::GROUP.contains(pointer))
        {
            if ctx.input.double_clicked {
                self.window_maximized = !self.window_maximized;
                ctx.toggle_maximize_window();
            } else {
                ctx.drag_window();
            }
        }
    }

    /// Takes the frame and the corners chosen in Settings to the window.
    pub(super) fn follow_window_style(
        &mut self,
        ctx: &mut Context,
        buttons: WindowButtons,
        corners: Corners,
    ) {
        let system = buttons == WindowButtons::System;
        if let Some(window) = self.window {
            window.set_frame(corner_radius(corners), system);
        }
        if system != (self.window_buttons == WindowButtons::System) {
            ctx.set_window_decorations(system);
        }
        if self.window_buttons != buttons {
            self.window_buttons = buttons;
            ctx.request_repaint();
        }
    }

    /// Close, minimise and maximise inside the client. `on_dark` says that what
    /// is below them is dark.
    pub(super) fn draw_window_buttons(&mut self, ctx: &mut Context, on_dark: bool) {
        if !cfg!(any(
            target_os = "windows",
            target_os = "linux",
            target_os = "macos"
        )) {
            return;
        }
        let style = match self.window_buttons {
            // Full screen hides the frame of the system, and its buttons.
            WindowButtons::System if !self.big_player.fullscreen => return,
            WindowButtons::System => WindowButtons::Windows,
            style => style,
        };
        let maximized = self.window_maximized;
        // Above the immersive player, the welcome and the videos, which cover
        // the whole window.
        let covered = self.big_player.risen || self.welcome.shown || self.video.on_screen();
        // The sidebar is a bar too, and the last one shown would cover them.
        let order = if covered { Order::Modal } else { Order::Window };
        let width = ctx.screen.width();
        let layer = ctx.layer(Id::new("window-buttons"), order);
        let place = match style {
            WindowButtons::Mac => traffic_lights::GROUP,
            _ => rect(width - 3.0 * CAPTION.x, 0.0, 3.0 * CAPTION.x, CAPTION.y),
        };
        let mut ui = Ui::new(ctx, layer, Id::new("window-buttons"), place);
        let mut chosen = None;
        let restore = if maximized {
            tr("Restore")
        } else {
            tr("Maximise")
        };
        let ink = if on_dark || self.big_player.risen {
            Color::WHITE
        } else {
            Color::BLACK
        };
        ui.scope(|ui| {
            if style == WindowButtons::Mac {
                chosen = traffic_lights::traffic_lights(ui, restore, maximized, ink);
            } else {
                // In the order of Windows: the one that closes is last.
                chosen = caption_buttons(ui, place, restore, maximized, ink);
            }
        });
        match chosen {
            Some(Pressed::Close) => ui.ctx.close_window(),
            Some(Pressed::Minimise) => ui.ctx.minimize_window(),
            Some(Pressed::Maximise) if self.big_player.fullscreen => {
                self.big_player.immersive.screen.set(false);
                ui.ctx.request_repaint();
            }
            Some(Pressed::Maximise) => {
                ui.ctx.toggle_maximize_window();
                self.window_maximized = !self.window_maximized;
            }
            None => {}
        }
    }
}

/// Size of one of the buttons drawn as Windows does.
const CAPTION: Vec2 = vec2(46.0, 32.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pressed {
    Close,
    Minimise,
    Maximise,
}

/// The style in use for the one in the configuration.
pub(super) fn window_style(chosen: WindowButtons) -> WindowButtons {
    match chosen {
        // The Mac keeps its own frame under the content.
        WindowButtons::System if cfg!(target_os = "macos") => WindowButtons::Mac,
        chosen => chosen,
    }
}

/// Radius, in points, of the corners of the window.
pub(super) fn corner_radius(corners: Corners) -> u32 {
    match corners {
        Corners::Round => 14,
        Corners::Soft => 8,
        Corners::Square => 0,
    }
}

/// Widths at the two ends of the title strip that do not drag the window: the
/// window buttons.
pub(super) fn title_insets(buttons: WindowButtons) -> (f32, f32) {
    match buttons {
        WindowButtons::Mac => (84.0, 0.0),
        WindowButtons::Windows => (0.0, 3.0 * CAPTION.x),
        WindowButtons::System => (0.0, 0.0),
    }
}

/// Minimise, maximise and close at the top right, as Windows draws them.
fn caption_buttons(
    ui: &mut Ui,
    place: Rect,
    restore: &str,
    maximized: bool,
    ink: Color,
) -> Option<Pressed> {
    let buttons = [
        (Pressed::Minimise, tr("Minimise")),
        (Pressed::Maximise, restore),
        (Pressed::Close, tr("Close")),
    ];
    let mut chosen = None;
    for (index, (button, name)) in buttons.into_iter().enumerate() {
        let x = place.min.x + index as f32 * CAPTION.x;
        let area = rect(x, place.min.y, CAPTION.x, CAPTION.y);
        let id = ui.make_id(("window-button", index));
        let response = ui.interact(id, area, Sense::Click);
        ui.ctx.focusable(response.id);
        ui.ctx.access_label(response.id, name);
        let close = matches!(button, Pressed::Close);
        let mut color = ink.alpha(0.9);
        if response.hovered || response.held {
            let fill = if close {
                color = Color::WHITE;
                Color::hex(0xC42B1C).alpha(if response.held { 0.85 } else { 1.0 })
            } else {
                ink.alpha(if response.held { 0.06 } else { 0.1 })
            };
            ui.painter().fill(area, 0.0, fill);
        }
        let middle = area.center();
        let painter = &mut ui.painter();
        match button {
            Pressed::Minimise => {
                painter.line(middle - vec2(5.0, 0.0), middle + vec2(5.0, 0.0), 1.0, color);
            }
            Pressed::Maximise if maximized => {
                let front = rect(middle.x - 5.0, middle.y - 3.0, 8.0, 8.0);
                painter.stroke(front, 1.5, 1.0, color);
                // What shows of the window behind.
                let (left, top) = (middle.x - 3.0, middle.y - 5.0);
                let (right, bottom) = (middle.x + 5.0, middle.y + 3.0);
                painter.line(vec2(left, top), vec2(right, top), 1.0, color);
                painter.line(vec2(right, top), vec2(right, bottom), 1.0, color);
            }
            Pressed::Maximise => {
                let square = Rect::from_center_size(middle, vec2(10.0, 10.0));
                painter.stroke(square, 1.5, 1.0, color);
            }
            Pressed::Close => {
                for side in [5.0, -5.0] {
                    let to = vec2(side, 5.0);
                    painter.line(middle - to, middle + to, 1.0, color);
                }
            }
        }
        ui.focus_ring(response.id, area, Corner::Radius(0.0));
        if response.clicked {
            chosen = Some(button);
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_sidebar_shows_one_row_per_linked_playlist_in_either_load_order() {
        let services = crate::glass::preview_tests::services().await;
        let rows = |app: &App| {
            entries(&mut Context::new(), app, &HashSet::new())
                .into_iter()
                .filter_map(|entry| match entry {
                    Entry::Item {
                        screen: Screen::Playlist(id),
                        ..
                    } => Some(id),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let linked = am_db::Playlist {
            id: 17,
            name: "Mix".into(),
            description: None,
            apple_id: Some("p.1".into()),
            items: vec![],
        };
        let local = am_db::Playlist {
            id: 18,
            apple_id: None,
            ..linked.clone()
        };
        let collections = || {
            Message::CollectionsLoaded(Ok(Box::new(crate::collections::Collections {
                playlists: vec![linked.clone(), local.clone()],
                ..Default::default()
            })))
        };
        let cloud = crate::glass::preview_tests::filed_playlists().0;
        for first in [true, false] {
            let (mut app, _) = App::new(services.clone());
            if first {
                drop(app.dispatch(collections()));
                assert_eq!(rows(&app), ["db:17", "db:18"]);
            }
            drop(app.playlists_loaded(Ok(cloud.clone())));
            if !first {
                drop(app.dispatch(collections()));
            }
            // Three lists have the same title. Only the exact link is shared.
            assert_eq!(rows(&app), ["db:18", "p.1", "p.2", "p.3"]);
            assert_eq!(app.local_playlists.len(), 2);
            app.screen = Screen::Playlist("db:17".into());
            assert!(app.showing_playlist("p.1"));
            assert!(!app.showing_playlist("p.2"));
            assert!(app.linked_playlist("p.1") && app.linked_playlist("db:17"));
            assert!(!app.linked_playlist("db:18"));
            drop(app.playlists_loaded(Ok(Vec::new())));
            assert_eq!(rows(&app), ["db:17", "db:18"]);
            assert!(!app.showing_playlist("p.1"));
            drop(app.playlists_loaded(Ok(cloud.clone())));
            drop(
                app.update_playlist_edit(crate::playlist_edit::PlaylistEdit::DeletedLocal {
                    playlist: "db:17".into(),
                    cloud_id: Some("p.1".into()),
                    result: Ok(()),
                    cloud_result: Some(Err("offline".into())),
                }),
            );
            assert_eq!(rows(&app), ["db:18", "p.1", "p.2", "p.3"]);
            assert!(!app.linked_playlist("p.1"));
        }
        services.engine.shutdown();
    }

    #[tokio::test]
    #[ignore = "requires a GPU; only inspects messages from the dialog"]
    async fn deleting_a_playlist_requires_an_explicit_choice() {
        use crate::glass::preview_tests::{preview_app, services};
        use crate::glass::AppTrait;
        use rust_glass::headless::Headless;
        use rust_glass::input::Event;
        let services = services().await;
        let mut app = preview_app(services.clone());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.input = tx;
        let mut host = Headless::new(390, 844, 1.0).unwrap();
        host.ctx.set_accessibility(true);
        app.setup(&mut host.ctx);
        for key in [Some(Key::Escape), Some(Key::Enter), None] {
            app.playlist_deletion = Some(PlaylistDeletion {
                id: "p.1".into(),
                name: "Mix".into(),
                local: false,
            });
            host.settle(&mut app, 0.55);
            if let Some(key) = key {
                host.step(&mut app, 1. / 60., &[Event::Key(key)]);
            } else {
                let at = host
                    .ctx
                    .access_nodes()
                    .iter()
                    .find(|n| n.label == tr("Delete"))
                    .unwrap()
                    .rect
                    .center();
                for event in [
                    Event::PointerMoved(at),
                    Event::PointerDown,
                    Event::PointerUp,
                ] {
                    host.step(&mut app, 1. / 60., &[event]);
                }
            }
            host.settle(&mut app, 0.5);
            assert!(app.playlist_deletion.is_none());
            let edits = std::iter::from_fn(|| rx.try_recv().ok())
                .filter(|m| matches!(m, Message::PlaylistEdit(_)))
                .count();
            assert_eq!(edits, usize::from(key.is_none()));
        }
        services.engine.shutdown();
    }

    #[tokio::test]
    async fn the_pins_are_under_their_own_row_until_it_is_closed() {
        let services = crate::glass::preview_tests::services().await;
        let (mut app, _) = App::new(services.clone());
        app.collapsed_sections.clear();
        app.playlists = crate::glass::preview_tests::filed_playlists().0;
        let pins = |app: &App| {
            let entries = entries(&mut Context::new(), app, &HashSet::new());
            let row = entries.iter().position(|e| matches!(e, Entry::Pins(_)))?;
            let under = entries[row + 1..].iter();
            Some(
                under
                    .take_while(|e| matches!(e, Entry::Item { depth: 1, .. }))
                    .count(),
            )
        };
        assert_eq!(pins(&app), None);
        app.pinned_playlists = vec![("p.1".into(), None), ("p.gone".into(), None)];
        assert_eq!(pins(&app), Some(1));
        drop(app.update(Message::ToggleSidebarSection(SidebarSection::Pins)));
        assert_eq!(pins(&app), Some(0));
        services.engine.shutdown();
    }

    #[tokio::test]
    async fn folders_open_one_inside_the_other() {
        let services = crate::glass::preview_tests::services().await;
        let (mut app, _) = App::new(services.clone());
        app.playlists = crate::glass::preview_tests::filed_playlists().0;
        app.playlist_folders = crate::glass::preview_tests::filed_playlists().1;
        let rows = |open: &[&str]| -> Vec<(String, usize)> {
            let open = open.iter().map(|id| id.to_string()).collect();
            entries(&mut Context::new(), &app, &open)
                .into_iter()
                .skip_while(|entry| {
                    !matches!(entry, Entry::Item { screen, .. } if *screen == Screen::NewPlaylist)
                })
                .skip(1)
                .filter_map(|entry| match entry {
                    Entry::Item { label, depth, .. } | Entry::Folder { label, depth, .. } => {
                        Some((label, depth))
                    }
                    Entry::Header(..) | Entry::Pins(_) => None,
                })
                .collect()
        };
        let row = |name: &str, depth| (name.to_string(), depth);
        assert_eq!(rows(&[]), [row("Decades", 0), row("Loose", 0)]);
        // An open folder inside a closed one stays hidden.
        assert_eq!(rows(&["p.2000"]), rows(&[]));
        assert_eq!(
            rows(&["p.decades", "p.2000"]),
            [
                row("Decades", 0),
                row("2000", 1),
                row("Mix", 2),
                row("1990", 1),
                row("Mix", 1),
                row("Loose", 0),
            ]
        );
    }
}

#[cfg(test)]
mod disclosure_tests {
    use super::*;

    #[test]
    fn hidden_rows_take_no_space_and_only_one_row_is_partly_shown() {
        let row = || Entry::item(Icon::Music, "Songs", Screen::Songs);
        let rows = [
            row(),
            Entry::Header(SidebarSection::Library, 0.0),
            row(),
            Entry::Header(SidebarSection::Downloads, 0.75),
            row(),
            row(),
            Entry::Header(SidebarSection::Stations, 1.0),
            row(),
            Entry::Header(SidebarSection::Playlists, 0.0),
        ];
        assert_eq!(
            layout(&rows).map(|(_, height)| height).collect::<Vec<_>>(),
            [
                ROW,
                HEADER,
                0.0,
                HEADER,
                ROW,
                ROW / 2.0,
                HEADER,
                ROW,
                HEADER
            ]
        );
    }

    #[tokio::test]
    #[ignore = "requires a GPU; writes previews under target/ui-previews"]
    async fn hidden_pages_leave_the_sidebar_with_their_empty_section() {
        use super::super::preview_tests::{preview_app, services};
        let app = preview_app(services().await);
        let state = app.app.lock();
        let mut ctx = Context::default();
        let hidden = ["radio", "downloaded", "add-song"].map(String::from);
        let shown = without_hidden(
            entries(&mut ctx, &state, &HashSet::new()),
            &hidden.into_iter().collect(),
        );
        let has = |page: Screen| {
            shown
                .iter()
                .any(|e| matches!(e, Entry::Item { screen, .. } if *screen == page))
        };
        assert!(has(Screen::Songs) && !has(Screen::Radio) && !has(Screen::Downloaded));
        assert!(!shown
            .iter()
            .any(|e| matches!(e, Entry::Header(SidebarSection::Downloads, _))));
    }

    #[tokio::test]
    async fn sidebar_disclosures() {
        use super::super::preview_tests::{preview_app, services};
        use rust_glass::{headless::Headless, input::Event, App as _};
        use SidebarSection::*;
        let services = services().await;
        let mut app = preview_app(services.clone());
        app.app.lock().screen = Screen::Songs;
        app.app.lock().collapsed_sections.clear();
        app.app
            .lock()
            .playlist_folders
            .push(am_core::PlaylistFolder {
                id: "one".into(),
                name: "My folder".into(),
                parent: None,
                playlists: vec![],
            });
        app.open_folders.insert("one".into());
        let (sender, mut messages) = tokio::sync::mpsc::unbounded_channel();
        app.input = sender;
        for (width, height) in [(390, 700), (1280, 900)] {
            let mut h = Headless::new(width, height, 1.0).unwrap();
            app.setup(&mut h.ctx);
            h.ctx.set_accessibility(true);
            let frame = 1.0 / 60.0;
            // The Songs sort menu also exposes an expanded state and can
            // start inside the first 240 points of a narrow window.
            let sections = ["Library", "Downloads", "Stations", "Playlists"].map(tr);
            let headers = |h: &Headless| {
                h.ctx
                    .access_nodes()
                    .iter()
                    .filter(|n| {
                        n.expanded.is_some()
                            && n.rect.min.x < SIDEBAR_WIDTH
                            && n.focusable
                            && sections.contains(&n.label.as_str())
                    })
                    .map(|n| (n.id, n.rect, n.expanded.unwrap()))
                    .collect::<Vec<_>>()
            };
            for _ in 0..5 {
                h.step(&mut app, frame, &[]);
            }
            let save = |h: &Headless, name: &str| {
                let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/ui-previews");
                std::fs::create_dir_all(&out).unwrap();
                image::save_buffer(
                    out.join(format!("disclosure-{name}.png")),
                    &h.pixels(),
                    width,
                    height,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            };
            if width == 390 {
                assert!(headers(&h).is_empty());
                let order = crate::lang::fill("Sort by {0}", &[&tr("Library Order")]);
                assert!(h
                    .ctx
                    .access_nodes()
                    .iter()
                    .any(|n| n.label == order && n.expanded == Some(false) && n.focusable));
                save(&h, "compact");
                continue;
            }
            assert_eq!(headers(&h).len(), 4);
            save(&h, "expanded");
            let mut apply = |app: &mut GlassApp, expected| {
                let mut toggled = vec![];
                while let Ok(message) = messages.try_recv() {
                    match message {
                        Message::ToggleSidebarSection(section) => {
                            toggled.push(section);
                            let _ = app.app.lock().update(message);
                        }
                        Message::KeysPressed(_) | Message::Navigate(_) => {
                            panic!("shortcut or route leaked")
                        }
                        _ => {}
                    }
                }
                assert_eq!(toggled, [expected]);
            };
            let start = headers(&h);
            for event in [
                Event::PointerMoved(start[0].1.center()),
                Event::PointerDown,
                Event::PointerUp,
            ] {
                h.step(&mut app, frame, &[event]);
            }
            apply(&mut app, Library);
            h.step(&mut app, frame, &[]);
            let middle = headers(&h)[1].1.min.y;
            assert!(middle < start[1].1.min.y && middle > start[0].1.max.y);
            for _ in 0..35 {
                h.step(&mut app, frame, &[]);
            }
            assert_eq!(headers(&h)[1].1.min.y, start[0].1.max.y);
            save(&h, "library-closed");
            h.ctx.theme.reduce_motion = true;
            app.app.lock().dark = true;
            for (index, key, section) in [
                (1, Key::Space, Downloads),
                (2, Key::Enter, Stations),
                (3, Key::Left, Playlists),
                (3, Key::Right, Playlists),
            ] {
                h.ctx.move_focus_to(start[index].0);
                h.step(&mut app, frame, &[Event::Key(key)]);
                apply(&mut app, section);
                h.step(&mut app, frame, &[]);
                if key == Key::Left {
                    assert!(headers(&h).iter().all(|n| !n.2));
                    assert_eq!(headers(&h)[3].1.min.y, start[0].1.min.y + HEADER * 3.0);
                    save(&h, "closed");
                }
            }
            assert!(app.open_folders.contains("one"));
            assert_eq!(app.app.lock().screen, Screen::Songs);
            assert_eq!(
                app.app.lock().session_state().collapsed_sections,
                [Library, Downloads, Stations].into()
            );
            save(&h, "folders");
            // A click below the shorter list must miss. Settings stays pinned.
            for at in [
                start[3].1.center() + vec2(0.0, HEADER + 2.0 * ROW),
                vec2(SIDEBAR_WIDTH - INSET - 18.0, height as f32 - FOOTER * 0.5),
            ] {
                for event in [
                    Event::PointerMoved(at),
                    Event::PointerDown,
                    Event::PointerUp,
                ] {
                    h.step(&mut app, frame, &[event]);
                }
            }
            assert!(app.open_folders.contains("one"));
            let routes: Vec<_> = std::iter::from_fn(|| messages.try_recv().ok())
                .filter_map(|m| match m {
                    Message::Navigate(screen) => Some(screen),
                    _ => None,
                })
                .collect();
            assert_eq!(routes, [Screen::Settings]);
        }
        services.engine.shutdown();
    }
}

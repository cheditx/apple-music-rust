//! What stands at the top of a page on a Mac and stays there while it scrolls:
//! the way back, and on an album or a playlist the options and the search.
use super::*;
use crate::playlist_view::PlaylistSort;
use crate::theme::SIDEBAR_WIDTH;
use crate::{theme, Screen};
use rust_glass::material::Glass;

/// From the top of the window to the controls, and from its right side.
const EDGE: f32 = 8.0;
const SEARCH: f32 = 219.0;
const GAP: f32 = 10.0;

impl GlassApp {
    /// The way back, and at the right of the bar the controls that `draw` puts
    /// in an area of this `width`. Its glass is `dark` or light.
    pub(in crate::glass) fn top_bar(
        &mut self,
        ui: &mut Ui,
        app: &App,
        page: Page,
        dark: bool,
        width: f32,
        draw: impl FnOnce(&mut Self, &mut Ui, Rect),
    ) {
        let screen = ui.ctx.screen;
        // The buttons of Windows have that corner.
        let caption = super::super::shell::title_insets(self.window_buttons).1;
        let right = screen.width() - caption - EDGE;
        let controls = rect(right - width, EDGE, width, MAC_BUTTON);
        let back = rect(SIDEBAR_WIDTH + EDGE, EDGE, MAC_BUTTON, MAC_BUTTON);
        let listed = matches!(app.screen, Screen::DownloadedGroup(_));
        let returns = app.can_go_back() || listed;
        // The window is not dragged by what is under the pointer here.
        self.page_bar_insets = Some((
            if returns { back.max.x + 4.0 } else { 0.0 },
            screen.width() - controls.min.x + 4.0,
        ));

        let usual = ui.ctx.theme.clone();
        ui.ctx.theme.regular = theme::regular(dark);
        ui.ctx.theme.adaptive = false;
        ui.ctx.theme.control_height = MAC_BUTTON;
        let bar = rect(0.0, 0.0, screen.width(), MAC_BUTTON + EDGE);
        region(ui.ctx, "page-bar", bar, |ui| {
            ui.surface = Surface::Content { dark };
            if returns {
                self.page_back(ui, app, page, back.min);
            }
            draw(self, ui, controls);
        });
        ui.ctx.theme = usual;
    }

    pub(super) fn page_bar(&mut self, ui: &mut Ui, app: &App, head: &Head<'_>, page: Page) {
        let sort = match &app.screen {
            Screen::Playlist(id) => Some((id.clone(), app.playlist_sort(id))),
            _ => None,
        };
        let pill = MAC_BUTTON * (1 + sort.is_some() as u8) as f32;
        let width = pill + GAP + SEARCH;
        // Light glass in a light window, even over the dark page of an album.
        self.top_bar(ui, app, page, app.dark, width, |me, ui, area| {
            let pill = rect(area.min.x, area.min.y, pill, MAC_BUTTON);
            plate(ui, pill);
            let more = button(ui, slot(pill, 0.0), Icon::Ellipsis, tr("More Options"));
            me.collection_menu(ui, &more, app, head.tracks);
            if let Some((id, sort)) = sort {
                let chosen = sort_menu(ui, slot(pill, 1.0), sort);
                if chosen != sort {
                    me.send(Message::SetPlaylistSort(id, chosen));
                }
            }
            let search = rect(area.max.x - SEARCH, area.min.y, SEARCH, MAC_BUTTON);
            ui.row_in_rect("page-search", search, |ui| {
                let hint = match app.screen {
                    Screen::Playlist(_) => tr("Search in Playlist"),
                    _ => tr("Search"),
                };
                let field = ui.add(
                    TextEdit::new(&mut me.playlist_view.query)
                        .hint(hint)
                        .search()
                        .style(TextStyle::new(13.0))
                        .width(SEARCH),
                );
                me.text_editing |= field.focused;
            });
        });
    }
}

/// The place of a button in a pill of them.
pub(in crate::glass) fn slot(pill: Rect, index: f32) -> Rect {
    let corner = pill.min + vec2(MAC_BUTTON * index, 0.0);
    Rect::from_min_size(corner, Vec2::splat(MAC_BUTTON))
}

/// The glass under the controls of the bar.
pub(in crate::glass) fn plate(ui: &mut Ui, area: Rect) {
    let mut glass = Glass::new(area, Corner::Capsule, ui.ctx.theme.regular);
    glass.darkness = Some(ui.surface.darkness());
    ui.painter().glass(&glass);
}

pub(in crate::glass) fn button(ui: &mut Ui, area: Rect, icon: Icon, name: &str) -> Response {
    let id = ui.make_id(("page-bar", name));
    let response = ui.interact(id, area, Sense::Click);
    let ink = ui.surface.text_color();
    header_control(ui, &response, Role::Button, name);
    if response.hovered {
        ui.painter()
            .fill(area.shrink(3.0), Corner::Capsule, ink.alpha(0.1));
        tooltip(ui.ctx, id, area, name);
    }
    ui.painter().icon(area.center(), 18.0, icon, ink);
    ui.focus_ring(id, area, Corner::Capsule);
    response
}

/// The three lines that open the orders of a playlist. The one in use turns
/// around when it is chosen again.
fn sort_menu(ui: &mut Ui, area: Rect, sort: PlaylistSort) -> PlaylistSort {
    let mut chosen = sort;
    let mut button = button(ui, area, Icon::Filter, tr("Sort"));
    button.secondary_clicked |= button.clicked;
    let menu = button.id.with("ctx");
    context_menu(ui.ctx, &button, 200.0, |ui| {
        for (index, name) in [tr("Added"), tr("Title"), tr("Artist")]
            .into_iter()
            .enumerate()
        {
            let active = index == sort.index();
            let mut row = MenuItem::new(name);
            if active {
                row = row.icon(match sort.descending {
                    true => Icon::ChevronDown,
                    false => Icon::ChevronUp,
                });
            }
            if ui.add(row).clicked() {
                if active {
                    chosen.descending = !sort.descending;
                } else {
                    chosen.key = PlaylistSort::key_at(index);
                }
                ui.ctx.set_popup(menu, false);
            }
        }
    });
    chosen
}

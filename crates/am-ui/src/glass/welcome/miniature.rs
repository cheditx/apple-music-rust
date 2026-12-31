//! The home of the app in small, light or dark, with the measures, the icons and
//! the words it really has.

use rust_glass::prelude::*;

use crate::glass::{icons, sidebar_icons, traffic_lights};
use crate::theme::{colors, SIDEBAR_WIDTH};
use crate::top_albums::TopAlbum;
use crate::tr;

/// Largest width of the picture, in points, and its height for that width.
pub(super) const LARGEST: f32 = 268.0;
pub(super) const TALL: f32 = 0.78;
/// Size of the window it shows, in points of the app.
const WINDOW: Vec2 = vec2(640.0, 640.0 * TALL);
/// Where the content begins, and the sides of its covers.
const LEFT: f32 = SIDEBAR_WIDTH + 34.0;
const COVER: f32 = 150.0;
const GAP: f32 = 17.0;
/// Covers in a row, the last one cut by the window.
const ROW: usize = 3;
pub(super) const COVERS: usize = 2 * ROW;

/// A cover, or its empty place while there is none.
pub(super) struct Cover<'a> {
    pub(super) album: Option<&'a TopAlbum>,
    pub(super) image: Option<ImageId>,
    /// How far the image has come in, from 0 to 1.
    pub(super) shown: f32,
}

/// Radius of the corners of a picture this wide.
pub(super) fn corner(width: f32) -> f32 {
    26.0 * width / WINDOW.x
}

/// The app in `area`, light from the left edge up to `split` and dark after it.
pub(super) fn draw(ui: &mut Ui, area: Rect, split: f32, covers: &[Cover]) {
    let window = |dark| Window {
        area,
        scale: area.width() / WINDOW.x,
        dark,
        covers,
    };
    let corner = corner(area.width());
    let below = area.translate(vec2(0.0, 4.0));
    ui.painter().shadow(below, corner, 12.0, Color::black(0.16));
    let clip = ui.clip;
    // The dark half continues under the light one, so no gap shows.
    if split < 1.0 {
        ui.clip = clip.intersect(area);
        window(true).draw(ui, corner);
    }
    if split > 0.0 {
        let density = ui.ctx.pixels_per_point;
        let middle = ((area.min.x + area.width() * split) * density).round() / density;
        ui.clip = clip.intersect(Rect {
            min: area.min,
            max: vec2(middle, area.max.y),
        });
        window(false).draw(ui, corner);
    }
    ui.clip = clip;
    let edge = Color::hex(0x808080).fade(0.35);
    ui.painter().stroke(area, corner, 1.0, edge);
}

struct Window<'a> {
    area: Rect,
    /// Points on screen for one of the app.
    scale: f32,
    dark: bool,
    covers: &'a [Cover<'a>],
}

impl Window<'_> {
    fn pick(&self, light: u32, dark: u32) -> Color {
        Color::hex(if self.dark { dark } else { light })
    }

    fn at(&self, x: f32, y: f32) -> Vec2 {
        self.area.min + vec2(x, y) * self.scale
    }

    fn place(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            min: self.at(x, y),
            max: self.at(x + width, y + height),
        }
    }

    fn cover(&self, index: usize) -> Rect {
        let (row, column) = (index / ROW, index % ROW);
        let x = LEFT + column as f32 * (COVER + GAP);
        self.place(x, 152.0 + row as f32 * 250.0, COVER, COVER)
    }

    /// Words from `x`, centred on the line `y`.
    fn words(&self, ui: &mut Ui, x: f32, y: f32, words: &str, style: TextStyle, color: Color) {
        let words = ui.layout_text(words, &style);
        let origin = self.area.min;
        let from = origin + vec2(x, y - words.size.y * 0.5);
        ui.painter()
            .text_scaled(from, &words, color, self.scale, origin);
    }

    fn draw(&self, ui: &mut Ui, corner: f32) {
        let mut painter = ui.painter();
        let inside = painter.add_mask(self.area, corner, false, Default::default());
        painter.with_mask(inside, |painter| {
            painter.fill(self.area, 0.0, self.pick(0xFFFFFF, 0x1E1E1E));
            for (index, cover) in self.covers.iter().enumerate() {
                let place = self.cover(index);
                let round = 8.0 * self.scale;
                painter.fill(place, round, self.pick(0xE9E9EB, 0x2E2E30));
                let note = self.pick(0xBFBFC4, 0x58585C);
                painter.icon(place.center(), 52.0 * self.scale, Icon::Music, note);
                if let Some(image) = cover.image {
                    let whole = rect(0.0, 0.0, 1.0, 1.0);
                    painter.image(place, round, image, whole, Color::white(cover.shown));
                }
            }
            let sidebar = self.place(0.0, 0.0, SIDEBAR_WIDTH, WINDOW.y);
            painter.fill(sidebar, 0.0, self.pick(0xEDEDED, 0x252525));
        });
        self.sidebar(ui);
        self.home(ui);
        self.player(ui);
    }

    fn sidebar(&self, ui: &mut Ui) {
        let line = self.pick(0xD1D1D6, 0x3A3A3E);
        let foot = WINDOW.y - 57.0;
        let mut painter = ui.painter();
        painter.fill(
            self.place(SIDEBAR_WIDTH - 1.0, 0.0, 1.0, WINDOW.y),
            0.0,
            line,
        );
        painter.fill(self.place(0.0, foot, SIDEBAR_WIDTH, 1.0), 0.0, line);
        painter.fill(
            self.place(10.0, 86.0, 188.0, 32.0),
            8.0 * self.scale,
            self.pick(0xD5D5D5, 0x3F3F3F),
        );
        let buttons = traffic_lights::GROUP;
        for (index, color) in traffic_lights::COLORS.into_iter().enumerate() {
            let x = buttons.min.x + buttons.width() * (index as f32 + 0.5) / 3.0;
            let button = self.place(x - 7.0, buttons.center().y - 7.0, 14.0, 14.0);
            painter.fill(button, Corner::Capsule, Color::hex(color));
        }

        let ink = self.pick(0x202027, 0xF2F2F4);
        let section = TextStyle::new(11.0).weight(Weight::Semibold);
        let quiet = self.pick(0x76767F, 0xACACAC);
        self.words(ui, 17.0, 204.0, tr("Library"), section, quiet);
        for (icon, name, y) in [
            (Icon::Search, tr("Search"), 70.0),
            (Icon::Home, tr("Home"), 102.0),
            (Icon::Grid, tr("New"), 134.0),
            (Icon::Radio, tr("Radio"), 166.0),
            (Icon::Calendar, tr("Recently Added"), 230.0),
            (Icon::User, tr("Artists"), 262.0),
            (Icon::Layers, tr("Albums"), 294.0),
            (Icon::Music, tr("Songs"), 326.0),
            (Icon::Heart, tr("Favourites"), 358.0),
            (Icon::Eye, tr("History"), 390.0),
            (Icon::Window, tr("Local Songs"), 422.0),
        ] {
            let center = self.at(37.5, y);
            sidebar_icons::draw_scaled(ui, center, icon, colors::SYSTEM_BLUE, self.scale);
            let style = TextStyle::new(13.0).truncate(SIDEBAR_WIDTH - 70.0);
            let style = match icon {
                Icon::Home => style.weight(Weight::Semibold),
                _ => style,
            };
            self.words(ui, 55.5, y, name, style, ink);
        }
        let photo = self.place(18.0, foot + 14.5, 28.0, 28.0);
        let mut painter = ui.painter();
        painter.fill(photo, Corner::Capsule, self.pick(0xD9D9DC, 0x47474A));
        painter.icon(photo.center(), 17.0 * self.scale, Icon::User, quiet);
        let account = TextStyle::new(13.0).weight(Weight::Semibold);
        self.words(ui, 53.0, foot + 28.5, tr("Account"), account, ink);
    }

    fn home(&self, ui: &mut Ui) {
        let ink = self.pick(0x000000, 0xFFFFFF);
        let title = TextStyle::new(34.0).weight(Weight::Bold);
        self.words(ui, LEFT, 72.0, tr("Home"), title, ink);
        let shelf = TextStyle::new(15.0).weight(Weight::Semibold);
        self.words(ui, LEFT, 127.0, tr("Recently Added"), shelf, ink);
        self.words(ui, LEFT, 377.0, tr("Albums"), shelf, ink);
        for (index, cover) in self.covers.iter().take(ROW).enumerate() {
            let x = LEFT + index as f32 * (COVER + GAP);
            let style = TextStyle::new(13.0).truncate(COVER);
            let quiet = self.pick(0x77777D, 0x9A9A9F);
            match cover.album {
                Some(album) => {
                    self.words(ui, x, 317.0, &album.title, style, ink);
                    self.words(ui, x, 335.0, &album.artist, style, quiet);
                }
                None => {
                    let empty = self.pick(0xE9E9EB, 0x2E2E30);
                    for (y, width) in [(312.0, 0.7), (328.0, 0.45)] {
                        let line = self.place(x, y, COVER * width, 9.0);
                        ui.painter().fill(line, Corner::Capsule, empty);
                    }
                }
            }
        }
    }

    fn player(&self, ui: &mut Ui) {
        let (left, middle) = (SIDEBAR_WIDTH + 18.0, WINDOW.y - 47.0);
        let width = WINDOW.x - 18.0 - left;
        let bar = self.place(left, middle - 27.0, width, 54.0);
        let mut painter = ui.painter();
        painter.shadow(bar, Corner::Capsule, 16.0 * self.scale, Color::black(0.2));
        painter.fill(
            bar,
            Corner::Capsule,
            self.pick(0xFAFAFA, 0x37373A).fade(0.94),
        );
        let edge = self.pick(0xDCDCDF, 0x58585B);
        painter.stroke(bar, Corner::Capsule, 1.0 * self.scale, edge);

        let ink = self.pick(0x1D1D1F, 0xF2F2F4);
        for (icon, x, width) in [
            (&icons::SHUFFLE, 28.0, 29.0),
            (&icons::PREVIOUS, 60.0, 27.0),
            (&icons::PLAY, 93.0, 34.0),
            (&icons::NEXT, 125.0, 27.0),
            (&icons::REPEAT, 157.0, 29.0),
        ] {
            icon.draw_width(ui, self.at(left + x, middle), ink, width * self.scale);
        }
        let Some((album, image)) = self
            .covers
            .first()
            .and_then(|cover| cover.album.zip(cover.image))
        else {
            return;
        };
        let art = self.place(left + 184.0, middle - 18.0, 34.0, 34.0);
        let whole = rect(0.0, 0.0, 1.0, 1.0);
        let shown = Color::white(self.covers[0].shown);
        ui.painter()
            .image(art, 5.0 * self.scale, image, whole, shown);
        let style = TextStyle::new(13.0).truncate(width - 226.0 - 24.0);
        let x = left + 226.0;
        self.words(
            ui,
            x,
            middle - 10.0,
            &album.title,
            style.weight(Weight::Semibold),
            ink,
        );
        let quiet = self.pick(0x6C6C72, 0xB0B0B5);
        self.words(ui, x, middle + 7.0, &album.artist, style, quiet);
    }
}

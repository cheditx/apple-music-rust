//! What is behind the page: its color, the light of the round portrait or the
//! picture as wide as the page. Measured on the app of iOS 27 in a large
//! window, over the pages of eighteen artists.

use am_applemusic::artist::Wide;
use rust_glass::paint::Feather;

use super::*;
use crate::theme::BEYOND;

/// How much of the blurred portrait goes over the color of the page.
const LIGHT: f32 = 0.42;
/// The middle of the portrait, which alone lights the page.
const MIDDLE: Rect = Rect {
    min: Vec2 { x: 0.25, y: 0.25 },
    max: Vec2 { x: 0.75, y: 0.75 },
};
/// Share of the wide picture that ends in the color of the page.
const FADE: f32 = 0.5;
/// The part of it under the logo and the buttons is out of focus: from this far
/// above its end, over the first points of which it gets there.
const HAZE: f32 = 232.0;
const FOCUS: f32 = 44.0;
const HAZE_BLUR: f32 = 22.0;

/// The part of an image of this `ratio` that fills `area`, from its top.
fn filling(area: Rect, ratio: f32) -> Rect {
    let room = area.width() / area.height();
    if ratio > room {
        let share = room / ratio;
        rect((1.0 - share) * 0.5, 0.0, share, 1.0)
    } else {
        rect(0.0, 0.0, 1.0, ratio / room)
    }
}

/// Width over height, as Apple tells it.
pub(super) fn ratio(artwork: &am_core::Artwork) -> f32 {
    let side = |side: Option<u32>| side.unwrap_or(1).max(1) as f32;
    side(artwork.width) / side(artwork.height)
}

fn each(color: Color, change: impl Fn(f32) -> f32) -> Color {
    let channel = |value: f32| change(value).clamp(0.0, 1.0);
    Color::rgb(channel(color.r), channel(color.g), channel(color.b))
}

/// The color of the page from that of a picture. White words go on it: a dark
/// one is kept, and a light one loses the same from red, green and blue.
fn paper(given: Color) -> Color {
    let most = given.r.max(given.g).max(given.b);
    let least = given.r.min(given.g).min(given.b);
    let lightness = (most + least) * 0.5;
    let kept = lightness.min(0.18 + 0.36 * lightness).min(0.4);
    each(given, |value| value - (lightness - kept))
}

/// What is written second. In a large window it is light added to the color of
/// the page, which keeps its hue, and not a white that lets it through.
pub(super) fn soft(page: Page) -> Color {
    if page.mac {
        each(page.paper, |value| value + 0.52)
    } else {
        page.soft()
    }
}

/// The mean color of the middle of a blurred portrait.
pub(in crate::glass) fn middle(soft: &image::RgbaImage) -> Color {
    let (width, height) = soft.dimensions();
    let part = image::imageops::crop_imm(soft, width / 4, height / 4, width / 2, height / 2);
    let mut sum = [0.0_f32; 3];
    let mut count = 0.0_f32;
    for (_, _, pixel) in image::GenericImageView::pixels(&*part) {
        for (sum, value) in sum.iter_mut().zip(pixel.0) {
            *sum += f32::from(value) / 255.0;
        }
        count += 1.0;
    }
    let [r, g, b] = sum.map(|sum| sum / count.max(1.0));
    Color::rgb(r, g, b)
}

impl GlassApp {
    /// The color of a page in a large window, once its portrait is there.
    pub(super) fn artist_paper(&self, artist: &ArtistPage) -> Option<Color> {
        if let Some(wide) = &artist.wide {
            return Some(paper(Color::hex(wide.paper)));
        }
        let cover = self.cover(artist.portrait.as_ref()?)?;
        cover.middle.map(paper)
    }

    /// The light of the round portrait over the whole window.
    pub(super) fn portrait_ground(&self, ui: &mut Ui, artist: &ArtistPage, shown: f32) {
        let cover = artist.portrait.as_ref().and_then(|art| self.cover(art));
        let Some((cover, middle)) = cover.and_then(|cover| Some((cover, cover.middle?))) else {
            return;
        };
        let window = ui.ctx.screen.expand(BEYOND);
        let whole = paper(middle);
        // The light brings its own share of the color.
        let under = |whole: f32, light: f32| ((whole - LIGHT * light) / (1.0 - LIGHT)).max(0.0);
        let ground = Color::rgb(
            under(whole.r, middle.r),
            under(whole.g, middle.g),
            under(whole.b, middle.b),
        );
        let mut painter = ui.ctx.background();
        painter.fill(window, 0.0, ground.alpha(shown));
        if let Some(light) = cover.backdrop {
            painter.image(window, 0.0, light, MIDDLE, Color::white(LIGHT * shown));
        }
    }

    /// The picture as wide as the page, which ends in its own color. It goes on
    /// under the sidebar, mirrored, as Apple asks of the apps of a Mac.
    pub(super) fn wide_ground(&mut self, ui: &mut Ui, id: &str, wide: &Wide, area: Rect) {
        let still = self.large_artwork(Some(&wide.picture));
        let shown = head::appeared(ui, id, still.is_some());
        let window = ui.ctx.screen.expand(BEYOND);
        let paper = paper(Color::hex(wide.paper)).alpha(shown);
        ui.ctx.background().fill(window, 0.0, paper);
        // Out of sight the animation is not asked for, which stops it.
        if area.max.y <= 0.0 {
            return;
        }
        let film = wide
            .video
            .as_deref()
            .and_then(|video| self.motion_frame(ui.ctx, video, 1280));
        let shape = match film {
            Some(_) => 16.0 / 9.0,
            None => ratio(&wide.picture),
        };
        let Some(image) = film.or(still) else {
            return;
        };
        let part = filling(area, shape);
        // Of what is on one side of an edge, the picture on the other side.
        let mirror = |from: f32, to: f32, edge: f32| {
            let at =
                |x: f32| part.min.x + (2.0 * edge - x - area.min.x) / area.width() * part.width();
            let uv = rect(at(from), part.min.y, at(to) - at(from), part.height());
            (rect(from, area.min.y, to - from, area.height()), uv)
        };
        let sides = [
            mirror(window.min.x, area.min.x, area.min.x),
            mirror(area.max.x, window.max.x, area.max.x),
        ];
        let mut painter = ui.ctx.background();
        let feather = Feather {
            bottom: area.height() * FADE,
            ..Feather::default()
        };
        let whole = rect(window.min.x, area.min.y, window.width(), area.height());
        let mask = painter.add_mask(whole, 0.0, false, feather);
        painter.with_mask(mask, |painter| {
            let color = Color::white(shown);
            painter.image(area, 0.0, image, part, color);
            for (side, uv) in sides {
                painter.image(side, 0.0, image, uv, color);
            }
        });
        let haze = rect(window.min.x, area.max.y - HAZE, window.width(), HAZE);
        let feather = Feather {
            top: FOCUS,
            ..Feather::default()
        };
        let mask = painter.add_mask(haze, 0.0, false, feather);
        painter.with_mask(mask, |painter| painter.blur(haze, 0.0, HAZE_BLUR));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Apple gives, and what its app paints under the words.
    #[test]
    fn a_page_takes_the_color_of_the_app() {
        for (given, painted) in [
            (0x003c_0b0f, 0x003e_0b10),
            (0x001a_1f24, 0x001b_1e25),
            (0x0085_5539, 0x0071_4224),
            (0x0082_6953, 0x0069_503a),
            (0x0090_908e, 0x0062_6260),
            (0x00b0_a69f, 0x0071_655e),
            (0x00b0_b4ac, 0x0066_6962),
        ] {
            let (ours, theirs) = (paper(Color::hex(given)), Color::hex(painted));
            let away = (ours.r - theirs.r).abs().max((ours.b - theirs.b).abs());
            assert!(away < 0.025, "{given:06x}: {ours:?}, not {theirs:?}");
        }
    }

    #[test]
    fn the_middle_of_a_portrait_leaves_its_edges_out() {
        let portrait = image::RgbaImage::from_fn(64, 64, |x, y| {
            let inside = (16..48).contains(&x) && (16..48).contains(&y);
            image::Rgba(if inside { [102, 51, 0, 255] } else { [255; 4] })
        });
        let color = middle(&portrait);
        assert!((color.r - 0.4).abs() < 0.01 && color.b < 0.01, "{color:?}");
    }
}

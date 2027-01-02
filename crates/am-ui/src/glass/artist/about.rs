//! Artist information reads as a separate sheet. The sharp portrait leaves with the
//! text while its already blurred copy stays behind the whole reading surface.

use super::{ArtistPage, Page};
use crate::glass::playlists::long_date;
use crate::lang::tr;
use rust_glass::accessibility::Role;
use rust_glass::input::Key;
use rust_glass::paint::Feather;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::{scroll_offset, scroll_to, set_scroll_offset};

const SHEET: &str = "artist-about";
const SCROLL: &str = "artist-biography";
const RADIUS: f32 = 26.0;
const PHONE_RADIUS: f32 = 34.0;
// The standard modal reserves this much on every edge for dialog controls.
const DIALOG_INSET: f32 = 20.0;

#[derive(Clone, Copy, Default)]
struct State {
    shown: bool,
    open: bool,
    content: f32,
}

fn id() -> Id {
    Id::new(SHEET)
}

pub(super) fn visible(ctx: &mut Context) -> bool {
    ctx.get::<State>(id()).shown
}

fn value(field: &Option<String>) -> Option<&str> {
    field.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

pub(super) fn available(artist: &ArtistPage) -> bool {
    [&artist.bio, &artist.born, &artist.origin, &artist.genre]
        .into_iter()
        .any(|field| value(field).is_some())
}

// Once the 480-point reading panel and its margins no longer fit, attach
// it to the bottom edge like the phone's full-height sheet.
fn compact(width: f32) -> bool {
    width < 504.0
}

fn size(screen: Vec2, content: f32) -> Vec2 {
    if compact(screen.x) {
        let inset = (screen.y * 0.065).clamp(32.0, 56.0);
        return vec2(screen.x, (screen.y - inset).max(1.0));
    }
    // Leave some of the page in sight, but use more of a short window.
    let width = (screen.x - 24.0).clamp(80.0, 480.0);
    let limit = (screen.y * 0.8).max((screen.y - 64.0).min(720.0));
    let height = if content > 0.0 {
        content.min(limit)
    } else {
        limit
    };
    vec2(width, height.max(80.0))
}

/// On the phone the portrait color stands alone under white text. Lift all
/// channels together to keep the hue, limiting both perceived light and the
/// brightest channel. A saturated green would otherwise wash out the labels.
fn phone_paper(color: Color) -> Color {
    let (r, g, b) = (color.r, color.g, color.b);
    let light = (0.2126 * r * r + 0.7152 * g * g + 0.0722 * b * b).sqrt();
    let gain = (0.40 / light.max(0.14)).min(0.64 / r.max(g).max(b).max(0.01));
    Color::rgb(r * gain, g * gain, b * gain)
}

/// Returns whether the sheet still covers the page (including its closing
/// animation), and whether to dismiss it. The modal owns Escape and Tab focus.
pub(super) fn show(
    ctx: &mut Context,
    artist: &ArtistPage,
    colors: Page,
    portrait: Option<ImageId>,
    backdrop: Option<ImageId>,
    requested: bool,
) -> (bool, bool) {
    let mut state = ctx.get::<State>(id());
    let first = requested && !state.open;
    let mut open = requested;
    let mut close = false;
    state.shown = false;
    let screen = ctx.screen;
    let extent = size(screen.size(), if first { 0.0 } else { state.content });
    let phone = compact(screen.width());
    let draw = |ui: &mut Ui| {
        state.shown = true;
        // The sheet clip follows the finger and its native presentation spring.
        // On desktop the photo fills the centered dialog, including its padding.
        let (area, corners) = if phone {
            (
                ui.clip,
                Corner::Each([PHONE_RADIUS, PHONE_RADIUS, 0.0, 0.0]),
            )
        } else {
            ui.allocate(extent - Vec2::splat(2.0 * DIALOG_INSET));
            (
                Rect::from_center_size(screen.center(), extent),
                Corner::Radius(RADIUS),
            )
        };
        ui.clip = area;
        ui.mask = ui
            .painter()
            .add_mask(area, corners, false, Feather::default());
        let solid = ui.ctx.theme.increase_contrast || ui.ctx.theme.reduce_transparency;
        let paper = if phone && portrait.is_some() && ui.ctx.theme.dark && !solid {
            phone_paper(colors.paper)
        } else {
            colors.paper
        };
        ui.painter().fill(area, 0.0, paper);
        if let Some(image) = backdrop.filter(|_| !solid && !phone) {
            // A bright patch can span the full column even on a dark cover.
            let strength = if ui.ctx.theme.dark { 0.28 } else { 0.36 };
            let mut painter = ui.painter();
            let feather = Feather {
                top: 80.0,
                bottom: 80.0,
                ..Feather::default()
            };
            let fade = painter.add_mask(area, 0.0, false, feather);
            painter.with_mask(fade, |p| {
                p.image(
                    area,
                    0.0,
                    image,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::white(strength),
                );
            });
        }
        let old = state.content;
        state.content = ui.in_rect("reading", area, |ui| {
            if first {
                set_scroll_offset(ui, SCROLL, Vec2::ZERO);
            } else if requested {
                keyboard(ui, extent.y, old);
            }
            ScrollArea::new()
                .id(SCROLL)
                .bar_inset(2.0)
                .height(extent.y)
                .show(ui, |ui| {
                    let y = ui.next_pos().y;
                    let offset = area.min.y - y;
                    let top = portrait.map_or(if phone { 74.0 } else { 58.0 }, |image| {
                        photo(
                            ui,
                            image,
                            backdrop.filter(|_| phone && !solid),
                            area,
                            offset,
                        )
                    });
                    let pad = if phone { 18.0 } else { extent.x / 16.0 };
                    let text = rect(area.min.x + pad, y + top, extent.x - 2.0 * pad, 1.0e5);
                    // The compact glass button can float over the scrolling text.
                    // The plain desktop mark needs the corner clear.
                    let feather = Feather {
                        top: if phone { 8.0 } else { 24.0 },
                        bottom: if phone { 10.0 } else { 36.0 },
                        ..Feather::default()
                    };
                    let mut readable = area;
                    if !phone {
                        readable.min.y += 34.0;
                    }
                    ui.mask = ui.painter().add_mask(readable, 0.0, false, feather);
                    let (_, used) = ui.in_rect_sized("copy", text, |ui| {
                        copy(ui, artist, colors.ink);
                    });
                    let height = top + used.y + 44.0;
                    ui.space(height);
                    height
                })
        });
        if (size(screen.size(), state.content).y - extent.y).abs() > 0.5 {
            ui.ctx.request_relayout();
        }
        close = close_button(ui, area)
            || (!phone
                && ui.ctx.input.released
                && !area.contains(ui.ctx.input.press_origin)
                && ui.ctx.input.pointer.is_some_and(|p| !area.contains(p)))
            || (ui.ctx.input.modifiers.alt && ui.ctx.input.take_key(Key::Left));
    };
    if phone {
        Sheet::new(SHEET)
            .size(extent.x, extent.y)
            .gap(0.0)
            .corner(PHONE_RADIUS)
            .opaque()
            .show(ctx, &mut open, draw);
    } else {
        modal(ctx, id(), &mut open, extent.x, draw);
    }
    state.open = requested;
    ctx.set(id(), state);
    (state.shown, requested && (close || !open))
}

fn keyboard(ui: &mut Ui, height: f32, content: f32) {
    let end = (content - height).max(0.0);
    let page = (height - 72.0).max(40.0);
    let keys = &mut ui.ctx.input;
    let delta = if keys.take_key(Key::Down) {
        40.0
    } else if keys.take_key(Key::Up) {
        -40.0
    } else if keys.take_key(Key::PageDown) {
        page
    } else if keys.take_key(Key::PageUp) {
        -page
    } else if keys.take_key(Key::Home) {
        -content
    } else if keys.take_key(Key::End) {
        content
    } else {
        return;
    };
    let target = vec2(0.0, (scroll_offset(ui, SCROLL).y + delta).clamp(0.0, end));
    if ui.ctx.theme.reduce_motion {
        set_scroll_offset(ui, SCROLL, target);
    } else {
        scroll_to(ui, SCROLL, target);
    }
}

fn photo(ui: &mut Ui, image: ImageId, soft: Option<ImageId>, area: Rect, offset: f32) -> f32 {
    let side = area.width();
    let phone = compact(ui.ctx.screen.width());
    let name_at = if phone { 0.855 } else { 0.68 };
    let top = (side * name_at).min(ui.ctx.screen.height() * 0.52);
    let alpha = (1.0 - offset / (top * 0.60)).clamp(0.0, 1.0);
    if alpha > 0.0 {
        let image_area = rect(area.min.x, area.min.y - offset, side, side);
        let fade = Feather {
            bottom: top * if phone { 0.43 } else { 0.50 },
            ..Feather::default()
        };
        let scrim = if ui.ctx.theme.dark {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let mut painter = ui.painter();
        // Only a soft trace of the portrait continues behind the name. The
        // compact biography scrolls onto the artist's uninterrupted color.
        if let Some(soft) = soft {
            let tail = Rect::from_min_size(image_area.min, vec2(side, top * 1.23));
            let feather = Feather {
                bottom: top * 0.4,
                ..Feather::default()
            };
            let mask = painter.add_mask(tail, 0.0, false, feather);
            painter.with_mask(mask, |p| {
                p.image(
                    tail,
                    0.0,
                    soft,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::white(0.25 * alpha),
                );
            });
        }
        let mask = painter.add_mask(
            rect(image_area.min.x, image_area.min.y, side, top * 1.11),
            0.0,
            false,
            fade,
        );
        painter.with_mask(mask, |p| {
            p.image(
                image_area,
                0.0,
                image,
                rect(0.0, 0.0, 1.0, 1.0),
                Color::white(alpha),
            );
        });
        if phone {
            return top;
        }
        // The close mark stays in the corner as the image moves underneath it.
        // Keep its contrast local so the rest of the portrait is untouched.
        let corner = Rect::from_min_size(area.min, vec2(128.0, 104.0));
        let fade = Feather {
            right: 88.0,
            bottom: 68.0,
            ..Feather::default()
        };
        let shade = painter.add_mask(corner, 0.0, false, fade);
        painter.with_mask(shade, |p| {
            p.fill(corner, 0.0, scrim.alpha(0.46 * alpha));
        });
    }
    top
}

fn close_button(ui: &mut Ui, area: Rect) -> bool {
    let phone = compact(ui.ctx.screen.width());
    let inset = if phone {
        vec2(15.5, 15.5)
    } else {
        vec2(7.0, 3.0)
    };
    let button = Rect::from_min_size(area.min + inset, Vec2::splat(44.0));
    let id = ui.make_id("close");
    let response = ui.interact(id, button, Sense::Click);
    if let Some(node) = ui.access(id, Role::Button, button) {
        node.label(tr("Close"));
    }
    ui.focusable(id);
    if response.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), response.hovered, Tuning::SNAP);
    let press = ui
        .ctx
        .animate_bool(id.with("press"), response.held, Tuning::PRESS);
    let circle = button.shrink(if phone { 2.0 + press } else { 5.0 + press });
    let ink = if phone {
        let mut glass = Glass::new(circle, Corner::Capsule, ui.ctx.theme.regular);
        let surface = ui
            .ctx
            .prepare_glass(id.with("material"), &mut glass, true)
            .surface();
        ui.painter().glass(&glass);
        surface.text_color()
    } else if ui.ctx.theme.dark {
        Color::WHITE
    } else {
        Color::BLACK
    };
    ui.painter().fill(
        circle,
        Corner::Capsule,
        ink.alpha(0.12 * hover + 0.08 * press),
    );
    let symbol = if phone { 27.0 } else { 32.0 };
    ui.painter()
        .icon_with_stroke(button.center(), symbol - 2.0 * press, Icon::Close, ink, 1.6);
    ui.focus_ring(id, circle, Corner::Capsule);
    response.clicked()
}

fn heading(ui: &mut Ui, title: &str, size: f32, ink: Color) {
    let width = ui.available_width();
    let layout = ui.layout_text(
        title,
        &TextStyle::new(size).weight(Weight::Bold).wrap(width),
    );
    let area = ui.allocate(vec2(width, layout.size.y));
    ui.painter().text(area.min, &layout, ink);
    let id = ui.next_id();
    if let Some(node) = ui.access(id, Role::Heading, area) {
        node.label(title);
    }
}

fn copy(ui: &mut Ui, artist: &ArtistPage, ink: Color) {
    ui.spacing = 0.0;
    let phone = compact(ui.ctx.screen.width());
    heading(ui, &artist.name, if phone { 30.0 } else { 26.0 }, ink);
    let born = value(&artist.born);
    let from = value(&artist.origin);
    let date = born.and_then(long_date);
    let label = ink.alpha(if ui.ctx.theme.dark { 0.9 } else { 0.8 });
    if born.is_some() || from.is_some() {
        ui.space(10.0);
        let start = ui.next_pos();
        let width = ui.available_width();
        let half = (width - 20.0) * 0.5;
        let split = born.is_some() && from.is_some() && half >= 136.0;
        let mut bottom = start.y;
        let mut facts = [(tr("Born"), date.as_deref().or(born)), (tr("From"), from)];
        if phone {
            facts.reverse();
        }
        for (key, text) in facts {
            let Some(text) = text else { continue };
            let second = bottom > start.y;
            let x = if split && second {
                start.x + half + 20.0
            } else {
                start.x
            };
            let y = if !split && second {
                bottom + 10.0
            } else {
                start.y
            };
            let area = rect(x, y, if split { half } else { width }, 1.0e5);
            let (_, used) = ui.in_rect_sized(key, area, |ui| {
                ui.spacing = 1.0;
                ui.styled_text(key, TextStyle::new(13.0), label);
                let style = TextStyle::new(if phone { 15.5 } else { 13.0 });
                // Prefer a break before the final part of a long place name
                // over splitting it between the two lines.
                let place = if phone
                    && key == tr("From")
                    && ui.layout_text(text, &style).size.x > ui.available_width()
                {
                    text.rsplit_once(", ")
                        .map(|(city, country)| format!("{city},\n{country}"))
                } else {
                    None
                };
                let shown = ui.styled_text(place.as_deref().unwrap_or(text), style, ink);
                if place.is_some() && ui.ctx.accessibility() {
                    ui.ctx.access_label(shown.id, text);
                }
            });
            bottom = bottom.max(y + used.y);
        }
        ui.space(bottom - start.y);
    }
    if let Some(genre) = value(&artist.genre) {
        ui.space(12.0);
        ui.styled_text(tr("Genre"), TextStyle::new(13.0), label);
        ui.space(if phone { 6.0 } else { 4.0 });
        if phone {
            ui.styled_text(genre, TextStyle::new(12.0).weight(Weight::Medium), ink);
        } else {
            let width = (ui.available_width() - 22.0).max(1.0);
            let text = ui.layout_text(
                genre,
                &TextStyle::new(12.0).weight(Weight::Semibold).wrap(width),
            );
            let pill = ui.allocate(text.size + vec2(22.0, 8.0));
            ui.painter().fill(pill, Corner::Capsule, Color::black(0.12));
            ui.painter()
                .stroke(pill.shrink(0.5), Corner::Capsule, 1.0, ink.alpha(0.16));
            ui.painter().text(pill.min + vec2(11.0, 4.0), &text, ink);
            if let Some(node) = ui.access(ui.make_id("genre"), Role::Label, pill) {
                node.label(genre);
            }
        }
    }
    if let Some(bio) = value(&artist.bio) {
        ui.space(34.0);
        heading(ui, tr("About"), if phone { 18.0 } else { 17.0 }, ink);
        ui.space(10.0);
        // Keep paragraphs individually readable by assistive technology. A
        // paragraph wholly outside the scroll view also skips glyph painting.
        for (i, paragraph) in bio
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .enumerate()
        {
            if i > 0 {
                ui.space(if phone { 22.0 } else { 20.0 });
            }
            let size = if phone { 16.0 } else { 15.5 };
            let body = if phone && !ui.ctx.theme.increase_contrast {
                ink.alpha(0.94)
            } else {
                ink
            };
            ui.styled_text(paragraph, TextStyle::new(size), body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::input::Event;

    #[test]
    fn short_notes_fit_and_long_stories_keep_a_readable_measure() {
        for (w, h) in [
            (504., 480.),
            (700., 844.),
            (1280., 720.),
            (2560., 1080.),
            (3840., 1080.),
        ] {
            let screen = vec2(w, h);
            let extent = size(screen, 2400.);
            assert!(extent.x <= 480. && extent.x <= w - 24.);
            assert!(extent.y < h && extent.y >= 0.8 * h);
            assert_eq!(size(screen, 164.).y, 164.);
        }
        let reference = size(vec2(2560., 1392.), 1500.);
        assert_eq!(reference.x, 480.);
        assert!((reference.y - 1113.6).abs() < 0.01);
    }

    #[test]
    fn empty_catalog_fields_do_not_offer_an_empty_sheet() {
        let mut artist = ArtistPage {
            bio: Some(" \n ".into()),
            ..Default::default()
        };
        assert!(!available(&artist));
        artist.genre = Some(" Soul ".into());
        assert!(available(&artist));
        assert_eq!(value(&artist.genre), Some("Soul"));
    }

    fn frame(
        ctx: &mut Context,
        artist: &ArtistPage,
        screen: Vec2,
        open: bool,
        input: &[Event],
    ) -> bool {
        let time = ctx.time + 1.0 / 24.0;
        ctx.begin_frame(screen, 1., time, input);
        let colors = Page {
            paper: Color::BLACK,
            ink: Color::WHITE,
        };
        let (_, close) = show(ctx, artist, colors, None, None, open);
        ctx.end_frame();
        close
    }

    fn bounds(ctx: &Context, label: &str) -> Rect {
        ctx.access_nodes()
            .iter()
            .find(|node| node.label == label)
            .unwrap()
            .rect
    }

    #[test]
    fn biography_scrolls_without_moving_close_and_reopens_at_the_top() {
        let mut ctx = Context::new();
        ctx.set_accessibility(true);
        ctx.theme.reduce_motion = true;
        let artist = ArtistPage {
            name: "Studio Aurora".into(),
            bio: Some("One long paragraph of text for this artist. ".repeat(60)),
            origin: Some("Turin, Italy".into()),
            ..Default::default()
        };
        let narrow = vec2(390., 480.);
        for _ in 0..24 {
            frame(&mut ctx, &artist, narrow, true, &[]);
        }
        let title = bounds(&ctx, &artist.name);
        let close = bounds(&ctx, tr("Close"));
        assert!(ctx
            .access_nodes()
            .iter()
            .any(|n| n.role == Role::Button && n.focusable && n.label == tr("Close")));
        assert!(!ctx
            .access_nodes()
            .iter()
            .any(|n| n.label == tr("Born") || n.label == tr("Genre")));
        assert!(!frame(
            &mut ctx,
            &artist,
            narrow,
            true,
            &[Event::Key(Key::End)]
        ));
        assert!(bounds(&ctx, &artist.name).min.y < title.min.y - 100.);
        assert_eq!(bounds(&ctx, tr("Close")), close);
        assert!(frame(
            &mut ctx,
            &artist,
            narrow,
            true,
            &[Event::Key(Key::Escape)]
        ));
        for _ in 0..48 {
            frame(&mut ctx, &artist, narrow, false, &[]);
        }
        assert!(!visible(&mut ctx));
        assert!(!ctx.wants_repaint());
        for _ in 0..24 {
            frame(&mut ctx, &artist, narrow, true, &[]);
        }
        assert_eq!(bounds(&ctx, &artist.name), title);
        frame(&mut ctx, &artist, narrow, true, &[Event::Key(Key::Tab)]);
        assert!(frame(
            &mut ctx,
            &artist,
            narrow,
            true,
            &[Event::Key(Key::Enter)]
        ));
    }

    #[test]
    fn a_click_in_the_text_stays_open_but_close_and_the_scrim_dismiss() {
        let mut ctx = Context::new();
        ctx.set_accessibility(true);
        let artist = ArtistPage {
            name: "Studio Aurora".into(),
            bio: Some("A first paragraph.\n\nA second paragraph.".into()),
            ..Default::default()
        };
        let screen = vec2(1280., 720.);
        for _ in 0..24 {
            frame(&mut ctx, &artist, screen, true, &[]);
        }
        let inside = bounds(&ctx, "A second paragraph.").center();
        let close = bounds(&ctx, tr("Close")).center();
        for (point, dismiss) in [(inside, false), (close, true), (vec2(16., 16.), true)] {
            frame(
                &mut ctx,
                &artist,
                screen,
                true,
                &[Event::PointerMoved(point)],
            );
            frame(&mut ctx, &artist, screen, true, &[Event::PointerDown]);
            assert_eq!(
                frame(&mut ctx, &artist, screen, true, &[Event::PointerUp]),
                dismiss
            );
        }
    }

    #[test]
    fn white_and_secondary_type_stay_readable_on_saturated_phone_colors() {
        let luminance = |color: Color| {
            let linear = |v: f32| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
        };
        for hue in 0..36 {
            for saturation in [0., 0.4, 0.8, 1.] {
                let surface = phone_paper(Color::from_hsv(hue as f32 / 36., saturation, 0.4));
                let label = surface.lerp(Color::WHITE, 0.9);
                assert!(
                    (luminance(label) + 0.05) / (luminance(surface) + 0.05) >= 4.5,
                    "{surface:?}"
                );
            }
        }
    }

    #[test]
    fn phone_uses_the_whole_width_and_follows_the_portrait_on_scroll() {
        let mut ctx = Context::new();
        ctx.set_accessibility(true);
        ctx.theme.reduce_motion = true;
        let screen = vec2(393.0, 853.0);
        let extent = size(screen, 2300.0);
        assert_eq!(extent.x, screen.x);
        assert!((screen.y - extent.y - 55.5).abs() < 0.5);
        let image = ctx.add_image(1, 1, vec![210, 132, 164, 255]);
        let artist = ArtistPage {
            name: "Studio Aurora".into(),
            born: Some("1995-10-21".into()),
            origin: Some("A harbour in northern England".into()),
            genre: Some("Soul".into()),
            bio: Some("A paragraph for the long biography. ".repeat(100)),
            ..Default::default()
        };
        let step = |ctx: &mut Context, events: &[Event]| {
            let time = ctx.time + 1.0 / 24.0;
            ctx.begin_frame(screen, 1.5, time, events);
            let page = Page {
                paper: Color::BLACK,
                ink: Color::WHITE,
            };
            let (_, close) = show(ctx, &artist, page, Some(image), Some(image), true);
            ctx.end_frame();
            close
        };
        for _ in 0..30 {
            step(&mut ctx, &[]);
        }
        let title = bounds(&ctx, &artist.name);
        assert!((title.min.x - 18.).abs() < 0.5 && (title.min.y - 391.).abs() < 2.);
        let close = bounds(&ctx, tr("Close"));
        assert_eq!(close.size(), vec2(44., 44.));
        assert!((close.center().x - 37.5).abs() < 0.5);
        let from = bounds(&ctx, tr("From"));
        let born = bounds(&ctx, tr("Born"));
        assert!(from.min.x < born.min.x && (from.min.y - born.min.y).abs() < 0.1);
        assert_eq!(bounds(&ctx, "Soul").min.x, from.min.x);
        step(&mut ctx, &[Event::Key(Key::PageDown)]);
        assert!(bounds(&ctx, &artist.name).max.y < 0.);
        assert_eq!(bounds(&ctx, tr("Close")), close);
        step(
            &mut ctx,
            &[Event::PointerMoved(close.center()), Event::PointerDown],
        );
        assert!(step(&mut ctx, &[Event::PointerUp]));
    }

    #[test]
    fn very_narrow_windows_stack_both_artist_facts() {
        let mut ctx = Context::new();
        ctx.set_accessibility(true);
        let artist = ArtistPage {
            name: "Studio Aurora".into(),
            origin: Some("A long place name taking more than one line".into()),
            born: Some("1982".into()),
            ..Default::default()
        };
        for _ in 0..30 {
            frame(&mut ctx, &artist, vec2(300., 500.), true, &[]);
        }
        assert!(
            bounds(&ctx, artist.origin.as_deref().unwrap()).max.y < bounds(&ctx, tr("Born")).min.y
        );
        assert_eq!(bounds(&ctx, "1982").min.x, 18.);
    }

    #[test]
    fn a_full_date_and_wrapped_place_leave_the_next_row_clear() {
        let mut ctx = Context::new();
        ctx.set_accessibility(true);
        let artist = ArtistPage {
            name: "Studio Aurora".into(),
            born: Some("1995-10-21".into()),
            origin: Some("A very long town name that takes more than a single line".into()),
            genre: Some("Soul".into()),
            ..Default::default()
        };
        for screen in [vec2(390., 700.), vec2(3440., 1440.)] {
            for _ in 0..3 {
                frame(&mut ctx, &artist, screen, true, &[]);
            }
            let date = bounds(&ctx, &long_date("1995-10-21").unwrap());
            let place = bounds(&ctx, artist.origin.as_deref().unwrap());
            if compact(screen.x) {
                assert!(place.max.x < date.min.x);
            } else {
                assert!(date.max.x < place.min.x);
            }
            assert!(place.max.y < bounds(&ctx, tr("Genre")).min.y);
            assert!(!ctx.access_nodes().iter().any(|n| n.label == tr("About")));
        }
    }
}

//! Small Liquid Glass widgets shared by the Apple Music screens.

use crate::lang::tr;
use rust_glass::accessibility::Role;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::theme::{colors, rounded, spacing, typography};

pub fn text(ui: &mut Ui, position: Vec2, value: &str, size: f32, weight: Weight, color: Color) {
    let layout = ui.layout_text(value, &TextStyle::new(size).weight(weight));
    ui.painter().text(position, &layout, color);
}

/// `value` cut with an ellipsis where it would pass `width`, in letters of
/// `size` points.
pub fn fitted(value: &str, width: f32, size: f32) -> String {
    let room = width / size.max(1.0);
    let mut used = 0.0;
    // Where to cut if the rest does not fit beside an ellipsis.
    let mut cut = 0;
    for (index, letter) in value.char_indices() {
        if used + advance('…') <= room {
            cut = index;
        }
        used += advance(letter);
        if used > room {
            return format!("{}…", value[..cut].trim_end());
        }
    }
    value.to_string()
}

/// Width of a letter as a share of its size, rounded up to the bold weights.
fn advance(letter: char) -> f32 {
    match letter {
        'i' | 'j' | 'l' | 'I' | '\'' | '’' | '.' | ',' | ':' | ';' | '|' | '!' | ' ' => 0.3,
        'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '-' | '/' | '·' => 0.4,
        'm' | 'M' | 'W' | '…' | '—' | '@' | '%' => 0.95,
        'w' => 0.8,
        'A'..='Z' | '&' => 0.72,
        // Combining marks take no room of their own.
        '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' => 0.0,
        // Chinese, Japanese, Korean and emoji fill a square.
        '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' => 1.05,
        '\u{ff00}'..='\u{ffef}' | '\u{1f000}'..='\u{3ffff}' => 1.3,
        _ => 0.6,
    }
}

pub fn cover(ui: &mut Ui, area: Rect, image: Option<ImageId>, radius: f32, dark: bool) {
    if let Some(image) = image {
        let source_aspect = 1.0_f32;
        let target_aspect = (area.width() / area.height().max(1.0)).max(0.01);
        let uv = if target_aspect > source_aspect {
            let visible = (source_aspect / target_aspect).min(1.0);
            let inset = (1.0 - visible) * 0.5;
            rect(0.0, inset, 1.0, visible)
        } else {
            let visible = (target_aspect / source_aspect).min(1.0);
            let inset = (1.0 - visible) * 0.5;
            rect(inset, 0.0, visible, 1.0)
        };
        ui.painter()
            .image(area, Corner::Radius(radius), image, uv, Color::WHITE);
    } else {
        ui.painter()
            .fill(area, Corner::Radius(radius), colors::grouped(dark));
        ui.painter().icon(
            area.center(),
            area.width().min(area.height()) * 0.32,
            Icon::Music,
            colors::secondary(dark),
        );
    }
}

fn accessible(ui: &mut Ui, response: &Response, label: &str, corner: Corner) {
    ui.ctx.focusable(response.id);
    if let Some(node) = ui.access(response.id, Role::Button, response.rect) {
        node.label(label);
    }
    if response.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    ui.focus_ring(response.id, response.rect, corner);
}

pub fn genre_tile(ui: &mut Ui, title: &str, color: Color, icon: Icon) -> Response {
    let width = ui.available_width();
    let height = (width / 1.75).clamp(88.0, 156.0);
    let response = ui.allocate_response(vec2(width, height), Sense::Click);
    accessible(ui, &response, title, Corner::Radius(rounded::TILE));
    let hover = ui.ctx.animate_bool(
        response.id.with("genre-hover"),
        response.hovered,
        Tuning::SNAP,
    );
    let area = response.rect.expand(hover * 1.5);
    ui.painter()
        .fill(area, Corner::Radius(rounded::TILE), color);
    ui.painter().icon(
        vec2(area.max.x - height * 0.30, area.min.y + height * 0.42),
        height * 0.92,
        icon,
        Color::white(0.18),
    );
    ui.painter().icon(
        vec2(area.max.x - height * 0.64, area.min.y + height * 0.18),
        height * 0.42,
        icon,
        Color::white(0.10),
    );
    let label = fitted(title, width - 32.0, typography::TILE_LABEL);
    text(
        ui,
        vec2(area.min.x + 14.0, area.max.y - 34.0),
        &label,
        typography::TILE_LABEL,
        Weight::Bold,
        colors::LABEL_ON_COLOR,
    );
    response
}

/// The two lines under the cover of a card, down to the next shelf.
pub const CARD_WORDS: f32 = 48.5;

pub fn album_card(
    ui: &mut Ui,
    title: &str,
    artist: &str,
    image: Option<ImageId>,
    dark: bool,
) -> Response {
    let width = ui.available_width();
    let response = ui.allocate_response(vec2(width, width + CARD_WORDS), Sense::Click);
    accessible(ui, &response, title, Corner::Radius(rounded::COVER));
    if !response.rect.intersects(&ui.clip) {
        return response;
    }
    // The page of an album can be dark in a light window.
    let dark = dark || on_dark(ui);
    let hover = ui.ctx.animate_bool(
        response.id.with("album-hover"),
        response.hovered,
        Tuning::SNAP,
    );
    let artwork = rect(response.rect.min.x, response.rect.min.y, width, width);
    cover(ui, artwork, image, rounded::COVER, dark);
    if hover > 0.01 {
        ui.painter().fill(
            artwork,
            Corner::Radius(rounded::COVER),
            Color::white(hover * 0.08),
        );
    }
    text(
        ui,
        response.rect.min + vec2(0.0, width + 10.0),
        &fitted(title, width, 12.0),
        12.0,
        Weight::Regular,
        colors::label(dark),
    );
    text(
        ui,
        response.rect.min + vec2(0.0, width + 30.0),
        &fitted(artist, width, 12.0),
        12.0,
        Weight::Regular,
        colors::secondary(dark),
    );
    response
}

/// What a track row shows.
pub struct TrackRow<'a> {
    pub show_added: bool,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub favourite: bool,
    pub duration: &'a str,
    pub info: &'a am_core::TrackInfo,
    /// The catalog badge, or the measured one of a local file.
    pub audio: Option<am_core::AudioBadge>,
    /// Upload state of a local track on its way to the cloud library.
    pub upload: Option<UploadBadge>,
    /// A complete offline copy is registered for this Apple track.
    pub downloaded: bool,
    /// Whether this is the current track and it is actually playing.
    pub playing: bool,
    /// The button of the queue stands before the dots.
    pub quick: bool,
}

/// The upload state of a local track, drawn where the duration sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadBadge {
    /// The file is on its way to Apple's servers: a spinning arc.
    Uploading,
    /// Apple took the track in: a settled check.
    Done,
}

/// How much is left of a song that cannot be played.
pub const UNAVAILABLE: f32 = 0.38;

/// Height of a row of songs with their cover, measured on Music for macOS 27.2.
pub const TRACK_ROW: f32 = 55.0;
/// The hairline between two of them.
pub const TRACK_DIVIDER: f32 = 1.0;
/// From the middle of a row to the middle of each of its two lines.
pub const LINES: f32 = 10.7;
/// The row of the song in the player, whose words are white.
pub const ACTIVE_ROW: Color = Color::hex(0x3478F6);
const STAR: Color = Color::hex(0xFFCC00);
const TITLES: f32 = 58.5;

/// Width from which the date a song was added has a column of its own.
const DATE_FROM: f32 = 680.0;

/// Whether the content under `ui` is dark, which the page of an album can be in
/// a light window.
pub fn on_dark(ui: &Ui) -> bool {
    ui.surface.darkness() > 0.5
}

/// The mark of a favourite song, before its row.
pub fn row_star(ui: &mut Ui, row: Rect) {
    let center = vec2(row.min.x - 14.0, row.center().y);
    ui.painter().icon(center, 14.0, Icon::Star, STAR);
}

/// Returns the row and whether the artist name was clicked. Its dots open the
/// menu of the secondary button.
pub fn track_row(
    ui: &mut Ui,
    row: &TrackRow<'_>,
    image: Option<ImageId>,
    active: bool,
    dark: bool,
) -> (Response, bool) {
    let width = ui.available_width();
    let mut response = ui.allocate_response(vec2(width, TRACK_ROW), Sense::Click);
    accessible(ui, &response, row.title, Corner::Radius(6.0));
    let area = response.rect;
    if !area.intersects(&ui.clip) {
        return (response, false);
    }
    let (ink, soft) = match active {
        true => (Color::WHITE, Color::white(0.8)),
        false => (colors::label(dark), colors::secondary(dark)),
    };
    if row.favourite {
        row_star(ui, area);
    }
    // Grey, and with nothing that invites a click.
    let unavailable = row.info.unavailable;
    let opacity = ui.opacity;
    if unavailable {
        ui.opacity = opacity * UNAVAILABLE;
    }
    if active {
        ui.painter().fill(area, Corner::Radius(6.0), ACTIVE_ROW);
    } else if response.hovered && !unavailable {
        ui.painter()
            .fill(area, Corner::Radius(6.0), ink.alpha(0.06));
    }
    let middle = area.center().y;
    let artwork = rect(area.min.x + 6.0, middle - 20.0, 40.0, 40.0);
    cover(ui, artwork, image, rounded::SMALL_COVER, dark);
    if active {
        playing_cover(ui, artwork, row.playing);
    }

    // From the right: the dots, the button of the queue, the length or the
    // state of an upload, the format and the date.
    let dots = Rect::from_center_size(vec2(area.max.x - 25.5, middle), Vec2::splat(28.0));
    let more = ui.interact(response.id.with("more"), dots, Sense::Click);
    ui.ctx
        .access_label(more.id, crate::lang::fill("Options for {0}", &[&row.title]));
    if more.hovered {
        ui.painter().fill(dots, Corner::Capsule, ink.alpha(0.12));
    }
    ui.painter()
        .icon(dots.center(), 16.0, Icon::Ellipsis, ink.alpha(0.8));
    response.secondary_clicked |= more.clicked() || more.secondary_clicked;

    let small = TextStyle::new(13.0);
    let mut right = area.max.x - if row.quick { 84.0 } else { 48.0 };
    if let Some(upload) = row.upload {
        draw_upload_badge(ui, vec2(right - 12.0, middle), upload);
        right -= 36.0;
    } else if !row.duration.is_empty() {
        let layout = ui.layout_text(row.duration, &small);
        let at = vec2(right - layout.size.x, middle - layout.size.y * 0.5);
        ui.painter().text(at, &layout, soft);
        right -= 48.0;
    }
    if let Some(audio) = row.audio {
        use am_core::AudioBadge;
        let glyph = match audio {
            AudioBadge::Lossless | AudioBadge::HiResLossless => &crate::glyphs::LOSSLESS,
            AudioBadge::DolbyAtmos => &crate::glyphs::DOLBY,
        };
        right -= glyph.width(9.0);
        glyph.draw(ui, vec2(right, middle - 4.5), 9.0, soft);
        right -= 14.0;
    }
    let date = row.show_added.then(|| {
        row.info
            .added_at
            .and_then(|n| chrono::DateTime::from_timestamp_millis(n.get()))
            .map(|d| d.with_timezone(&chrono::Local).date_naive().to_string())
            .unwrap_or_else(|| "–".into())
    });
    let own_column = width >= DATE_FROM;
    if let Some(date) = date.as_deref().filter(|_| own_column) {
        let layout = ui.layout_text(date, &small);
        right -= 90.0;
        let at = vec2(right, middle - layout.size.y * 0.5);
        ui.painter().text(at, &layout, soft);
        right -= 12.0;
    }

    let left = area.min.x + TITLES;
    let room = (right - left).max(40.0);
    let badge = 18.0 * (row.info.explicit as u8 + row.downloaded as u8) as f32;
    let title = ui.layout_text(row.title, &small.truncate((room - badge).max(20.0)));
    let line = middle - LINES;
    let at = vec2(left, line - title.size.y * 0.5);
    ui.painter().text(at, &title, ink);
    let mut mark = left + title.size.x + 7.0;
    if row.info.explicit {
        crate::glyphs::EXPLICIT.draw(ui, vec2(mark, line - 5.5), 11.0, soft);
        mark += 18.0;
    }
    if row.downloaded {
        let at = vec2(mark + 5.5, line);
        ui.painter().icon(at, 11.0, Icon::Download, soft);
    }

    // The album, then the artist, whose name is a link.
    let line = middle + LINES;
    let mut end = left + room;
    if let Some(date) = date.as_deref().filter(|_| !own_column) {
        let stamp = ui.layout_text(date, &small);
        if room - stamp.size.x >= 60.0 {
            end -= stamp.size.x + 10.0;
            let at = vec2(left + room - stamp.size.x, line - stamp.size.y * 0.5);
            ui.painter().text(at, &stamp, soft);
        }
    }
    let mut x = left;
    if !row.album.is_empty() && !row.artist.is_empty() {
        let most = (end - left) * 0.62;
        let album = ui.layout_text(row.album, &small.truncate(most));
        let dash = ui.layout_text(" – ", &small);
        let top = line - album.size.y * 0.5;
        ui.painter().text(vec2(x, top), &album, soft);
        x += album.size.x;
        ui.painter().text(vec2(x, top), &dash, soft);
        x += dash.size.x;
    }
    let mut artist_clicked = false;
    if !row.artist.is_empty() && end > x {
        let artist = ui.layout_text(row.artist, &small.truncate(end - x));
        // Registered after the row, so it takes the click over it.
        let area = rect(x, line - artist.size.y * 0.5, artist.size.x, artist.size.y);
        let link = ui.interact(response.id.with("artist"), area, Sense::Click);
        ui.ctx.access_label(link.id, row.artist);
        artist_clicked = link.clicked;
        let color = if link.hovered { ink } else { soft };
        ui.painter().text(area.min, &artist, color);
        if link.hovered {
            let under = rect(x, area.max.y - 1.0, artist.size.x, 1.0);
            ui.painter().fill(under, Corner::Radius(0.0), color);
        }
    }
    ui.opacity = opacity;
    (response, artist_clicked)
}

/// Where the bars of the song being played stand, kept for the whole window.
#[derive(Debug, Clone, Copy, Default)]
struct Beat {
    bars: [f32; am_audio::levels::BANDS],
    /// The bass a moment ago: it reaches the outer wave of the speaker later.
    late: f32,
}

/// Moves the bars of [`playing_indicator`] towards the sound of this moment,
/// or to rest while nothing plays. Call it once a frame.
pub fn follow_music(ctx: &mut Context, levels: Option<[f32; am_audio::levels::BANDS]>) {
    let id = Id::new("music-levels");
    let mut beat = ctx.get::<Beat>(id);
    let target = levels.unwrap_or_default();
    for (bar, target) in beat.bars.iter_mut().zip(target) {
        // Up at once with the beat, down a little slower.
        let seconds = if target > *bar { 0.025 } else { 0.09 };
        *bar += (target - *bar) * (1.0 - (-ctx.dt / seconds).exp());
    }
    let seconds = if beat.bars[0] > beat.late { 0.05 } else { 0.12 };
    beat.late += (beat.bars[0] - beat.late) * (1.0 - (-ctx.dt / seconds).exp());
    ctx.set(id, beat);
}

/// The speaker of the volume, `size` points wide. While music plays its waves
/// swell with the bass, the outer one just after the inner one; at rest it is
/// the plain icon, and without volume it has no waves.
pub fn speaker(ui: &mut Ui, center: Vec2, size: f32, playing: bool, volume: f32, color: Color) {
    ui.painter().icon(center, size, Icon::Speaker, color);
    speaker_waves(ui, center, size, playing, volume, color);
}

fn speaker_waves(ui: &mut Ui, center: Vec2, size: f32, playing: bool, volume: f32, color: Color) {
    let id = Id::new("speaker-waves");
    let heard = ui
        .ctx
        .animate_bool(id.with("heard"), volume > 0.001, Tuning::SNAP);
    let moves = playing && volume > 0.001 && !ui.ctx.theme.reduce_motion;
    let moving = ui.ctx.animate_bool(id.with("moving"), moves, Tuning::SNAP);
    let beat: Beat = ui.ctx.get(Id::new("music-levels"));
    if moves {
        ui.ctx
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    // The waves of `Icon::Volume`, two arcs of one circle on its 24 point grid.
    const SPREAD: f32 = 0.76;
    let unit = size / 24.0;
    let from = center + vec2(0.9, 0.0) * unit;
    for (radius, swell, bass) in [(4.35, 1.4, beat.bars[0]), (8.1, 3.0, beat.late)] {
        // Squared, so that the hits stand out from a bass that never stops.
        let bass = bass.clamp(0.0, 1.0).powi(2) * moving;
        let light = (1.0 - 0.6 * moving + 0.6 * bass) * heard;
        let ink = color.fade(light.clamp(0.0, 1.0));
        let width = (1.9 + 0.5 * bass) * unit;
        // `arc` draws its line inside the radius.
        let radius = (radius + swell * bass - 0.5 * moving) * unit + width * 0.5;
        ui.painter()
            .arc(from, radius, width, -SPREAD, SPREAD * 2.0, ink, ink);
    }
}

/// A button without a surface that shows the [`speaker`].
pub fn speaker_button(ui: &mut Ui, playing: bool, volume: f32) -> Response {
    let color = crate::song_tone::text(ui.surface.text_color());
    let response = plain_icon(ui, Icon::Speaker);
    ui.ctx.access_label(response.id, tr("Volume"));
    speaker_waves(ui, response.rect.center(), 21.0, playing, volume, color);
    response
}

/// The five bars that mark the song in the player, centred on `center`. They
/// move with the music, low sounds on the left and high ones on the right, and
/// shrink to five dots while it is paused.
pub fn playing_indicator(ui: &mut Ui, center: Vec2, playing: bool, color: Color) {
    const WIDTH: f32 = 2.2;
    const STEP: f32 = 3.5;
    const TALLEST: f32 = 15.0;
    let Beat { bars, .. } = ui.ctx.get(Id::new("music-levels"));
    if playing || bars.iter().any(|bar| *bar > 0.01) {
        ui.ctx
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
    let first = center.x - STEP * (bars.len() as f32 - 1.0) * 0.5;
    for (index, bar) in bars.into_iter().enumerate() {
        let height = WIDTH + (TALLEST - WIDTH) * bar.clamp(0.0, 1.0);
        let at = vec2(first + STEP * index as f32, center.y);
        ui.painter().fill(
            Rect::from_center_size(at, vec2(WIDTH, height)),
            Corner::Capsule,
            color,
        );
    }
}

/// The same bars over the cover of a song, dimmed so that they can be read.
pub fn playing_cover(ui: &mut Ui, cover: Rect, playing: bool) {
    ui.painter().fill(
        cover,
        Corner::Radius(rounded::SMALL_COVER),
        Color::black(0.5),
    );
    playing_indicator(ui, cover.center(), playing, Color::WHITE);
}

/// The hairline between track rows, with no space around it.
pub fn track_divider(ui: &mut Ui) {
    let width = ui.available_width();
    let area = ui.allocate(vec2(width, TRACK_DIVIDER));
    let line = rect(
        area.min.x + TITLES,
        area.min.y,
        (width - TITLES - 5.0).max(0.0),
        TRACK_DIVIDER,
    );
    let ink = colors::label(on_dark(ui)).alpha(0.12);
    ui.painter().fill(line, 0.0, ink);
}

pub fn divider(ui: &mut Ui) {
    let width = ui.available_width();
    let area = ui.allocate(vec2(width, 1.0));
    ui.painter().fill(
        rect(area.min.x + 64.0, area.min.y, (width - 64.0).max(0.0), 1.0),
        0.0,
        colors::GLASS_DIVIDER,
    );
    ui.space(spacing::SM);
}

pub fn solid_button(ui: &mut Ui, label: &str, icon: Icon, width: f32) -> Response {
    let accent = ui.ctx.theme.accent;
    let height = ui.ctx.theme.control_height;
    let body = ui.ctx.theme.body_size;
    // Black disappears into the dark canvas.
    ui.ctx.theme.accent = crate::song_tone::fill(if ui.ctx.theme.dark {
        colors::SYSTEM_BLUE
    } else {
        colors::ACTION_BLACK
    });
    ui.ctx.theme.control_height = 56.0;
    ui.ctx.theme.body_size = typography::BUTTON;
    let response = ui.add(Button::new(label).icon(icon).prominent().width(width));
    ui.ctx.theme.accent = accent;
    ui.ctx.theme.control_height = height;
    ui.ctx.theme.body_size = body;
    response
}

pub fn plain_icon(ui: &mut Ui, icon: Icon) -> Response {
    let accent = ui.ctx.theme.accent;
    ui.ctx.theme.accent = crate::song_tone::text(ui.surface.text_color());
    let response = ui.add(Button::icon_only(icon).plain());
    ui.ctx.theme.accent = accent;
    response
}

pub fn plain_button(ui: &mut Ui, label: &str, icon: Icon) -> Response {
    let accent = ui.ctx.theme.accent;
    ui.ctx.theme.accent = crate::song_tone::text(ui.surface.text_color());
    let response = ui.add(Button::new(label).icon(icon).plain());
    ui.ctx.theme.accent = accent;
    response
}

pub struct SearchEdit {
    pub response: Response,
    pub submitted: bool,
}

pub fn search_field(ui: &mut Ui, query: &mut String, width: f32) -> SearchEdit {
    let id = ui.make_id("search-field-had-focus");
    let had_focus: bool = ui.ctx.get(id);
    let height = ui.ctx.theme.control_height;
    ui.ctx.theme.control_height = 44.0;
    let fill = colors::label(ui.ctx.theme.dark).alpha(0.1);
    let response = ui.add(
        TextEdit::new(query)
            .hint(tr("Artists, Songs, Lyrics and More"))
            .search()
            .flat(Corner::Capsule, fill)
            .width(width),
    );
    ui.ctx.theme.control_height = height;
    let submitted = had_focus && !response.focused && ui.ctx.input.take_key(Key::Enter);
    ui.ctx.set(id, response.focused);
    SearchEdit {
        response,
        submitted,
    }
}

pub fn playback_progress(ui: &mut Ui, area: Rect, value: f32, dark: bool) {
    ui.painter()
        .fill(area, Corner::Capsule, colors::label(dark).alpha(0.10));
    let fill = rect(
        area.min.x,
        area.min.y,
        area.width() * value.clamp(0.0, 1.0),
        area.height(),
    );
    if fill.width() > 0.1 {
        ui.painter().fill(
            fill,
            Corner::Capsule,
            crate::song_tone::accent(colors::SYSTEM_BLUE),
        );
    }
}

pub fn empty_state(ui: &mut Ui, title: &str, subtitle: &str, dark: bool) {
    let width = ui.available_width();
    let area = ui.allocate(vec2(width, 168.0));
    ui.painter()
        .fill(area, Corner::Radius(rounded::TILE), colors::grouped(dark));
    ui.painter().icon(
        vec2(area.center().x, area.min.y + 42.0),
        34.0,
        Icon::Music,
        colors::secondary(dark),
    );
    let title_layout = ui.layout_text(
        title,
        &TextStyle::new(20.0)
            .weight(Weight::Semibold)
            .wrap((width - 40.0).max(40.0))
            .align(rust_glass::text::TextAlign::Center),
    );
    ui.painter().text_centered(
        rect(area.min.x + 20.0, area.min.y + 72.0, width - 40.0, 30.0),
        &title_layout,
        colors::label(dark),
        1.0,
    );
    let subtitle_layout = ui.layout_text(
        subtitle,
        &TextStyle::new(14.0)
            .wrap((width - 40.0).max(40.0))
            .align(rust_glass::text::TextAlign::Center),
    );
    ui.painter().text_centered(
        rect(area.min.x + 20.0, area.min.y + 110.0, width - 40.0, 42.0),
        &subtitle_layout,
        colors::secondary(dark),
        1.0,
    );
}

pub fn page_title(ui: &mut Ui, title: &str, subtitle: Option<&str>, dark: bool) {
    ui.styled_text(
        title,
        TextStyle::new(typography::TITLE_LARGE).weight(Weight::Bold),
        colors::label(dark),
    );
    if let Some(subtitle) = subtitle {
        ui.space(spacing::XS);
        ui.styled_text(
            subtitle,
            TextStyle::new(typography::META),
            colors::secondary(dark),
        );
    }
    ui.space(16.0);
}

pub fn section_title(ui: &mut Ui, title: &str, dark: bool) {
    ui.styled_text(
        title,
        TextStyle::new(typography::SUBTITLE).weight(Weight::Bold),
        colors::label(dark),
    );
    ui.space(spacing::MD);
}

/// The two states of an upload, drawn Apple's way: a spinning arc while the
/// file is in flight, a filled check when the cloud library has taken it.
pub(crate) fn draw_upload_badge(ui: &mut Ui, center: Vec2, upload: UploadBadge) {
    let accent = crate::song_tone::accent(colors::SYSTEM_BLUE);
    match upload {
        UploadBadge::Uploading => {
            // The arc turns once a second, its tail fading out like the
            // iOS activity spinner.
            let t = ui.ctx.time as f32;
            let phase = t.fract() * std::f32::consts::TAU;
            ui.painter().arc(
                center,
                6.5,
                2.0,
                phase,
                std::f32::consts::TAU * 0.72,
                accent.alpha(0.10),
                accent,
            );
            ui.ctx.request_repaint();
        }
        UploadBadge::Done => {
            let size = 14.0;
            let rect = Rect::from_center_size(center, Vec2::splat(size));
            ui.painter().fill(rect, Corner::Radius(size / 2.0), accent);
            // The check: two strokes meeting at the lower third.
            let left = vec2(center.x - 3.2, center.y + 0.2);
            let mid = vec2(center.x - 0.8, center.y + 2.8);
            let tip = vec2(center.x + 3.6, center.y - 2.4);
            ui.painter().line(left, mid, 1.8, Color::WHITE);
            ui.painter().line(mid, tip, 1.8, Color::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::headless::Headless;

    /// A small and a large speaker, or the plain icon they come from.
    struct Speakers {
        bass: f32,
        playing: bool,
        volume: f32,
        plain: bool,
    }

    impl rust_glass::App for Speakers {
        fn update(&mut self, ctx: &mut Context, _: &rust_glass::FrameInfo) {
            let mut levels = [0.0; am_audio::levels::BANDS];
            levels[0] = self.bass;
            follow_music(ctx, self.playing.then_some(levels));
            let layer = ctx.layer(Id::new("speakers"), Order::Background);
            let mut ui = Ui::new(ctx, layer, Id::new("speakers"), ctx_area());
            ui.painter().fill(ctx_area(), 0.0, Color::BLACK);
            for (center, size) in [(vec2(18.0, 60.0), 16.0), (vec2(80.0, 60.0), 90.0)] {
                if self.plain {
                    ui.painter().icon(center, size, Icon::Volume, Color::WHITE);
                } else {
                    speaker(
                        &mut ui,
                        center,
                        size,
                        self.playing,
                        self.volume,
                        Color::WHITE,
                    );
                }
            }
        }
    }

    fn ctx_area() -> Rect {
        rect(0.0, 0.0, 130.0, 120.0)
    }

    #[test]
    #[ignore = "needs a GPU; writes a preview"]
    fn render_speaker_waves_follow_the_bass() {
        let shot = |plain, playing, volume, bass| {
            let mut app = Speakers {
                bass,
                playing,
                volume,
                plain,
            };
            let mut headless = Headless::new(260, 240, 2.0).expect("GPU headless renderer");
            for _ in 0..90 {
                headless.step(&mut app, 1.0 / 60.0, &[]);
            }
            headless.pixels()
        };
        let shots = [
            shot(true, false, 1.0, 0.0),
            shot(false, false, 1.0, 0.0),
            shot(false, true, 1.0, 0.0),
            shot(false, true, 1.0, 0.6),
            shot(false, true, 1.0, 1.0),
            shot(false, true, 0.0, 1.0),
        ];
        let mut sheet = image::RgbaImage::new(260 * shots.len() as u32, 240);
        for (index, pixels) in shots.iter().enumerate() {
            let one = image::RgbaImage::from_raw(260, 240, pixels.clone()).expect("pixels");
            image::imageops::replace(&mut sheet, &one, 260 * index as i64, 0);
        }
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-previews");
        std::fs::create_dir_all(&folder).expect("folder");
        sheet
            .save(folder.join("speaker.png"))
            .expect("save preview");
        // The light of the large waves, right of the speaker itself.
        let light = |pixels: &[u8]| -> u64 {
            pixels
                .chunks_exact(4)
                .enumerate()
                .filter(|(at, _)| at % 260 > 180)
                .map(|(_, pixel)| u64::from(pixel[0]))
                .sum()
        };
        let [plain, rest, still, half, full, mute] = shots.map(|pixels| light(&pixels));
        assert!(plain.abs_diff(rest) < plain / 20, "{plain} {rest}");
        assert!(still < half && half < full, "{still} {half} {full}");
        assert!(mute < still / 20, "{mute} {still}");
    }

    #[test]
    fn a_name_is_cut_only_when_it_does_not_fit() {
        let fitted = super::fitted;
        assert_eq!(fitted("Illinois", 50.0, 15.0), "Illinois");
        assert!(fitted("WWWWWWWW", 45.0, 15.0).ends_with('…'));
        // Wide letters take their room, and no letter is split.
        assert!(fitted("夜に駆ける夜に駆ける", 80.0, 15.0).chars().count() <= 6);
        assert_eq!(fitted("", 0.0, 15.0), "");
        assert_eq!(fitted("Title", 0.0, 15.0), "…");
    }
}

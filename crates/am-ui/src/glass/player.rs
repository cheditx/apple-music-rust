//! The Liquid Glass player bar anchored to the bottom of the window.

use crate::lang::tr;
use rust_glass::geometry::lerp;
use rust_glass::prelude::*;

mod bar;
pub(super) mod controls;

use super::{icons, marquee, GlassApp};
use crate::theme::{self, colors, Metrics};
use crate::widgets;
use crate::Screen::Lyrics;
use crate::{App, Message, Repeat, Screen};
use am_config::PlayerButtons;

/// Height of the controls inside the bar.
const CONTROL: f32 = 32.0;
/// Room for the elapsed time beside a scrubber.
const TIME: f32 = 36.0;

// Fine type sits over a second translucent inset inside the player.
fn caption(ui: &Ui) -> Color {
    ui.surface
        .secondary_color()
        .lerp(ui.surface.text_color(), 0.36)
}

/// "LIVE" on a line that has no end, in place of the timeline.
fn on_air(ui: &mut Ui, area: Rect) {
    let color = caption(ui);
    let style = TextStyle::new(10.0).weight(Weight::Semibold);
    let layout = ui.layout_text(tr("LIVE"), &style);
    let middle = area.center();
    let half = layout.size.x * 0.5 + 8.0;
    let at = vec2(
        middle.x - layout.size.x * 0.5,
        middle.y - layout.size.y * 0.5,
    );
    ui.painter().text(at, &layout, color);
    for (from, to) in [(area.min.x, middle.x - half), (middle.x + half, area.max.x)] {
        let line = rect(from, middle.y - 1.5, (to - from).max(0.0), 3.0);
        ui.painter().fill(line, Corner::Capsule, color.alpha(0.25));
    }
}

impl GlassApp {
    pub(super) fn draw_player(&mut self, ctx: &mut Context, app: &App, metrics: Metrics) {
        let area = rect(
            metrics.player_x,
            metrics.player_y,
            metrics.player_width,
            metrics.player_height,
        );
        // The bar is dark in a light window too over the lyrics and over the dark
        // page of an album, never because of the covers that pass under it.
        let dark = self.page_dark.take().unwrap_or(app.dark) || matches!(app.screen, Lyrics);
        let usual = std::mem::replace(&mut ctx.theme.dark, dark);
        Panel::new("glass-mini-player", area)
            .corner(Corner::Capsule)
            .material(theme::regular(dark))
            .padding(if metrics.compact { 8.0 } else { 10.0 })
            .show(ctx, |ui| {
                // The menus that open on it look like the window.
                ui.ctx.theme.dark = usual;
                let control_height = ui.ctx.theme.control_height;
                ui.ctx.theme.control_height = CONTROL;
                ui.spacing = 4.0;
                let inner = ui.available();
                if inner.width() >= 600.0 {
                    self.player_bar(ui, app, area);
                } else {
                    self.player_narrow(ui, app, inner);
                }
                ui.ctx.theme.control_height = control_height;
            });
    }

    /// The inset panel with the cover, the titles and the timeline.
    pub(super) fn now_playing(&mut self, ui: &mut Ui, app: &App, well: Rect, show: PlayerButtons) {
        let fill = ui.surface.fill_color().fade(0.66);
        ui.painter().fill(well, Corner::Radius(10.0), fill);

        let side = well.height() - 8.0;
        let art = rect(well.min.x + 4.0, well.min.y + 4.0, side, side);
        let turn = self.follow_turn(ui.ctx, app);
        self.player_art(ui, app, art, turn);

        let left = art.max.x + 12.0;
        let right = well.max.x - 12.0;
        // Mirror the quality badge when both ends are in use. Otherwise
        // let long titles use the space of the hidden controls.
        let side = if right - left >= 400.0 { 86.0 } else { CONTROL };
        let start = left + if show.quality { side } else { 0.0 };
        let end = right
            - if !show.favourite {
                0.0
            } else if show.quality {
                side
            } else {
                CONTROL
            };
        let width = (end - start).max(40.0);
        let title = rect(start, well.min.y + 4.0, width, 16.0);
        let credits = rect(title.min.x, well.min.y + 21.0, width, 15.0);
        let lines = [(title, 13.5), (credits, 12.0)];
        self.turning_titles(ui, lines, true, turn, |me, ui, [title, credits]| {
            me.title_line(ui, app, title, 13.5, true);
            me.credits_line(ui, app, "player-credits", credits, 12.0, true);
        });
        let sound = rect(left, well.min.y + 4.0, side - 6.0, CONTROL);
        if show.quality {
            self.sound_badge(ui, app, sound);
        }

        let heart = rect(right - CONTROL + 4.0, well.min.y + 4.0, CONTROL, CONTROL);
        if show.favourite {
            self.favourite_button(ui, app, heart);
        }

        let timeline = rect(left, well.max.y - 16.0, right - left, 14.0);
        self.timeline(ui, app, timeline);
    }

    fn player_narrow(&mut self, ui: &mut Ui, app: &App, inner: Rect) {
        let art = rect(inner.min.x + 6.0, inner.center().y - 19.0, 38.0, 38.0);
        let turn = self.follow_turn(ui.ctx, app);
        self.player_art(ui, app, art, turn);
        let phone = inner.width() < 430.0;
        let chosen = app.services.config.lock().ui.player_buttons;
        let (show, controls) = controls::narrow(chosen, inner.width());
        let text_width = (inner.width() - controls - 62.0).max(40.0);
        let titles = vec2(art.max.x + 8.0, art.min.y + 2.0);
        self.player_titles(ui, app, titles, text_width, turn);
        let row = rect(
            inner.max.x - controls,
            inner.center().y - CONTROL * 0.5,
            controls,
            CONTROL,
        );
        ui.row_in_rect("player-compact", row, |ui| {
            if show.shuffle {
                self.shuffle_button(ui, app);
            }
            self.transport_buttons(ui, app, show.previous, show.next);
            if show.repeat {
                self.repeat_button(ui, app);
            }
            self.trailing_buttons(ui, app, show);
        });
        let progress = rect(
            inner.min.x + 24.0,
            inner.max.y + 3.0,
            (inner.width() - 48.0).max(0.0),
            2.0,
        );
        if phone || app.on_air() {
            return;
        }
        let duration = app.duration_ms().unwrap_or(1).max(1) as f32;
        widgets::playback_progress(ui, progress, app.position_ms() as f32 / duration, app.dark);
    }

    /// The buttons after the song. On a phone some are in its menu instead.
    fn trailing_buttons(&mut self, ui: &mut Ui, app: &App, show: PlayerButtons) {
        if show.quality {
            let sound = ui.allocate(vec2(CONTROL, CONTROL));
            self.sound_badge(ui, app, sound);
        }
        if show.favourite {
            let heart = ui.allocate(vec2(CONTROL, CONTROL));
            self.favourite_button(ui, app, heart);
        }
        if show.effects {
            self.effects_button(ui, app, "bar");
        }
        if show.lyrics {
            self.lyrics_button(ui, app);
        }
        if show.queue && icon_button(ui, &icons::QUEUE, tr("Queue"), true) {
            self.toggle_queue(app);
        }
        if show.volume {
            self.volume_button(ui, app);
        }
    }

    fn player_art(&mut self, ui: &mut Ui, app: &App, area: Rect, turn: f32) {
        let artwork = app.now.as_ref().and_then(|track| track.artwork.as_ref());
        let still = self.artwork(artwork);
        let moving = app
            .now
            .as_ref()
            .and_then(motion_key)
            .and_then(|key| self.motion_cover(ui.ctx, &key, area.width()));
        self.turning_cover(ui, app, area, turn, moving.or(still));
        self.cover_arrow(ui, app, area);
    }

    fn player_titles(&mut self, ui: &mut Ui, app: &App, position: Vec2, width: f32, turn: f32) {
        let title = rect(position.x, position.y, width, 17.0);
        let credits = rect(position.x, position.y + 20.0, width, 16.0);
        let lines = [(title, 14.0), (credits, 13.0)];
        self.turning_titles(ui, lines, false, turn, |me, ui, [title, credits]| {
            me.title_line(ui, app, title, 14.0, false);
            me.credits_line(ui, app, "player-compact-credits", credits, 13.0, false);
        });
    }

    pub(super) fn title_line(
        &mut self,
        ui: &mut Ui,
        app: &App,
        area: Rect,
        size: f32,
        centred: bool,
    ) {
        let title = app
            .now
            .as_ref()
            .map_or("Apple Music", |track| track.title.as_str());
        let style = TextStyle::new(size).weight(Weight::Semibold);
        let color = crate::song_tone::text(ui.surface.text_color());
        let segments = [marquee::Segment::plain(title)];
        marquee::line(ui, "player-title", area, &segments, &style, color, centred);
        if let Some(track) = app.now.clone() {
            let response = ui.interact(ui.make_id("player-track-menu"), area, Sense::Click);
            if response.secondary_clicked || ui.ctx.popup_open(response.id.with("ctx")) {
                self.track_menu(ui, &response, &track, app);
            }
        }
    }

    /// Artists and album of the current track, each one opening its own page.
    pub(super) fn credits_line(
        &mut self,
        ui: &mut Ui,
        app: &App,
        key: &str,
        area: Rect,
        size: f32,
        centred: bool,
    ) {
        let style = TextStyle::new(size);
        let color = caption(ui);
        let Some(track) = app.now.as_ref() else {
            let segments = [marquee::Segment::plain(tr("Choose a song to start"))];
            marquee::line(ui, key, area, &segments, &style, color, centred);
            return;
        };
        if app.is_mixing() {
            mixing(ui, area, size, centred, app.mix_bpm());
            return;
        }
        let links = app.links_for(track);
        self.request_links(app, track);

        // Until the catalog answers, the artist string is a single name.
        let artists: Vec<(String, Option<String>)> = match links {
            Some(links) if !links.artists.is_empty() && !app.artist_rewritten(track) => links
                .artists
                .iter()
                .map(|(id, name)| (name.clone(), Some(id.clone())))
                .collect(),
            _ => vec![(track.artist.clone(), None)],
        };
        if app.on_radio() {
            // What the show is about, which leads to no artist.
            let segments = [marquee::Segment::plain(&track.artist)];
            marquee::line(ui, key, area, &segments, &style, color, centred);
            return;
        }
        let mut segments = Vec::new();
        let mut targets = Vec::new();
        for (index, (name, id)) in artists.into_iter().enumerate() {
            if index > 0 {
                segments.push(marquee::Segment::plain(", "));
                targets.push(None);
            }
            targets.push(Some(match id {
                Some(id) => Message::OpenArtistPage {
                    id,
                    name: name.clone(),
                },
                None => Message::OpenArtist(name.clone()),
            }));
            segments.push(marquee::Segment::link(name));
        }
        if !track.album.is_empty() {
            segments.push(marquee::Segment::plain(" \u{2014} "));
            targets.push(None);
            let album = links.and_then(|links| links.album.clone()).or_else(|| {
                am_catalog::is_local(&track.id.0).then(|| format!("local:{}", track.album))
            });
            segments.push(match album {
                Some(_) => marquee::Segment::link(track.album.clone()),
                None => marquee::Segment::plain(track.album.clone()),
            });
            targets.push(album.map(Message::OpenAlbum));
        }
        if let Some(index) = marquee::line(ui, key, area, &segments, &style, color, centred) {
            if let Some(message) = targets.swap_remove(index) {
                self.send(message);
            }
        }
    }

    pub(super) fn favourite_button(&mut self, ui: &mut Ui, app: &App, area: Rect) {
        // The radio is not a song to keep.
        let track = app.now.as_ref().filter(|_| !app.on_radio());
        let favourite = track.is_some_and(|track| app.favourite_ids.contains(&track.id.0));
        let id = ui.make_id("player-favourite");
        let response = ui.interact(id, area, Sense::Click);
        let label = if favourite {
            tr("Remove from Favourites")
        } else {
            tr("Add to Favourites")
        };
        controls::accessible(ui, &response, label, track.is_some());
        if track.is_some() {
            controls::hint(ui, &response, label);
        }
        let color = if favourite {
            colors::FAVOURITE
        } else if response.hovered && track.is_some() {
            crate::song_tone::text(ui.surface.text_color())
        } else {
            ui.surface.tertiary_color()
        };
        ui.painter().icon(area.center(), 17.0, Icon::Heart, color);
        ui.focus_ring(response.id, area, Corner::Capsule);
        if response.clicked {
            if let Some(track) = track {
                self.send(Message::ToggleFavourite(Box::new(track.clone())));
            }
        }
    }

    /// Opens the lyrics of the current song.
    fn lyrics_button(&mut self, ui: &mut Ui, app: &App) {
        let enabled = app.lyrics_available();
        let (button, mut color) = bare_button(ui, tr("Lyrics"), enabled);
        if app.now.is_none() {
            // At rest only the transport is dimmed.
            color = crate::song_tone::text(ui.surface.text_color());
        }
        icons::LYRICS.draw(ui, button.rect.center(), color);
        if button.clicked {
            if let Some(track) = app.now.as_ref() {
                if app.screen != Lyrics {
                    self.send(Message::Navigate(Screen::Lyrics));
                    self.send(Message::LoadLyrics(track.id.0.clone()));
                    return;
                }

                self.send(Message::Back);
            }
        }
    }

    pub(super) fn transport_buttons(&mut self, ui: &mut Ui, app: &App, previous: bool, next: bool) {
        let enabled = app.now.is_some();
        if previous && icon_button(ui, &icons::PREVIOUS, tr("Previous"), enabled) {
            self.send(Message::Previous);
        }
        let playing = app.transport == am_audio::Transport::Playing;
        let name = if playing { tr("Pause") } else { tr("Play") };
        let (button, color) = bare_button(ui, name, enabled);
        let turned = ui.make_id("player-playing");
        let turned = ui
            .ctx
            .animate_bool(turned, playing, Tuning::new(0.32, 0.78));
        for (icon, share) in [(&icons::PLAY, 1.0 - turned), (&icons::PAUSE, turned)] {
            if share > 0.01 {
                let color = color.fade(share.min(1.0));
                icon.draw_growing(ui, button.rect.center(), color, 0.55 + 0.45 * share);
            }
        }
        if button.clicked {
            self.send(Message::TogglePlay);
        }
        if next && icon_button(ui, &icons::NEXT, tr("Next"), enabled) {
            self.send(Message::Next);
        }
    }

    pub(super) fn shuffle_button(&mut self, ui: &mut Ui, app: &App) {
        let label = if app.shuffle {
            tr("Shuffle On")
        } else {
            tr("Shuffle")
        };
        let (area, color, clicked) = mode_button(ui, "mode-shuffle", label, app.shuffle);
        icons::SHUFFLE.draw(ui, area.center(), color);
        if clicked {
            self.send(Message::ToggleShuffle);
        }
    }

    pub(super) fn repeat_button(&mut self, ui: &mut Ui, app: &App) {
        let active = app.repeat != Repeat::Off;
        let (area, color, clicked) = mode_button(ui, "mode-repeat", app.repeat.label(), active);
        let icon = if app.repeat == Repeat::One {
            &icons::REPEAT_ONE
        } else {
            &icons::REPEAT
        };
        icon.draw(ui, area.center(), color);
        if clicked {
            self.send(Message::CycleRepeat);
        }
    }

    /// Elapsed time, a thin scrubber and either the duration or the time left.
    pub(super) fn timeline(&mut self, ui: &mut Ui, app: &App, area: Rect) {
        if app.on_air() {
            self.seeking = false;
            on_air(ui, area);
            return;
        }
        let end = self.times(ui, app, area);
        let bar = rect(
            area.min.x + TIME,
            area.min.y,
            (area.width() - TIME - end).max(20.0),
            area.height(),
        );
        self.scrubber(ui, app, bar, 3.0);
    }

    /// Elapsed time at the start of `area`, and at its end the duration or the
    /// time left. Returns the room the latter takes.
    fn times(&mut self, ui: &mut Ui, app: &App, area: Rect) -> f32 {
        let total = app.duration_ms();
        let position = app.position_ms();
        let secondary = caption(ui);
        let elapsed = am_platform::format_duration(app.now.as_ref().map(|_| position));
        let style = TextStyle::new(10.5);
        let layout = ui.layout_text(&elapsed, &style);
        let top = area.center().y - layout.size.y * 0.5;
        ui.painter().text(vec2(area.min.x, top), &layout, secondary);

        // Leave room for the minus sign on long tracks in both modes, so the
        // scrubber stays put even as the time left loses a digit.
        let minutes = total.unwrap_or_default().div_ceil(1000) / 60;
        let end = TIME + 7.0 * minutes.checked_ilog10().unwrap_or_default() as f32;
        let target = rect(area.max.x - end, area.min.y, end, area.height());
        let (text, color) = if let Some(ms) = total.filter(|&ms| ms > 0 && app.now.is_some()) {
            self.duration_button(ui, app, target, ms, position)
        } else {
            (am_platform::format_duration(total), secondary)
        };
        let layout = ui.layout_text(&text, &style);
        ui.painter()
            .text(vec2(area.max.x - layout.size.x, top), &layout, color);
        end
    }

    /// The line that shows the position in the song and moves it. `rest` is how
    /// thick it is without the pointer. Returns whether the pointer is on it.
    fn scrubber(&mut self, ui: &mut Ui, app: &App, bar: Rect, rest: f32) -> bool {
        let duration = app.duration_ms().unwrap_or(1).max(1) as f32;
        let fraction = app.position_ms() as f32 / duration;
        let thin = thin_bar(ui, "player-scrubber", bar, fraction, tr("Position"), rest);
        if app.now.is_none() {
            return false;
        }
        // A drag target has no implicit accessibility node. Describe its
        // position in seconds. The player already handles Left and Right.
        if duration > 1.0 {
            let id = ui.make_id("player-scrubber");
            if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Slider, bar) {
                let total = f64::from(duration) / 1000.0;
                let elapsed = am_platform::format_duration(Some(app.position_ms()));
                node.label(tr("Position")).value(&elapsed).numeric(
                    (app.position_ms() as f64 / 1000.0).min(total),
                    0.0,
                    total,
                    None,
                );
            }
            ui.focusable(id);
            ui.focus_ring(id, bar, Corner::Capsule);
            if let Some(seconds) = ui.ctx.take_access_number(id).filter(|s| s.is_finite()) {
                let target = (seconds as f32 * 1000.0).clamp(0.0, duration - 1.0);
                self.send(Message::Seek(target));
            }
        }
        if let Some(begins) = app.mix_begins() {
            // Where AutoMix is going to pass to the next song.
            let at = bar.min.x + bar.width() * (begins as f32 / duration).min(1.0);
            let mark = Rect::from_center_size(vec2(at, bar.center().y), vec2(3.0, 9.0));
            let color = crate::song_tone::accent(colors::SYSTEM_BLUE);
            ui.painter().fill(mark, Corner::Capsule, color);
        }
        if let Some(value) = thin.value {
            self.seeking = true;
            self.send(Message::ScrubberMoved(value * duration));
        } else if self.seeking && !thin.held {
            self.seeking = false;
            self.send(Message::SeekReleased);
        }
        thin.active
    }

    fn duration_button(
        &self,
        ui: &mut Ui,
        app: &App,
        area: Rect,
        duration: u64,
        position: u64,
    ) -> (String, Color) {
        let remaining = app.services.config.lock().ui.show_remaining_time;
        let (text, label) = if remaining {
            (time_left(duration, position), tr("Show Total Duration"))
        } else {
            (
                am_platform::format_duration(Some(duration)),
                tr("Show Remaining Time"),
            )
        };
        let id = ui.make_id("player-duration");
        let response = ui.interact(id, area, Sense::Click);
        ui.focusable(id);
        if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Button, area) {
            node.label(label).value(&text);
        }
        ui.focus_ring(id, area, Corner::Capsule);
        if ui.ctx.shows_focus(id) {
            // Space here should not also pause the song.
            ui.ctx.input.take_key(rust_glass::input::Key::Space);
        }
        if response.clicked {
            self.send(Message::SetRemainingTime(!remaining));
        }
        let color = if response.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            tooltip(ui.ctx, id, area, label);
            crate::song_tone::text(ui.surface.text_color())
        } else {
            ui.surface.secondary_color()
        };
        (text, color)
    }

    pub(super) fn volume_bar(&mut self, ui: &mut Ui, app: &App, width: f32) {
        let icon = ui.allocate(vec2(20.0, CONTROL));
        let color = ui.surface.secondary_color();
        let playing = app.transport == am_audio::Transport::Playing;
        widgets::speaker(ui, icon.center(), 16.0, playing, app.volume, color);
        let area = ui.allocate(vec2(width, CONTROL));
        let name = tr("Volume");
        let value = thin_bar(ui, "player-volume-bar", area, app.volume, name, 3.0).value;
        if let Some(volume) = value.filter(|volume| (volume - app.volume).abs() > 0.001) {
            self.send(Message::SetVolume(volume));
        }
        self.volume_wheel(ui, app, area);
    }

    /// The wheel over `area` changes the volume.
    fn volume_wheel(&mut self, ui: &mut Ui, app: &App, area: Rect) {
        let wheel = ui
            .scroll_wheel(ui.make_id("player-volume-wheel"), area, false, true)
            .y;
        if wheel != 0.0 {
            let step = app.services.config.lock().audio.volume_step;
            let volume = (app.volume + wheel.signum() * step).clamp(0.0, 1.0);
            if (volume - app.volume).abs() > 0.001 {
                self.send(Message::SetVolume(volume));
            }
        }
    }

    /// A speaker button that opens the volume slider in a glass popup.
    fn volume_button(&mut self, ui: &mut Ui, app: &App) {
        let id = Id::new("player-volume");
        let playing = app.transport == am_audio::Transport::Playing;
        let response = widgets::speaker_button(ui, playing, app.volume);
        if response.clicked() {
            ui.ctx.toggle_popup(id);
        }
        self.volume_wheel(ui, app, response.rect);
        popup(ui.ctx, id, response.rect, 180.0, |ui| {
            self.volume_bar(ui, app, 130.0);
        });
    }
}

/// Keep the last second visible until playback actually ends.
fn time_left(duration: u64, position: u64) -> String {
    let seconds = duration.saturating_sub(position).div_ceil(1000);
    format!("−{}:{:02}", seconds / 60, seconds % 60)
}

#[test]
fn time_left_counts_down_to_zero_without_wrapping() {
    assert_eq!(time_left(224_000, 68_000), "−2:36");
    assert_eq!(time_left(224_000, 223_999), "−0:01");
    assert_eq!(time_left(224_000, 224_100), "−0:00");
}

/// Two circles that pass through each other, as long as two songs are mixed.
fn mixing(ui: &mut Ui, area: Rect, size: f32, centred: bool, bpm: Option<u32>) {
    let color = crate::song_tone::accent(colors::SYSTEM_BLUE);
    let text = match bpm {
        Some(bpm) => format!("{} · {bpm} BPM", tr("Mixing")),
        None => tr("Mixing").to_owned(),
    };
    let layout = ui.layout_text(&text, &TextStyle::new(size).weight(Weight::Semibold));
    let radius = size * 0.42;
    let mark = radius * 4.0 + 8.0;
    let wide = mark + layout.size.x;
    let left = if centred {
        area.center().x - wide * 0.5
    } else {
        area.min.x
    };
    let middle = area.center().y;
    let turn = (ui.ctx.time as f32 * std::f32::consts::TAU / 2.4).sin();
    let center = left + radius * 2.0;
    for (side, alpha) in [(turn, 0.95), (-turn, 0.45)] {
        let at = vec2(center + side * radius, middle);
        let place = rect(at.x - radius, at.y - radius, radius * 2.0, radius * 2.0);
        ui.painter()
            .fill(place, Corner::Capsule, color.alpha(alpha));
    }
    let top = middle - layout.size.y * 0.5;
    ui.painter().text(vec2(left + mark, top), &layout, color);
    ui.ctx.request_repaint();
}

/// Where the animated cover of a song is asked for. By its album when that is
/// known, so the next song of the same album goes on without starting again.
pub(super) fn motion_key(track: &am_core::Track) -> Option<String> {
    // A picture chosen by the user is not covered by Apple's animation.
    let chosen = |art: &am_core::Artwork| art.url_template.starts_with("file:");
    if track.artwork.as_ref().is_some_and(chosen) {
        return None;
    }
    let catalog = |id: &str| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
    let album = track.album_id.as_ref().map(|id| id.0.as_str());
    if let Some(album) = album.filter(|id| catalog(id)) {
        return Some(format!("albums/{album}"));
    }
    catalog(&track.id.0).then(|| format!("songs/{}", track.id.0))
}

/// The clickable area of a play mode button, with the color of its drawing and
/// whether it was clicked. The name shows as a tooltip.
fn mode_button(ui: &mut Ui, key: &str, name: &str, active: bool) -> (Rect, Color, bool) {
    let area = ui.allocate(vec2(CONTROL, CONTROL));
    let id = ui.make_id(key);
    let response = ui.interact(id, area, Sense::Click);
    controls::accessible(ui, &response, name, true);
    if response.hovered {
        tooltip(ui.ctx, response.id, area, name);
    }
    let on = ui.ctx.animate_bool(id.with("on"), active, Tuning::SNAP);
    let color = ui
        .surface
        .secondary_color()
        .lerp(crate::song_tone::accent(colors::SYSTEM_BLUE), on);
    ui.focus_ring(response.id, area, Corner::Capsule);
    (area, color, response.clicked)
}

/// A bare icon that lights up under the pointer. Returns whether it was clicked.
fn icon_button(ui: &mut Ui, icon: &icons::Icon, name: &str, enabled: bool) -> bool {
    let (button, color) = bare_button(ui, name, enabled);
    icon.draw(ui, button.rect.center(), color);
    button.clicked
}

/// A button without its icon, and the color for it.
pub(super) fn bare_button(ui: &mut Ui, name: &str, enabled: bool) -> (Response, Color) {
    let area = ui.allocate(vec2(CONTROL, CONTROL));
    let id = ui.make_id(("player-button", name));
    let mut response = ui.interact(id, area, Sense::Click);
    response.clicked &= enabled;
    controls::accessible(ui, &response, name, enabled);
    let mut follow = |part: &str, on: bool, tuning: Tuning| {
        ui.ctx
            .animate_bool(id.with(part), enabled && on, tuning)
            .clamp(0.0, 1.0)
    };
    let lit = follow("lit", response.hovered, Tuning::SNAP);
    let held = follow("held", response.held, Tuning::SNAP);
    let ready = follow("ready", true, Tuning::SMOOTH);
    if lit > 0.003 {
        let fill = ui.surface.fill_color().fade(lit);
        ui.painter().fill(area, Corner::Capsule, fill);
    }
    let color = ui
        .surface
        .tertiary_color()
        .lerp(crate::song_tone::text(ui.surface.text_color()), ready)
        .fade(1.0 - 0.45 * held);
    ui.focus_ring(response.id, area, Corner::Capsule);
    (response, color)
}

/// What the pointer does with a [`thin_bar`].
struct ThinBar {
    active: bool,
    held: bool,
    /// While it is held, the fraction under the pointer.
    value: Option<f32>,
}

/// A line `rest` points thick that thickens and grows a knob under the pointer.
fn thin_bar(ui: &mut Ui, key: &str, area: Rect, fraction: f32, name: &str, rest: f32) -> ThinBar {
    let id = ui.make_id(key);
    let response = ui.interact(id, area, Sense::Drag);
    ui.ctx.access_label(response.id, name);
    let value = response
        .pointer
        .filter(|_| response.held)
        .map(|pointer| ((pointer.x - area.min.x) / area.width().max(1.0)).clamp(0.0, 1.0));
    let active = response.hovered || response.held;
    let grow = ui.ctx.animate_bool(response.id, active, Tuning::SNAP);
    let height = lerp(rest, 5.0, grow);
    let track = rect(
        area.min.x,
        area.center().y - height * 0.5,
        area.width(),
        height,
    );
    let filled = area.width() * value.unwrap_or(fraction).clamp(0.0, 1.0);
    // A hairline is seen by its ink alone, so it has all of it.
    let hairline = rest < 3.0;
    let base = ui
        .surface
        .strong_fill_color()
        .fade(if hairline { 0.6 } else { 1.0 });
    let ink = if active || hairline {
        crate::song_tone::text(ui.surface.text_color())
    } else {
        ui.surface.secondary_color()
    };
    ui.painter().fill(track, Corner::Capsule, base);
    if filled > 0.5 {
        ui.painter().fill(
            rect(track.min.x, track.min.y, filled, height),
            Corner::Capsule,
            ink,
        );
    }
    if grow > 0.05 {
        let knob = Rect::from_center_size(
            vec2(area.min.x + filled, area.center().y),
            vec2(10.0, 10.0) * grow,
        );
        ui.painter().fill(knob, Corner::Capsule, ink);
    }
    ThinBar {
        active,
        held: response.held,
        value,
    }
}

#[cfg(test)]
mod motion_tests {
    use super::motion_key;
    use am_core::{Id, Track};

    fn track(id: &str) -> Track {
        Track {
            id: am_core::Id::new(id),
            title: id.into(),
            artist: "a".into(),
            album: "b".into(),
            album_id: None,
            artist_id: None,
            artwork: None,
            duration_ms: Some(1),
            disc_number: None,
            track_number: None,
            qualities: Vec::new(),
            has_lyrics: false,
            is_favourite: false,
            info: Default::default(),
        }
    }

    #[test]
    fn a_song_moves_with_its_album_when_that_is_known() {
        let mut track = track("42");
        track.album_id = Some(Id("7".into()));
        assert_eq!(motion_key(&track).as_deref(), Some("albums/7"));
        track.album_id = Some(Id("l.abc".into()));
        assert_eq!(motion_key(&track).as_deref(), Some("songs/42"));
        track.id = Id("local:3".into());
        assert_eq!(motion_key(&track), None);
    }
}

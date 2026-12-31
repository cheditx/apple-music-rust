//! The bar of a window with room for it: the transport, the song over a hairline
//! of progress, and the buttons of the song. With nothing playing the Apple logo
//! waits in the place of the song.

use super::*;
use crate::glass::logo;

const COVER: f32 = 34.0;
/// Between the groups, and around them at the ends of the capsule.
const GAP: f32 = 12.0;

/// The part of the bar between the transport and the buttons after the song.
pub(super) fn song_area(area: Rect, show: PlayerButtons) -> Rect {
    Rect {
        min: vec2(transport(area, show).max.x + GAP, area.min.y),
        max: vec2(trailing(area, show).min.x - GAP, area.max.y),
    }
}

fn transport(area: Rect, show: PlayerButtons) -> Rect {
    let modes = [show.shuffle, show.previous, show.next, show.repeat];
    let buttons = 1 + modes.into_iter().filter(|shown| *shown).count();
    let top = area.center().y - CONTROL * 0.5;
    rect(area.min.x + GAP, top, CONTROL * buttons as f32, CONTROL)
}

fn trailing(area: Rect, show: PlayerButtons) -> Rect {
    let width = CONTROL * controls::trailing_count(show);
    let top = area.center().y - CONTROL * 0.5;
    rect(area.max.x - GAP - width, top, width, CONTROL)
}

impl GlassApp {
    pub(super) fn player_bar(&mut self, ui: &mut Ui, app: &App, area: Rect) {
        let show = app.services.config.lock().ui.player_buttons;
        // How far the bar is from its rest to the song.
        let awake = ui.make_id("player-awake");
        let playing = app.now.is_some();
        let awake = ui
            .ctx
            .animate_bool(awake, playing, Tuning::new(0.5, 0.86))
            .clamp(0.0, 1.0);
        ui.spacing = 0.0;
        ui.row_in_rect("player-transport", transport(area, show), |ui| {
            let opacity = ui.opacity;
            let modes = opacity * lerp(0.5, 1.0, awake);
            if show.shuffle {
                ui.opacity = modes;
                self.shuffle_button(ui, app);
                ui.opacity = opacity;
            }
            self.transport_buttons(ui, app, show.previous, show.next);
            if show.repeat {
                ui.opacity = modes;
                self.repeat_button(ui, app);
            }
        });
        self.bar_song(ui, app, song_area(area, show), awake);
        ui.row_in_rect("player-trailing", trailing(area, show), |ui| {
            self.trailing_buttons(ui, app, show);
        });
    }

    fn bar_song(&mut self, ui: &mut Ui, app: &App, area: Rect, awake: f32) {
        let turn = self.follow_turn(ui.ctx, app);
        let asleep = 1.0 - (awake * 2.2).min(1.0);
        if asleep > 0.003 {
            let color = ui.surface.secondary_color().fade(0.85 * asleep);
            let center = area.center() - vec2(0.0, 1.0);
            logo::draw_apple_growing(ui, center, 20.0, color, 0.6 + 0.4 * asleep);
        }
        let Some(track) = app.now.as_ref() else {
            return;
        };
        let opacity = ui.opacity;
        ui.opacity = opacity * ((awake - 0.3) / 0.7).max(0.0);
        // The song rises into its place.
        let area = area.translate(vec2(0.0, 8.0 * (1.0 - awake)));
        let middle = area.center().y - 2.0;

        let art = rect(area.min.x, middle - COVER * 0.5, COVER, COVER);
        self.player_art(ui, app, art, turn);
        // Nothing a song offers can be done with the radio.
        let dots = if app.on_radio() { 0.0 } else { 40.0 };
        let left = art.max.x + 8.0;
        let width = area.max.x - dots - left;
        let title = rect(left, middle - 16.0, width, 17.0);
        let credits = rect(left, middle, width, 16.0);
        if dots > 0.0 {
            self.song_options(ui, app, vec2(area.max.x - 20.0, middle));
        }

        let line = rect(area.min.x, area.max.y - 12.0, area.width(), 12.0);
        let times = self.bar_progress(ui, app, line, credits);
        let lines = [(title, 13.5), (credits, 13.0)];
        self.turning_titles(ui, lines, false, turn, |me, ui, [title, credits]| {
            let badge = if track.info.explicit { 16.0 } else { 0.0 };
            let room = rect(title.min.x, title.min.y, title.width() - badge, 17.0);
            me.title_line(ui, app, room, 13.5, false);
            if track.info.explicit {
                let style = TextStyle::new(13.5).weight(Weight::Semibold);
                let end = ui
                    .layout_text(&track.title, &style)
                    .size
                    .x
                    .min(room.width());
                let at = vec2(room.min.x + end + 5.0, room.center().y - 5.5);
                crate::glyphs::EXPLICIT.draw(ui, at, 11.0, caption(ui));
            }
            if times < 0.99 {
                let opacity = ui.opacity;
                ui.opacity = opacity * (1.0 - times);
                me.credits_line(ui, app, "player-credits", credits, 13.0, false);
                ui.opacity = opacity;
            }
        });
        ui.opacity = opacity;
    }

    /// The hairline along the bottom. Under the pointer the times take the place
    /// of the `credits`: returns how much of it they have.
    fn bar_progress(&mut self, ui: &mut Ui, app: &App, line: Rect, credits: Rect) -> f32 {
        if app.on_air() {
            self.seeking = false;
            on_air(ui, line);
            return 0.0;
        }
        let id = ui.make_id("player-times");
        let open: bool = ui.ctx.get(id);
        // The duration is a button: the way to it does not close the times.
        let button = Rect {
            min: vec2(credits.max.x - TIME - 8.0, credits.min.y),
            max: vec2(credits.max.x, line.max.y),
        };
        let pointer = ui.ctx.input.pointer;
        let kept = open && pointer.is_some_and(|pointer| button.contains(pointer));
        let open = self.scrubber(ui, app, line, 2.0) || kept;
        ui.ctx.set(id, open);
        let shown = ui.ctx.animate_bool(id.with("shown"), open, Tuning::SNAP);
        if shown > 0.01 {
            let opacity = ui.opacity;
            ui.opacity = opacity * shown;
            self.times(ui, app, credits);
            ui.opacity = opacity;
        }
        shown
    }

    /// The dots that open the menu of the song.
    fn song_options(&mut self, ui: &mut Ui, app: &App, center: Vec2) {
        let area = Rect::from_center_size(center, Vec2::splat(CONTROL));
        let mut response = ui.in_rect("player-options", area, |ui| {
            let (button, color) = bare_button(ui, tr("More Options"), true);
            ui.painter().icon(center, 20.0, Icon::Ellipsis, color);
            button
        });
        let Some(track) = app.now.clone() else {
            return;
        };
        response.secondary_clicked |= response.clicked;
        if response.secondary_clicked || ui.ctx.popup_open(response.id.with("ctx")) {
            self.track_menu(ui, &response, &track, app);
        }
    }
}

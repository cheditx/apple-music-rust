//! Match completed clicks to the same song and row, including duplicate songs.
//! The window host already handles pointer distance, timing and cancellation.
use crate::App;
use rust_glass::prelude::*;

#[derive(Clone, Copy, Default)]
struct Clicks {
    previous: Option<Id>,
    artwork_played: Option<f64>,
    pressed: Option<(Id, bool, bool)>,
}

impl Clicks {
    fn press(&mut self, id: Id, double: bool, now: f64) {
        let previous = self.previous.take();
        let played = self.artwork_played.take();
        self.pressed = Some((
            id,
            double && previous == Some(id),
            // A queue row may disappear as soon as its cover starts playing.
            // Ignore the second click even if another row now occupies it.
            double && played.is_some_and(|at| now - at < 0.35),
        ));
    }

    fn release(&mut self, id: Id, play_button: bool, artwork: bool, now: f64) -> Option<bool> {
        let (pressed, second, already_played) = self.pressed.take()?;
        if pressed != id || already_played {
            return None;
        }
        if artwork {
            // A double click on a cover must not start the song twice.
            self.artwork_played = Some(now);
        }
        let play = play_button || artwork || second;
        if !play {
            self.previous = Some(id);
        }
        Some(play)
    }
}

/// Only a mouse click on the body of a row can require a second click.
/// Read the preference on input, never for every visible song on a frame.
pub(super) fn play(
    ui: &mut Ui,
    app: &App,
    row: &Response,
    track: &am_core::Track,
    has_play_button: bool,
) -> bool {
    play_with_art(ui, app, row, track, has_play_button, None)
}

/// A cover is a direct playback target, while the rest of the row retains
/// its selection behavior. Use the painted cover bounds for the hit test.
pub(super) fn play_with_art(
    ui: &mut Ui,
    app: &App,
    row: &Response,
    track: &am_core::Track,
    has_play_button: bool,
    artwork: Option<Rect>,
) -> bool {
    if !(row.pressed || row.clicked()) || track.info.unavailable {
        return false;
    }
    if !app.services.config.lock().ui.double_click_songs || ui.ctx.input.touch {
        return row.clicked();
    }
    if row.clicked() && !row.released {
        // Keyboard or an accessibility action. Keep Space out of the global shortcut.
        if ui.ctx.shows_focus(row.id) {
            ui.ctx.input.take_key(rust_glass::input::Key::Space);
        }
        return true;
    }

    let key = Id::new("song-row-clicks");
    let id = row.id.with((
        &track.id,
        std::mem::discriminant(&app.screen),
        app.detail_generation,
    ));
    let mut clicks: Clicks = ui.ctx.get(key);
    if row.pressed {
        clicks.press(id, row.double_clicked, ui.ctx.time);
    }
    let mut play = false;
    if row.clicked() {
        let icon = Rect::from_center_size(
            vec2(row.rect.max.x - 22.0, row.rect.center().y),
            Vec2::splat(42.0),
        );
        let direct = has_play_button
            && icon.contains(ui.ctx.input.press_origin)
            && row.pointer.is_some_and(|p| icon.contains(p));
        let cover = artwork.is_some_and(|art| {
            art.contains(ui.ctx.input.press_origin) && row.pointer.is_some_and(|p| art.contains(p))
        });
        if let Some(start) = clicks.release(id, direct, cover, ui.ctx.time) {
            play = start;
            if !play {
                ui.ctx.move_focus_to(row.id);
            }
        }
    }
    ui.ctx.set(key, clicks);
    play
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_click_must_finish_on_the_same_song_and_row() {
        let first = Id::new("row").with("one");
        let changed = Id::new("row").with("two");
        let duplicate = Id::new("another row").with("one");
        let mut clicks = Clicks::default();
        clicks.press(first, false, 0.0);
        assert_eq!(clicks.release(first, false, false, 0.0), Some(false));
        clicks.press(first, true, 0.1);
        assert_eq!(clicks.release(first, false, false, 0.1), Some(true));
        assert_eq!(clicks.release(first, false, false, 0.1), None);

        for other in [changed, duplicate] {
            clicks.press(first, false, 0.0);
            assert_eq!(clicks.release(first, false, false, 0.0), Some(false));
            clicks.press(other, true, 0.1);
            assert_eq!(clicks.release(other, false, false, 0.1), Some(false));
        }
    }

    #[test]
    fn dragging_or_waiting_does_not_start_a_song_but_its_button_does() {
        let id = Id::new("song");
        let mut clicks = Clicks::default();
        clicks.press(id, false, 0.0);
        // A drag has no completed click.
        clicks.press(id, true, 0.1);
        assert_eq!(clicks.release(id, false, false, 0.1), Some(false));
        clicks.press(id, false, 0.2);
        assert_eq!(clicks.release(id, false, false, 0.2), Some(false));
        clicks.press(id, true, 0.3);
        assert_eq!(clicks.release(Id::new("replaced"), false, false, 0.3), None);
        clicks.press(id, false, 0.4);
        assert_eq!(clicks.release(id, true, false, 0.4), Some(true));
    }

    #[test]
    fn a_cover_plays_once_and_a_second_click_does_not_restart_it() {
        let id = Id::new("song");
        let other = Id::new("other row");
        let mut clicks = Clicks::default();
        clicks.press(id, false, 0.0);
        assert_eq!(clicks.release(id, false, true, 0.0), Some(true));
        clicks.press(id, true, 0.1);
        assert_eq!(clicks.release(id, false, true, 0.1), None);

        // An independent click can play the cover again.
        clicks.press(id, false, 0.2);
        assert_eq!(clicks.release(id, false, true, 0.2), Some(true));
        // The next queue row may move into the same place after playback starts.
        clicks.press(other, true, 0.3);
        assert_eq!(clicks.release(other, false, true, 0.3), None);

        clicks.press(id, false, 1.0);
        assert_eq!(clicks.release(id, false, true, 1.0), Some(true));
        // A later double click elsewhere must not be suppressed by stale state.
        clicks.press(other, true, 2.0);
        assert_eq!(clicks.release(other, false, true, 2.0), Some(true));
    }
}

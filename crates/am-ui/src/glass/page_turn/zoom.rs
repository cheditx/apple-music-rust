//! A page that comes out of the cover that was pressed and goes back into it.
//! Measured frame by frame on Music for iOS 27.

use rust_glass::prelude::*;
use rust_glass::{PaintedImage, Pose};

use super::{held, CORNER, DIM};

/// The size of the page behind, when it is the furthest.
const BEHIND: f32 = 0.93;
/// The corners of a cover.
const COVER_CORNER: f32 = 8.0;

/// The page `there` of the way out of the cover, from 0 to 1.
#[derive(Clone, Copy)]
pub(super) struct Zoom {
    there: f32,
    opens: bool,
}

impl Zoom {
    pub(super) fn opening(there: f32) -> Self {
        Self { there, opens: true }
    }

    pub(super) fn closing(back: f32) -> Self {
        Self {
            there: 1.0 - back,
            opens: false,
        }
    }

    /// What shows of the page. On its way out it first widens, then it goes up
    /// and gets longer; on its way back its top comes down first.
    pub(super) fn frame(self, card: Rect, window: Rect) -> Rect {
        let wide = self.there;
        let (up, long) = match self.opens {
            true => (wide.powf(2.2), wide.powf(1.35)),
            false => (1.0 - (1.0 - wide).powf(0.75), wide),
        };
        let between = |from: f32, to: f32, there: f32| from + (to - from) * there;
        rect(
            between(card.min.x, window.min.x, wide),
            between(card.min.y, window.min.y, up),
            between(card.width(), window.width(), wide),
            between(card.height(), window.height(), long),
        )
    }

    /// How much is seen of the page and of the cover over the top of it. The
    /// cover is not seen in its own place: the card there has words on it.
    fn seen(self) -> (f32, f32) {
        if self.opens {
            let page = smooth(0.15, 0.65, self.there);
            return (page, (1.0 - page).min(self.there * 12.0));
        }
        let back = 1.0 - self.there;
        let cover = (back * 3.0).min(1.0 - smooth(0.96, 1.0, back));
        (1.0 - smooth(0.25, 0.95, back), cover)
    }

    /// As round as the cover at one end, as square as the window at the other.
    pub(super) fn mask(self, ui: &mut Ui, frame: Rect) -> u32 {
        let way = self.there * (1.0 - self.there) * 4.0;
        held(ui, frame, COVER_CORNER * (1.0 - self.there) + CORNER * way)
    }

    /// Where the page goes, that was painted over the whole window.
    pub(super) fn page(self, frame: Rect, window: Rect, mask: u32) -> Pose {
        Pose {
            scale: frame.width() / window.width(),
            opacity: self.seen().0,
            mask,
            ..Pose::moved(frame.min)
        }
    }

    /// Paints the cover over the top of the page.
    pub(super) fn cover(self, ui: &mut Ui, card: &PaintedImage, frame: Rect, mask: u32) {
        let mark = ui.paint_mark();
        ui.repaint(card);
        let pose = Pose {
            from: card.rect.min,
            to: frame.min,
            scale: frame.width() / card.rect.width(),
            opacity: self.seen().1,
            mask,
        };
        ui.pose_since(mark, pose);
    }

    /// Where the page behind goes, and how dark it gets.
    pub(super) fn behind(self, window: Rect) -> (Pose, f32) {
        let middle = window.center();
        let pose = Pose {
            from: middle,
            scale: 1.0 - (1.0 - BEHIND) * self.there,
            ..Pose::moved(middle)
        };
        (pose, DIM * self.there)
    }
}

fn smooth(from: f32, to: f32, at: f32) -> f32 {
    let at = ((at - from) / (to - from)).clamp(0.0, 1.0);
    at * at * (3.0 - 2.0 * at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect {
        min: Vec2::ZERO,
        max: vec2(390.0, 844.0),
    };
    const CARD: Rect = Rect {
        min: vec2(20.0, 120.0),
        max: vec2(176.0, 276.0),
    };

    #[test]
    fn a_page_goes_from_the_cover_to_the_window_and_back() {
        for (zoom, place) in [
            (Zoom::opening(0.0), CARD),
            (Zoom::opening(1.0), WINDOW),
            (Zoom::closing(0.0), WINDOW),
            (Zoom::closing(1.0), CARD),
        ] {
            let frame = zoom.frame(CARD, WINDOW);
            assert!((frame.min - place.min).length() < 0.01, "{frame:?}");
            assert!((frame.size() - place.size()).length() < 0.01, "{frame:?}");
        }
        assert_eq!(Zoom::opening(0.0).seen(), (0.0, 0.0));
        assert_eq!(Zoom::opening(1.0).seen(), (1.0, 0.0));
        assert_eq!(Zoom::closing(0.0).seen(), (1.0, 0.0));
        assert_eq!(Zoom::closing(1.0).seen(), (0.0, 0.0));
    }

    #[test]
    fn a_page_widens_before_it_goes_up() {
        // One moment of the film: 45 % of the width, 16 % of the way up.
        let frame = Zoom::opening(0.45).frame(CARD, WINDOW);
        let up = (CARD.min.y - frame.min.y) / CARD.min.y;
        assert!((up - 0.17).abs() < 0.02, "{up}");
        let long = (frame.height() - CARD.height()) / (WINDOW.height() - CARD.height());
        assert!((long - 0.35).abs() < 0.03, "{long}");
    }
}

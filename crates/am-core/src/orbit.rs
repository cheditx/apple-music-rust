//! The sound that goes around the head, known in short videos as "4D" to "8D"
//! audio: where it is at each moment of a lap.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

/// The way the sound takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Path {
    #[default]
    Off,
    /// From one ear to the other and back, in front.
    Sides,
    Circle,
    /// Two loops, one on each side.
    Eight,
}

/// How the speed changes on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ease {
    #[default]
    Even,
    In,
    Out,
    InOut,
    /// The curve drawn by the user.
    Custom,
}

/// What is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Orbit {
    pub path: Path,
    /// How long a lap takes.
    pub seconds: f32,
    /// From the middle of the head, 0, to all the way out, 1.
    pub width: f32,
    pub ease: Ease,
    /// The two handles of the curve of [`Ease::Custom`]: x1, y1, x2, y2.
    pub curve: [f32; 4],
}

impl Default for Orbit {
    fn default() -> Self {
        Self::new(Path::Off, 10.0, 0.8)
    }
}

impl Orbit {
    pub const SECONDS: (f32, f32) = (3.0, 30.0);

    pub const fn new(path: Path, seconds: f32, width: f32) -> Self {
        Self {
            path,
            seconds,
            width,
            ease: Ease::Even,
            curve: [0.42, 0.0, 0.58, 1.0],
        }
    }

    pub fn is_off(&self) -> bool {
        self.path == Path::Off
    }

    /// Within what makes sense, whatever was read from a file.
    pub fn sane(self) -> Self {
        let usual = Self::default();
        if self.is_off() {
            return usual;
        }
        let within = |value: f32, least: f32, most: f32, usual: f32| {
            if value.is_finite() {
                value.clamp(least, most)
            } else {
                usual
            }
        };
        let (least, most) = Self::SECONDS;
        Self {
            seconds: within(self.seconds, least, most, usual.seconds),
            width: within(self.width, 0.0, 1.0, usual.width),
            curve: std::array::from_fn(|at| within(self.curve[at], 0.0, 1.0, usual.curve[at])),
            ..self
        }
    }

    /// The handles of the curve in use.
    pub fn handles(&self) -> [f32; 4] {
        match self.ease {
            Ease::Even => [1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0],
            Ease::In => [0.42, 0.0, 1.0, 1.0],
            Ease::Out => [0.0, 0.0, 0.58, 1.0],
            Ease::InOut => [0.42, 0.0, 0.58, 1.0],
            Ease::Custom => self.curve,
        }
    }

    /// How far along a stroke the sound is, when so much of its time went by:
    /// the cubic Bézier curve of the handles, as in CSS.
    pub fn eased(&self, time: f32) -> f32 {
        let time = time.clamp(0.0, 1.0);
        if self.ease == Ease::Even {
            return time;
        }
        let [x1, y1, x2, y2] = self.handles();
        let bezier = |a: f32, b: f32, t: f32| {
            let rest = 1.0 - t;
            3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
        };
        // The x of the curve never goes back, so it can be halved into.
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..16 {
            let middle = (low + high) * 0.5;
            if bezier(x1, x2, middle) < time {
                low = middle;
            } else {
                high = middle;
            }
        }
        bezier(y1, y2, (low + high) * 0.5)
    }

    /// Where the sound is when `lap` of a lap went by: to the right and to the
    /// front, each from -1 to 1. A lap has two strokes, each with the curve.
    pub fn place(&self, lap: f32) -> (f32, f32) {
        let stroke = lap.rem_euclid(1.0) * 2.0;
        let done = self.eased(stroke.fract());
        let along = (stroke.floor() + done) * 0.5;
        let (sin, cos) = (along * TAU).sin_cos();
        let (right, front) = match self.path {
            Path::Off => (0.0, 1.0),
            Path::Sides if stroke < 1.0 => (2.0 * done - 1.0, 1.0),
            Path::Sides => (1.0 - 2.0 * done, 1.0),
            Path::Circle => (sin, cos),
            Path::Eight => (sin, (along * 2.0 * TAU).sin()),
        };
        (right * self.width, front * self.width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_path_is_closed_and_stays_inside() {
        for path in [Path::Sides, Path::Circle, Path::Eight] {
            for ease in [Ease::Even, Ease::In, Ease::Out, Ease::InOut, Ease::Custom] {
                let orbit = Orbit {
                    ease,
                    ..Orbit::new(path, 8.0, 1.0)
                };
                let mut last = orbit.place(0.0);
                for step in 1..=10_000 {
                    let at = orbit.place(step as f32 / 10_000.0);
                    assert!(at.0.abs() <= 1.001 && at.1.abs() <= 1.001);
                    // No jump, also where a stroke or a lap begins.
                    let jump = (at.0 - last.0).hypot(at.1 - last.1);
                    assert!(jump < 0.02, "{path:?} {ease:?} {step}: {jump}");
                    last = at;
                }
            }
        }
    }

    #[test]
    fn the_curve_goes_from_start_to_end_and_slows_where_asked() {
        let with = |ease| Orbit {
            ease,
            ..Orbit::new(Path::Circle, 8.0, 1.0)
        };
        for ease in [Ease::Even, Ease::In, Ease::Out, Ease::InOut] {
            assert!(with(ease).eased(0.0).abs() < 1e-3);
            assert!((with(ease).eased(1.0) - 1.0).abs() < 1e-3);
        }
        assert!(with(Ease::In).eased(0.25) < 0.2);
        assert!(with(Ease::Out).eased(0.25) > 0.3);
        assert!((with(Ease::InOut).eased(0.5) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_wrong_value_becomes_one_that_makes_sense() {
        let wrong = Orbit {
            curve: [f32::NAN, -1.0, 2.0, 0.5],
            ..Orbit::new(Path::Circle, 0.0, 9.0)
        }
        .sane();
        assert_eq!((wrong.seconds, wrong.width), (3.0, 1.0));
        assert_eq!(wrong.curve, [0.42, 0.0, 1.0, 0.5]);
        assert_eq!(Orbit::new(Path::Off, 5.0, 0.1).sane(), Orbit::default());
    }
}

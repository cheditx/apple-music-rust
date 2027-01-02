//! The movement of [`am_core::orbit::Orbit`] around the head, made for
//! headphones: the ear on the far side hears later, softer and duller, and what
//! is behind is a little duller for both. It works on the two front channels of
//! the sound that goes to the device, before the reverb, so the room stays still.

use am_core::orbit::Orbit;

/// The longest a sound takes to go from one ear to the other, in seconds.
const ACROSS: f32 = 0.000_63;
/// Samples kept for that, enough up to 768 kHz.
const KEPT: usize = 512;
/// Frames between two looks at where the sound is.
const PACE: usize = 32;

#[derive(Clone, Copy)]
struct Ear {
    late: [f32; KEPT],
    /// The sound without its high part.
    dull: f32,
}

impl Default for Ear {
    fn default() -> Self {
        Self {
            late: [0.0; KEPT],
            dull: 0.0,
        }
    }
}

#[derive(Default)]
pub(crate) struct Mover {
    ears: [Ear; 2],
    at: usize,
    pace: usize,
    /// How much of a lap went by.
    lap: f64,
    /// Where the sound is, and how that changes at each frame.
    place: (f32, f32),
    step: (f32, f32),
    /// The movement being made, which goes on while it fades away.
    orbit: Orbit,
    /// How much of it is heard, on its way to all or nothing.
    amount: f32,
}

impl Mover {
    /// Whether samples are being changed.
    pub fn is_heard(&self) -> bool {
        self.amount > 0.0
    }

    /// How much of a lap went by, while there is a movement.
    pub fn lap(&self) -> Option<f32> {
        self.is_heard().then_some(self.lap as f32)
    }

    /// Moves the `got` frames of `sound`, made of 32 bit floats.
    pub fn apply(
        &mut self,
        sound: &mut [u8],
        got: usize,
        (channels, rate): (usize, u32),
        asked: Orbit,
    ) {
        let goal = if asked.is_off() { 0.0 } else { 1.0 };
        if channels < 2 || rate == 0 || (goal == 0.0 && !self.is_heard()) {
            return;
        }
        if !asked.is_off() {
            self.orbit = asked;
        }
        if !self.is_heard() {
            *self = Self {
                orbit: self.orbit,
                // It leaves from the middle.
                place: (0.0, 1.0),
                ..Self::default()
            };
        }
        let per_second = rate as f32;
        let approach = 1.0 - (-1.0 / (0.15 * per_second)).exp();
        let muffle = 1.0 - (-std::f32::consts::TAU * 2_200.0 / per_second).exp();
        let longest = (ACROSS * per_second).min((KEPT - 2) as f32);
        for frame in sound.chunks_exact_mut(channels * 4).take(got) {
            if self.pace == 0 {
                self.lap = (self.lap
                    + PACE as f64 / (f64::from(self.orbit.seconds) * f64::from(rate)))
                .fract();
                let to = self.orbit.place(self.lap as f32);
                // Never in one step: a new path is reached by gliding to it.
                let most = PACE as f32 / (0.2 * per_second);
                let toward = |from: f32, to: f32| (to - from).clamp(-most, most) / PACE as f32;
                self.step = (toward(self.place.0, to.0), toward(self.place.1, to.1));
            }
            self.pace = (self.pace + 1) % PACE;
            self.place.0 += self.step.0;
            self.place.1 += self.step.1;
            self.amount += (goal - self.amount) * approach;
            if goal == 0.0 && self.amount < 1e-4 {
                self.amount = 0.0;
                return;
            }

            let read = |at: usize, frame: &[u8]| {
                let at = at * 4;
                f32::from_le_bytes([frame[at], frame[at + 1], frame[at + 2], frame[at + 3]])
            };
            let (left, right) = (read(0, frame), read(1, frame));
            let side = (self.place.0 * self.amount).clamp(-1.0, 1.0);
            let behind = (-self.place.1 * self.amount).clamp(0.0, 1.0);
            // The song gathers into one source, which can be told where it is.
            let gathered = 0.5 * self.orbit.width * self.amount;
            let middle = (left + right) * 0.5;

            self.at = (self.at + 1) % KEPT;
            for (index, sample) in [left, right].into_iter().enumerate() {
                let ear = &mut self.ears[index];
                ear.late[self.at] = sample + (middle - sample) * gathered;
                let toward = if index == 0 { -side } else { side };
                let (near, far) = (toward.max(0.0), (-toward).max(0.0));

                let delay = far * longest;
                let whole = delay as usize;
                let first = ear.late[(self.at + KEPT - whole) % KEPT];
                let second = ear.late[(self.at + KEPT - whole - 1) % KEPT];
                let heard = first + (second - first) * (delay - whole as f32);

                ear.dull += (heard - ear.dull) * muffle;
                let shade = (far * 0.75 + behind * 0.45).min(1.0);
                let gain = (1.0 + 0.12 * near - 0.6 * far) * (1.0 - 0.18 * behind);
                let new = (heard + (ear.dull - heard) * shade) * gain;
                frame[index * 4..index * 4 + 4].copy_from_slice(&new.to_le_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use am_core::orbit::Path;

    use super::*;

    const RATE: u32 = 48_000;

    fn run(mover: &mut Mover, sound: &[(f32, f32)], asked: Orbit) -> Vec<(f32, f32)> {
        let mut bytes: Vec<u8> = sound
            .iter()
            .flat_map(|(l, r)| [l.to_le_bytes(), r.to_le_bytes()].concat())
            .collect();
        for piece in bytes.chunks_mut(480 * 8) {
            let frames = piece.len() / 8;
            mover.apply(piece, frames, (2, RATE), asked);
        }
        let read = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        bytes
            .chunks_exact(8)
            .map(|b| (read(b), read(&b[4..])))
            .collect()
    }

    fn tone(frames: usize) -> Vec<(f32, f32)> {
        (0..frames)
            .map(|i| (std::f32::consts::TAU * 300.0 * i as f32 / RATE as f32).sin() * 0.5)
            .map(|x| (x, x))
            .collect()
    }

    fn power(sound: &[(f32, f32)], ear: usize) -> f32 {
        let pick = |s: &(f32, f32)| if ear == 0 { s.0 } else { s.1 };
        sound.iter().map(|s| pick(s) * pick(s)).sum::<f32>() / sound.len() as f32
    }

    #[test]
    fn without_a_movement_no_sample_changes() {
        let sound = tone(9_600);
        let out = run(&mut Mover::default(), &sound, Orbit::default());
        assert_eq!(out, sound);
    }

    #[test]
    fn the_sound_goes_from_one_ear_to_the_other() {
        let orbit = Orbit::new(Path::Circle, 4.0, 1.0);
        let mut mover = Mover::default();
        let out = run(&mut mover, &tone(RATE as usize * 8), orbit);
        // In the second lap: at a quarter it is right, at three quarters left.
        let around = |second: f32| {
            let from = (second * RATE as f32) as usize - 2_400;
            &out[from..from + 4_800]
        };
        assert!(power(around(5.0), 1) > power(around(5.0), 0) * 3.0);
        assert!(power(around(7.0), 0) > power(around(7.0), 1) * 3.0);
        // Never much louder than it was.
        assert!(out.iter().all(|(l, r)| l.abs().max(r.abs()) < 0.6));
    }

    #[test]
    fn turning_it_on_and_off_makes_no_step_and_ends_untouched() {
        let mut mover = Mover::default();
        let sound = tone(RATE as usize * 6);
        let mut out = run(
            &mut mover,
            &sound[..96_000],
            Orbit::new(Path::Sides, 3.0, 1.0),
        );
        out.extend(run(
            &mut mover,
            &sound[96_000..192_000],
            Orbit::new(Path::Eight, 3.0, 1.0),
        ));
        out.extend(run(&mut mover, &sound[192_000..], Orbit::default()));
        // The wave alone moves by less than 0.02.
        let steps = out.windows(2).map(|w| (w[1].0 - w[0].0).abs());
        assert!(steps.fold(0f32, f32::max) < 0.05);
        assert!(!mover.is_heard() && mover.lap().is_none());
        assert_eq!(out[out.len() - 480..], sound[sound.len() - 480..]);
    }
}

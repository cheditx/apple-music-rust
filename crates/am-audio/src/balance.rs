//! Real-time L/R channel balance stage.
//!
//! Strictly attenuation-only so centered playback is bit-identical and panning
//! can never boost peaks into the lookahead limiter. Holds only scalar `f64`
//! state: zero heap allocations or deallocations on the audio thread.

/// Linear ramp duration when channel balance changes, in seconds.
pub const RAMP_SECS: f64 = 0.010;

/// Perceptual attenuation curve constants mirrored from `crates/am-ui/src/volume.rs`
/// so `am-audio` stays independent of `am-ui`.
const RANGE_DB: f64 = 40.0;
const FADE: f64 = 0.1;

/// Clamps `balance` into `[-1.0, 1.0]`, mapping non-finite values and `-0.0` to `0.0`.
#[inline]
pub fn sanitize(balance: f32) -> f64 {
    if balance.is_finite() {
        let clamped = f64::from(balance).clamp(-1.0, 1.0);
        if clamped == 0.0 {
            0.0
        } else {
            clamped
        }
    } else {
        0.0
    }
}

/// Perceptual 40 dB taper-to-zero gain for normalized level `0.0..=1.0`.
#[inline]
fn taper_gain(level: f64) -> f64 {
    let level = level.clamp(0.0, 1.0);
    if level == 0.0 {
        0.0
    } else if level >= 1.0 {
        1.0
    } else if level < FADE {
        10.0f64.powf((FADE - 1.0) * RANGE_DB / 20.0) * (level / FADE)
    } else {
        10.0f64.powf((level - 1.0) * RANGE_DB / 20.0)
    }
}

/// Attenuation factor for balance magnitude `amount` in `[0.0, 1.0]`.
#[inline]
fn atten(amount: f64) -> f64 {
    taper_gain(1.0 - amount.clamp(0.0, 1.0))
}

#[inline]
fn target_gains_sanitized(balance: f64) -> (f64, f64) {
    if balance == 0.0 {
        (1.0, 1.0)
    } else if balance < 0.0 {
        (1.0, atten(balance.abs()))
    } else {
        (atten(balance), 1.0)
    }
}

/// Target `(left, right)` linear gains for `balance` in `[-1.0, 1.0]`.
#[inline]
pub fn target_gains(balance: f32) -> (f64, f64) {
    target_gains_sanitized(sanitize(balance))
}

#[inline]
fn ramp_toward(current: f64, target: f64, step: f64) -> f64 {
    let diff = target - current;
    if diff.abs() <= step {
        target
    } else if diff > 0.0 {
        current + step
    } else {
        current - step
    }
}

#[inline]
fn apply_channel(bytes: &mut [u8], gain: f64) {
    let sample = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let out = if !sample.is_finite() || gain == 0.0 {
        0.0
    } else {
        (f64::from(sample) * gain) as f32
    };
    bytes.copy_from_slice(&out.to_le_bytes());
}

/// Scalar-state smoothed stereo balance stage (attenuation-only).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChannelBalance {
    gain_l: f64,
    gain_r: f64,
}

impl Default for ChannelBalance {
    fn default() -> Self {
        Self {
            gain_l: 1.0,
            gain_r: 1.0,
        }
    }
}

impl ChannelBalance {
    /// Applies L/R balance to `got` interleaved 32-bit float frames in place.
    ///
    /// Self-bypasses with bit-identical passthrough only when `target == 0.0`
    /// and both smoothed gains have settled back to `1.0`. On layouts with
    /// fewer than 2 channels, snaps internal gains to target without touching
    /// mono samples.
    pub(crate) fn apply(
        &mut self,
        sound: &mut [u8],
        got: usize,
        (channels, rate): (usize, u32),
        balance: f32,
    ) {
        let target = sanitize(balance);
        let (target_l, target_r) = target_gains_sanitized(target);
        if channels < 2 {
            self.gain_l = target_l;
            self.gain_r = target_r;
            return;
        }
        if got == 0 || (target == 0.0 && self.gain_l == 1.0 && self.gain_r == 1.0) {
            return;
        }

        let step = 1.0 / (RAMP_SECS * f64::from(rate.max(1)));
        let width = channels * 4;
        for frame in sound.chunks_exact_mut(width).take(got) {
            self.gain_l = ramp_toward(self.gain_l, target_l, step);
            self.gain_r = ramp_toward(self.gain_r, target_r, step);
            apply_channel(&mut frame[0..4], self.gain_l);
            apply_channel(&mut frame[4..8], self.gain_r);
            for bytes in frame[8..].chunks_exact_mut(4) {
                let sample = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if !sample.is_finite() {
                    bytes.copy_from_slice(&0.0f32.to_le_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn to_bytes(samples: &[f32]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    fn from_bytes(bytes: &[u8]) -> Vec<f32> {
        bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect()
    }

    #[test]
    fn attenuation_only_and_curve_parity_invariants() {
        assert_eq!(sanitize(-0.0), 0.0);
        assert_eq!(sanitize(f32::NAN), 0.0);
        assert_eq!(sanitize(f32::INFINITY), 0.0);
        assert_eq!(sanitize(f32::NEG_INFINITY), 0.0);
        assert_eq!(sanitize(-2.5), -1.0);
        assert_eq!(sanitize(3.5), 1.0);

        assert_eq!(target_gains(0.0), (1.0, 1.0));
        assert_eq!(target_gains(-0.0), (1.0, 1.0));
        assert_eq!(target_gains(-1.0), (1.0, 0.0));
        assert_eq!(target_gains(1.0), (0.0, 1.0));
        assert_eq!(target_gains(f32::NAN), (1.0, 1.0));

        let mut prev_r = 1.0;
        let mut prev_l = 1.0;
        for step in 1..=100 {
            let mag = step as f32 / 100.0;
            let (l_left, r_left) = target_gains(-mag);
            let (l_right, r_right) = target_gains(mag);

            assert_eq!(l_left, 1.0);
            assert_eq!(r_right, 1.0);
            assert_eq!(r_left, l_right);
            assert!((0.0..1.0).contains(&r_left));
            assert!(r_left < prev_r, "not strictly decreasing at {mag}");
            assert!(l_right < prev_l, "not strictly decreasing at {mag}");
            prev_r = r_left;
            prev_l = l_right;

            // Mirror check against the 40 dB + linear-below-0.1 curve from am-ui/src/volume.rs.
            let pos = 1.0 - f64::from(mag);
            let expected = if pos == 0.0 {
                0.0
            } else if pos < 0.1 {
                10.0f64.powf((0.1 - 1.0) * 40.0 / 20.0) * (pos / 0.1)
            } else {
                10.0f64.powf((pos - 1.0) * 40.0 / 20.0)
            };
            assert!(
                (r_left - expected).abs() < 1e-12,
                "mag={mag}: {r_left} vs {expected}"
            );
        }
    }

    #[test]
    fn hard_mute_at_extremes_writes_clean_zero_bits() {
        let mut bal = ChannelBalance::default();
        let frames = 1_000;
        let input: Vec<f32> = (0..frames).flat_map(|_| [-0.75f32, -0.5f32]).collect();

        let mut left_bytes = to_bytes(&input);
        bal.apply(&mut left_bytes, frames, (2, RATE), -1.0);
        let left_out = from_bytes(&left_bytes);
        let last_frame = &left_out[(frames - 1) * 2..];
        assert_eq!(last_frame[0], -0.75);
        assert_eq!(last_frame[1].to_bits(), 0.0f32.to_bits());

        let mut right_bytes = to_bytes(&input);
        bal.apply(&mut right_bytes, frames, (2, RATE), 1.0);
        let right_out = from_bytes(&right_bytes);
        let last_frame = &right_out[(frames - 1) * 2..];
        assert_eq!(last_frame[0].to_bits(), 0.0f32.to_bits());
        assert_eq!(last_frame[1], -0.5);
    }

    #[test]
    fn smooth_10ms_ramp_is_continuous_and_reaches_target() {
        let mut bal = ChannelBalance::default();
        let ramp_frames = (RAMP_SECS * f64::from(RATE)).round() as usize;
        assert_eq!(ramp_frames, 480);

        let block_frames = 600;
        let input = vec![1.0f32; block_frames * 2];
        let step = 1.0 / (RAMP_SECS * f64::from(RATE));

        // 0.0 -> -1.0: R ramps 1.0 -> 0.0 over 480 frames, L stays 1.0.
        let mut bytes = to_bytes(&input);
        bal.apply(&mut bytes, block_frames, (2, RATE), -1.0);
        let out = from_bytes(&bytes);
        let mut prev_r = 1.0f32;
        for f in 0..block_frames {
            let l = out[f * 2];
            let r = out[f * 2 + 1];
            assert_eq!(l, 1.0);
            let delta = (r - prev_r).abs() as f64;
            assert!(delta <= step + 1e-6, "frame {f} jumped by {delta}");
            prev_r = r;
        }
        assert!(
            out[(ramp_frames - 1) * 2 + 1] <= 1e-6,
            "r at frame {} = {}",
            ramp_frames - 1,
            out[(ramp_frames - 1) * 2 + 1]
        );
        assert_eq!(out[ramp_frames * 2 + 1].to_bits(), 0.0f32.to_bits());
        assert_eq!(bal.gain_l, 1.0);
        assert_eq!(bal.gain_r, 0.0);

        // -1.0 -> +1.0: L ramps 1.0 -> 0.0, R ramps 0.0 -> 1.0 simultaneously.
        let mut bytes = to_bytes(&input);
        bal.apply(&mut bytes, block_frames, (2, RATE), 1.0);
        let out = from_bytes(&bytes);
        let (mut prev_l, mut prev_r) = (1.0f32, 0.0f32);
        for f in 0..block_frames {
            let l = out[f * 2];
            let r = out[f * 2 + 1];
            assert!((l - prev_l).abs() as f64 <= step + 1e-6, "L jump at {f}");
            assert!((r - prev_r).abs() as f64 <= step + 1e-6, "R jump at {f}");
            prev_l = l;
            prev_r = r;
        }
        assert_eq!(bal.gain_l, 0.0);
        assert_eq!(bal.gain_r, 1.0);
    }

    #[test]
    fn settle_before_bypass_and_centered_bit_identical_passthrough() {
        let mut bal = ChannelBalance::default();
        let raw_samples = [
            f32::from_bits(0x8000_0000), // -0.0
            f32::from_bits(0x0000_0001), // subnormal
            0.25,
            -0.5,
        ];
        let original = to_bytes(&raw_samples);
        let mut bytes = original.clone();
        bal.apply(&mut bytes, 2, (2, RATE), 0.0);
        assert_eq!(bytes, original);

        // Also stays bypassed for -0.0 and non-finite balance inputs when settled.
        for b in [-0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut b_bytes = original.clone();
            bal.apply(&mut b_bytes, 2, (2, RATE), b);
            assert_eq!(b_bytes, original);
        }

        // Pan hard left, then return target to 0.0: must ramp back before bypassing.
        let mut warm = to_bytes(&vec![1.0f32; 600 * 2]);
        bal.apply(&mut warm, 600, (2, RATE), -1.0);
        assert_eq!((bal.gain_l, bal.gain_r), (1.0, 0.0));

        // First 100 frames at target 0.0 must still ramp instead of bypassing.
        let mut settling = to_bytes(&vec![1.0f32; 100 * 2]);
        bal.apply(&mut settling, 100, (2, RATE), 0.0);
        let out = from_bytes(&settling);
        assert!(out[1] > 0.0 && out[1] < 0.01, "first frame r={}", out[1]);
        assert!(bal.gain_r > 0.0 && bal.gain_r < 1.0);

        // Remaining 500 frames finish ramping and settle to exact 1.0.
        let mut finish = to_bytes(&vec![1.0f32; 500 * 2]);
        bal.apply(&mut finish, 500, (2, RATE), 0.0);
        assert_eq!((bal.gain_l, bal.gain_r), (1.0, 1.0));

        // Subsequent centered block is bit-identical passthrough again.
        let mut after = original.clone();
        bal.apply(&mut after, 2, (2, RATE), 0.0);
        assert_eq!(after, original);
    }

    #[test]
    fn mono_layout_snaps_state_without_modifying_samples() {
        let mut bal = ChannelBalance::default();
        let mono_raw = [0.25f32, -0.5, f32::from_bits(0x8000_0000), f32::NAN];
        let mono_orig = to_bytes(&mono_raw);
        let mut mono = mono_orig.clone();
        bal.apply(&mut mono, mono_raw.len(), (1, RATE), -1.0);
        assert_eq!(mono, mono_orig);
        assert_eq!((bal.gain_l, bal.gain_r), (1.0, 0.0));

        // Switching to stereo must start already settled at (1.0, 0.0) without stale ramp.
        let mut stereo = to_bytes(&[0.5f32, 0.5f32]);
        bal.apply(&mut stereo, 1, (2, RATE), -1.0);
        let out = from_bytes(&stereo);
        assert_eq!(out[0], 0.5);
        assert_eq!(out[1].to_bits(), 0.0f32.to_bits());

        // Switching back through mono with balance 0.0 snaps to (1.0, 1.0) -> instant bypass.
        let mut mono_reset = mono_orig.clone();
        bal.apply(&mut mono_reset, mono_raw.len(), (1, RATE), 0.0);
        assert_eq!(mono_reset, mono_orig);
        assert_eq!((bal.gain_l, bal.gain_r), (1.0, 1.0));

        let neg_zero = to_bytes(&[f32::from_bits(0x8000_0000), f32::from_bits(0x8000_0000)]);
        let mut stereo_after = neg_zero.clone();
        bal.apply(&mut stereo_after, 1, (2, RATE), 0.0);
        assert_eq!(stereo_after, neg_zero);

        // Zero channels also snaps cleanly without panicking.
        let mut empty = [];
        bal.apply(&mut empty, 0, (0, RATE), 1.0);
        assert_eq!((bal.gain_l, bal.gain_r), (0.0, 1.0));
    }

    #[test]
    fn non_finite_samples_are_sanitized_when_active() {
        let mut bal = ChannelBalance::default();
        // 4 channels: L, R, C, LFE. Non-finite samples everywhere become +0.0; valid C/LFE stay exact.
        let input = [
            f32::NAN,
            f32::INFINITY,
            0.33f32,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            f32::from_bits(0x8000_0000),
            -0.25f32,
        ];
        let mut bytes = to_bytes(&input);
        bal.apply(&mut bytes, 2, (4, RATE), -0.5);
        let out = from_bytes(&bytes);
        assert_eq!(out[0].to_bits(), 0.0f32.to_bits());
        assert_eq!(out[1].to_bits(), 0.0f32.to_bits());
        assert_eq!(out[2].to_bits(), 0.33f32.to_bits());
        assert_eq!(out[3].to_bits(), 0.0f32.to_bits());
        assert_eq!(out[4].to_bits(), 0.0f32.to_bits());
        assert_eq!(out[5].to_bits(), 0.0f32.to_bits());
        assert_eq!(out[6].to_bits(), 0x8000_0000);
        assert_eq!(out[7].to_bits(), (-0.25f32).to_bits());
    }
}

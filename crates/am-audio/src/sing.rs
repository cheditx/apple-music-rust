//! Sing: the voice of the singer, turned down while the song plays.
//!
//! A [`Separator`] finds the voice in a passage of the song. It is much slower
//! than the output, so a [`Splitter`] reads the song ahead and hands out each
//! frame together with the voice inside it. The deck takes the voice away only
//! when the frame goes to the device: moving the slider is heard at once, and
//! with the slider at the top not one sample changes.

use std::collections::VecDeque;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;

use am_core::{SampleKind, SourceQuality};
use parking_lot::Mutex;

use crate::error::Result;
use crate::source::TrackSource;

/// Rate of the passages given to the separator.
pub const RATE: u32 = 44_100;
/// Taps on each side of the rate conversion.
const TAPS: i64 = 16;
/// Seconds of song read at most in one call, while the voice isn't there yet.
const STEP: f64 = 1.5;
/// Seconds over which the voice starts to go, when Sing is turned on mid-song.
const ARRIVE: f64 = 0.15;

/// Finds the voice in passages of stereo frames at [`RATE`].
pub trait Separator: Send + Sync {
    /// Frames of one passage.
    fn frames(&self) -> usize;
    /// Frames at each end of a passage where the voice found is less sure.
    fn margin(&self) -> usize {
        0
    }
    /// Frames between the starts of two passages: they overlap and are averaged.
    fn hop(&self) -> usize {
        self.frames() / 2
    }
    /// No passage is coming for a while: what takes memory may be let go.
    fn rest(&self) {}
    /// `song` and the voice returned are interleaved, left then right.
    fn voice(&self, song: &[f32]) -> std::result::Result<Vec<f32>, String>;
}

/// What the player and the decks share.
pub struct Sing {
    /// How loud the singer is, from 0 to 1.
    level: AtomicU32,
    /// The voice is being looked for.
    engaged: AtomicBool,
    /// What is heard now has its voice apart.
    covering: AtomicBool,
    separator: Mutex<Option<Arc<dyn Separator>>>,
    failure: Mutex<Option<String>>,
}

impl Default for Sing {
    fn default() -> Self {
        Self {
            level: AtomicU32::new(1.0f32.to_bits()),
            engaged: AtomicBool::new(false),
            covering: AtomicBool::new(false),
            separator: Mutex::new(None),
            failure: Mutex::new(None),
        }
    }
}

impl Sing {
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn set_level(&self, level: f32) {
        let level = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.level.store(level.to_bits(), Ordering::Relaxed);
        if level >= 1.0 {
            self.covering.store(false, Ordering::Relaxed);
            if let Some(separator) = self.separator() {
                separator.rest();
            }
        }
    }

    pub fn is_engaged(&self) -> bool {
        self.engaged.load(Ordering::Relaxed)
    }

    pub fn engage(&self, on: bool) {
        self.engaged.store(on, Ordering::Relaxed);
        if !on {
            self.covering.store(false, Ordering::Relaxed);
        }
    }

    /// How much of the voice is taken away.
    pub(crate) fn removed(&self) -> f32 {
        if self.is_engaged() {
            1.0 - self.level()
        } else {
            0.0
        }
    }

    /// Whether the song being prepared already comes with its voice apart.
    pub fn is_covering(&self) -> bool {
        self.covering.load(Ordering::Relaxed)
    }

    pub fn has_separator(&self) -> bool {
        self.separator.lock().is_some()
    }

    pub fn set_separator(&self, separator: Option<Arc<dyn Separator>>) {
        *self.separator.lock() = separator;
        *self.failure.lock() = None;
    }

    /// Why the voice can't be looked for, once.
    pub fn take_failure(&self) -> Option<String> {
        self.failure.lock().take()
    }

    fn separator(&self) -> Option<Arc<dyn Separator>> {
        self.separator.lock().clone()
    }

    fn fail(&self, why: String) {
        tracing::warn!(%why, "the voice could not be separated");
        *self.separator.lock() = None;
        *self.failure.lock() = Some(why);
        self.covering.store(false, Ordering::Relaxed);
    }
}

type Frame = [f32; 2];
type Answer = std::result::Result<Vec<f32>, String>;

/// The thread that runs the separator for one song.
struct Worker {
    ask: Sender<(Arc<dyn Separator>, Vec<f32>)>,
    answer: Receiver<Answer>,
}

impl Worker {
    fn start() -> Option<Self> {
        let (ask, asked) = channel::<(Arc<dyn Separator>, Vec<f32>)>();
        let (tell, answer) = channel();
        std::thread::Builder::new()
            .name("audio-sing".into())
            .spawn(move || {
                for (separator, song) in asked {
                    if tell.send(separator.voice(&song)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { ask, answer })
    }
}

/// The voice of the song from the moment it was asked for. Frames are counted
/// from the start of the song, or from the last jump.
struct Voice {
    /// First frame of the song in `heard`.
    first: u64,
    heard: VecDeque<Frame>,
    /// Frames of a passage, of its unsure ends, and between two passages.
    length: usize,
    margin: usize,
    hop: usize,
    /// First frame at [`RATE`] in `at_rate`.
    rate_first: u64,
    at_rate: VecDeque<Frame>,
    /// Where the next passage begins, at [`RATE`].
    next: u64,
    asked: bool,
    /// First frame at [`RATE`] in `sum` and `weight`.
    voice_first: u64,
    sum: VecDeque<Frame>,
    weight: VecDeque<f32>,
    /// Frames at [`RATE`] before this one will not change any more.
    sure: u64,
}

/// `at` of `frames`, whose first one is `first`, between its frames.
fn between(frames: &VecDeque<Frame>, first: u64, at: f64, cut: f64) -> Frame {
    let whole = at.floor();
    let reach = (TAPS as f64 / cut).ceil() as i64;
    let mut out = [0.0f64; 2];
    let mut weights = 0.0;
    for tap in -reach + 1..=reach {
        let index = whole as i64 + tap;
        let x = (index as f64 - at) * cut;
        let span = TAPS as f64;
        if x.abs() >= span {
            continue;
        }
        let sinc = if x.abs() < 1e-9 {
            1.0
        } else {
            (PI * x).sin() / (PI * x)
        };
        let window = 0.42 + 0.5 * (PI * x / span).cos() + 0.08 * (2.0 * PI * x / span).cos();
        let weight = sinc * window;
        weights += weight;
        let place = index - first as i64;
        if let Some(frame) = usize::try_from(place).ok().and_then(|i| frames.get(i)) {
            out[0] += f64::from(frame[0]) * weight;
            out[1] += f64::from(frame[1]) * weight;
        }
    }
    let scale = if weights.abs() > 1e-9 {
        1.0 / weights
    } else {
        0.0
    };
    [(out[0] * scale) as f32, (out[1] * scale) as f32]
}

impl Voice {
    fn from(first: u64, rate: u32, separator: &dyn Separator) -> Self {
        let rate_first = (first * u64::from(RATE)).div_ceil(u64::from(rate));
        let length = separator.frames().max(8);
        let margin = separator.margin().min(length / 8);
        Self {
            first,
            heard: VecDeque::new(),
            length,
            margin,
            hop: separator.hop().clamp(1, length),
            rate_first,
            at_rate: VecDeque::new(),
            next: rate_first,
            asked: false,
            voice_first: rate_first,
            sum: VecDeque::new(),
            weight: VecDeque::new(),
            sure: rate_first,
        }
    }

    fn heard_end(&self) -> u64 {
        self.first + self.heard.len() as u64
    }

    fn rate_end(&self) -> u64 {
        self.rate_first + self.at_rate.len() as u64
    }

    /// Brings the frames at [`RATE`] up to what was read.
    fn convert(&mut self, rate: u32, ended: bool) {
        let ratio = f64::from(rate) / f64::from(RATE);
        let cut = (1.0 / ratio).min(1.0);
        let reach = (TAPS as f64 / cut).ceil() as u64;
        let end = self.heard_end();
        loop {
            let m = self.rate_end();
            let at = m as f64 * ratio;
            let needed = at as u64 + reach + 1;
            let there = if ended { at < end as f64 } else { needed < end };
            if !there {
                break;
            }
            let frame = if rate == RATE {
                self.heard[(m - self.first) as usize]
            } else {
                between(&self.heard, self.first, at, cut)
            };
            self.at_rate.push_back(frame);
        }
        // What no frame to come looks at any more.
        let keep = (self.rate_end() as f64 * ratio) as u64;
        let keep = keep.saturating_sub(reach + 1);
        while self.first < keep && !self.heard.is_empty() {
            self.heard.pop_front();
            self.first += 1;
        }
    }

    /// The next passage, if all of it was read.
    fn passage(&self, ended: bool) -> Option<Vec<f32>> {
        if self.asked {
            return None;
        }
        let from = (self.next - self.rate_first) as usize;
        let there = self.at_rate.len().saturating_sub(from);
        if there < self.length && !(ended && there > 0) {
            return None;
        }
        let mut song = vec![0.0; self.length * 2];
        for (slot, frame) in song.chunks_exact_mut(2).zip(self.at_rate.iter().skip(from)) {
            slot.copy_from_slice(frame);
        }
        Some(song)
    }

    /// Adds what was found in the passage that was asked for.
    fn add(&mut self, voice: &[f32], ended: bool) {
        self.asked = false;
        let at = (self.next - self.voice_first) as usize;
        let length = self.length;
        if self.sum.len() < at + length {
            self.sum.resize(at + length, [0.0; 2]);
            self.weight.resize(at + length, 0.0);
        }
        // A passage counts less towards its ends, and nearly nothing where it
        // is not sure: there it is only heard where no other one reaches.
        let fade = (length / 8).max(1) as f32;
        for (i, frame) in voice.chunks_exact(2).take(length).enumerate() {
            let inside = (i + 1).min(length - i).saturating_sub(self.margin);
            let weight = (inside as f32 / fade).clamp(1e-4, 1.0);
            self.sum[at + i][0] += frame[0] * weight;
            self.sum[at + i][1] += frame[1] * weight;
            self.weight[at + i] += weight;
        }
        // The last passage has none after it to wait for.
        let last = ended && self.next + length as u64 >= self.rate_end();
        self.sure = if last {
            self.rate_end()
        } else {
            self.next + self.hop as u64
        };
        self.next += self.hop as u64;
        // The frames at the rate of the model before the next passage are done with.
        while self.rate_first < self.next && !self.at_rate.is_empty() {
            self.at_rate.pop_front();
            self.rate_first += 1;
        }
    }

    /// Frames of the song, from its start, whose voice is known.
    fn known(&self, rate: u32, ended: bool) -> u64 {
        if ended && self.sure >= self.rate_end() && !self.asked {
            return u64::MAX;
        }
        let margin = if rate == RATE { 0 } else { TAPS as u64 + 1 };
        let sure = self.sure.saturating_sub(margin);
        sure * u64::from(rate) / u64::from(RATE)
    }

    /// The voice inside frame `frame` of the song.
    fn at(&mut self, frame: u64, rate: u32) -> Frame {
        let at = frame as f64 * f64::from(RATE) / f64::from(rate);
        let margin = TAPS as u64 + 1;
        while self.voice_first + margin < at as u64 && !self.sum.is_empty() {
            self.sum.pop_front();
            self.weight.pop_front();
            self.voice_first += 1;
        }
        let plain = |i: i64| -> Frame {
            let place = usize::try_from(i - self.voice_first as i64).ok();
            let found = place.and_then(|i| Some((self.sum.get(i)?, self.weight.get(i)?)));
            match found {
                Some((sum, weight)) if *weight > 0.0 => [sum[0] / weight, sum[1] / weight],
                _ => [0.0; 2],
            }
        };
        if rate == RATE {
            return plain(frame as i64);
        }
        let whole = at.floor() as i64;
        let around: VecDeque<Frame> = (whole - TAPS + 1..=whole + TAPS).map(plain).collect();
        let first = whole - TAPS + 1;
        between(&around, 0, at - first as f64, 1.0)
    }
}

/// A song read ahead, each frame with the voice inside it.
pub(crate) struct Splitter {
    source: Box<dyn TrackSource>,
    sing: Arc<Sing>,
    quality: SourceQuality,
    /// Read and not handed out yet.
    held: VecDeque<u8>,
    /// Frames read and handed out, from the start or from the last jump.
    read: u64,
    given: u64,
    ended: bool,
    voice: Option<Voice>,
    worker: Option<Worker>,
    /// The song is not handed out ahead of its voice.
    follows: bool,
    /// Part of the voice that is taken, from 0 when it just arrived to 1.
    arrived: f32,
    input: Vec<u8>,
}

impl Splitter {
    /// `None` for what the separator can't hear: more than two channels.
    pub fn takes(quality: &SourceQuality) -> bool {
        quality.channels.count() <= 2
    }

    pub fn new(source: Box<dyn TrackSource>, sing: Arc<Sing>) -> Self {
        let quality = source.quality();
        Self {
            follows: sing.is_engaged(),
            source,
            sing,
            quality,
            held: VecDeque::new(),
            read: 0,
            given: 0,
            ended: false,
            voice: None,
            worker: None,
            arrived: 1.0,
            input: Vec::new(),
        }
    }

    pub fn seek(&mut self, to: std::time::Duration) -> Result<()> {
        self.held.clear();
        self.read = (to.as_secs_f64() * f64::from(self.quality.sample_rate)) as u64;
        self.given = self.read;
        self.ended = false;
        self.voice = None;
        // An answer still on its way is for the song before the jump.
        self.worker = None;
        self.follows = self.sing.is_engaged();
        self.arrived = 1.0;
        self.source.seek(to)
    }

    fn width(&self) -> usize {
        (self.quality.sample_kind.bytes() * usize::from(self.quality.channels.count())).max(1)
    }

    /// Reads a piece more of the song; returns its frames.
    fn pull(&mut self) -> Result<u64> {
        let width = self.width();
        self.input.resize(16 * 1024 * width, 0);
        let n = self.source.read(&mut self.input)?;
        if n == 0 {
            self.ended = true;
            return Ok(0);
        }
        let bytes = &self.input[..n];
        self.held.extend(bytes);
        let frames = (n / width) as u64;
        self.read += frames;
        if let Some(voice) = self.voice.as_mut() {
            let kind = self.quality.sample_kind;
            voice.heard.extend(bytes.chunks_exact(width).map(|frame| {
                let left = am_output::fmt::to_f32(&frame[..kind.bytes()], kind);
                let right = frame
                    .get(kind.bytes()..kind.bytes() * 2)
                    .map_or(left, |sample| am_output::fmt::to_f32(sample, kind));
                [left, right]
            }));
        }
        Ok(frames)
    }

    /// Starts looking for the voice from the first frame not handed out.
    fn start(&mut self, separator: &dyn Separator) {
        let mut voice = Voice::from(self.given, self.quality.sample_rate, separator);
        let kind = self.quality.sample_kind;
        let width = self.width();
        let held = self.held.make_contiguous();
        voice.heard.extend(held.chunks_exact(width).map(|frame| {
            let left = am_output::fmt::to_f32(&frame[..kind.bytes()], kind);
            let right = frame
                .get(kind.bytes()..kind.bytes() * 2)
                .map_or(left, |sample| am_output::fmt::to_f32(sample, kind));
            [left, right]
        }));
        self.voice = Some(voice);
        self.worker = Worker::start();
    }

    /// Asks and collects; waits for an answer on its way if `wait`.
    fn pump(&mut self, separator: &Arc<dyn Separator>, wait: bool) {
        let (Some(voice), Some(worker)) = (self.voice.as_mut(), self.worker.as_ref()) else {
            return;
        };
        if voice.asked {
            let answer = if wait {
                worker.answer.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                worker.answer.try_recv()
            };
            match answer {
                Ok(Ok(found)) => voice.add(&found, self.ended),
                Ok(Err(why)) => return self.sing.fail(why),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    return self.sing.fail("the separator stopped".into())
                }
            }
        }
        voice.convert(self.quality.sample_rate, self.ended);
        if let Some(song) = voice.passage(self.ended) {
            voice.asked = worker.ask.send((separator.clone(), song)).is_ok();
        }
    }

    /// Fills `out` with whole frames and `voices` with the voice inside each,
    /// left and right; returns the bytes written, 0 at the end of the song.
    pub fn read(&mut self, out: &mut [u8], voices: &mut Vec<f32>) -> Result<usize> {
        voices.clear();
        let width = self.width();
        let room = out.len() / width;
        let mut ahead = 0u64;
        loop {
            // With the singer at full voice there is nothing to look for.
            let separator = self.sing.separator().filter(|_| self.sing.removed() > 0.0);
            let Some(separator) = separator else {
                self.voice = None;
                self.worker = None;
                // Turned on again, or ready at last, it catches up on the way.
                self.follows = false;
                if self.held.is_empty() && !self.ended {
                    self.pull()?;
                }
                let frames = (self.held.len() / width).min(room);
                return Ok(self.give(out, voices, frames, false));
            };
            if self.voice.is_none() {
                self.start(separator.as_ref());
            }
            self.pump(&separator, false);
            let rate = self.quality.sample_rate;
            let Some(voice) = self.voice.as_ref() else {
                continue;
            };
            let known = voice.known(rate, self.ended).min(self.read);
            let covered = known > self.given;
            // Enough for the next passage.
            let wanted =
                (voice.next + voice.length as u64 + 64) * u64::from(rate) / u64::from(RATE);
            let short = !voice.asked && !self.ended && self.read < wanted;
            if covered {
                if short && ahead == 0 {
                    self.pull()?;
                    self.pump(&separator, false);
                }
                if !self.follows {
                    self.follows = true;
                    self.arrived = 0.0;
                }
                let frames = ((known - self.given) as usize)
                    .min(self.held.len() / width)
                    .min(room);
                return Ok(self.give(out, voices, frames, true));
            }
            if self.ended && self.held.is_empty() {
                return Ok(0);
            }
            let enough = ahead as f64 >= STEP * f64::from(rate);
            if short && (self.follows || !enough) {
                ahead += self.pull()?;
            } else if self.follows {
                self.pump(&separator, true);
                if !self.sing.has_separator() {
                    self.follows = false;
                }
            } else {
                // The voice isn't there yet, and the music doesn't wait for it.
                let lead = (self.held.len() / width).min(room).min(rate as usize / 10);
                if lead > 0 {
                    self.sing.covering.store(false, Ordering::Relaxed);
                    return Ok(self.give(out, voices, lead, false));
                }
                if self.ended {
                    return Ok(0);
                }
                ahead += self.pull()?;
            }
        }
    }

    /// Hands out `frames` of what is held, with their voice if it is known.
    fn give(
        &mut self,
        out: &mut [u8],
        voices: &mut Vec<f32>,
        frames: usize,
        with_voice: bool,
    ) -> usize {
        let width = self.width();
        let bytes = frames * width;
        for (slot, byte) in out.iter_mut().zip(self.held.drain(..bytes)) {
            *slot = byte;
        }
        let rate = self.quality.sample_rate;
        let mono = self.quality.channels.count() == 1;
        let step = (1.0 / (ARRIVE * f64::from(rate.max(1)))) as f32;
        voices.reserve(frames * 2);
        for i in 0..frames as u64 {
            let found = match self.voice.as_mut().filter(|_| with_voice) {
                Some(voice) => voice.at(self.given + i, rate),
                None => [0.0; 2],
            };
            let found = if mono {
                [(found[0] + found[1]) * 0.5, 0.0]
            } else {
                found
            };
            if with_voice {
                self.arrived = (self.arrived + step).min(1.0);
            }
            voices.extend([found[0] * self.arrived, found[1] * self.arrived]);
        }
        self.given += frames as u64;
        if with_voice {
            self.sing.covering.store(true, Ordering::Relaxed);
        }
        bytes
    }
}

/// Takes `removed` of the voice out of samples of `kind`, in place.
pub(crate) fn take_out(
    sound: &mut [u8],
    voices: &[u8],
    kind: SampleKind,
    channels: usize,
    (from, to): (f32, f32),
) {
    let width = kind.bytes() * channels.max(1);
    let frames = sound.len() / width;
    for (index, (frame, voice)) in sound
        .chunks_exact_mut(width)
        .zip(voices.chunks_exact(8))
        .enumerate()
    {
        let removed = from + (to - from) * (index + 1) as f32 / frames.max(1) as f32;
        for (channel, sample) in frame.chunks_exact_mut(kind.bytes()).enumerate() {
            let value = am_output::fmt::to_f32(sample, kind) - removed * voice_of(voice, channel);
            let (encoded, len) = am_output::fmt::encode_f32(value, kind);
            sample.copy_from_slice(&encoded[..len]);
        }
    }
}

/// The voice of a channel in one stereo frame of voices.
pub(crate) fn voice_of(frame: &[u8], channel: usize) -> f32 {
    let at = channel.min(1) * 4;
    let mut bytes = [0; 4];
    bytes.copy_from_slice(&frame[at..at + 4]);
    f32::from_le_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use am_core::{ChannelLayout, Codec};
    use std::time::Duration;

    /// A song of one tone, and one voice: half of what it hears.
    struct Tones {
        rate: u32,
        frames: u64,
        at: u64,
    }

    fn tone(rate: u32, frame: u64) -> f32 {
        (2.0 * PI * 440.0 * frame as f64 / f64::from(rate)).sin() as f32 * 0.5
    }

    impl TrackSource for Tones {
        fn describe(&self) -> String {
            "tones".into()
        }
        fn quality(&self) -> SourceQuality {
            SourceQuality {
                codec: Codec::Pcm,
                sample_kind: SampleKind::F32,
                sample_rate: self.rate,
                channels: ChannelLayout::Stereo,
                bitrate: None,
                dolby: false,
            }
        }
        fn duration(&self) -> Option<Duration> {
            None
        }
        fn read(&mut self, out: &mut [u8]) -> Result<usize> {
            let mut written = 0;
            for frame in out.chunks_exact_mut(8) {
                if self.at == self.frames {
                    break;
                }
                let value = tone(self.rate, self.at).to_le_bytes();
                frame[..4].copy_from_slice(&value);
                frame[4..].copy_from_slice(&value);
                self.at += 1;
                written += 8;
            }
            Ok(written)
        }
        fn seek(&mut self, to: Duration) -> Result<()> {
            self.at = (to.as_secs_f64() * f64::from(self.rate)) as u64;
            Ok(())
        }
        fn is_exhausted(&self) -> bool {
            self.at == self.frames
        }
    }

    struct Half;

    impl Separator for Half {
        fn frames(&self) -> usize {
            261_120
        }
        fn margin(&self) -> usize {
            3_072
        }
        fn voice(&self, song: &[f32]) -> std::result::Result<Vec<f32>, String> {
            Ok(song.iter().map(|sample| sample * 0.5).collect())
        }
    }

    fn singing() -> Arc<Sing> {
        let sing = Arc::new(Sing::default());
        sing.set_separator(Some(Arc::new(Half)));
        sing.engage(true);
        sing.set_level(0.0);
        sing
    }

    /// All the frames of the song, and the voice given with each.
    fn hear(splitter: &mut Splitter) -> (Vec<f32>, Vec<f32>) {
        let (mut song, mut voice) = (Vec::new(), Vec::new());
        let mut out = vec![0u8; 64 * 1024];
        let mut voices = Vec::new();
        loop {
            let n = splitter.read(&mut out, &mut voices).unwrap();
            if n == 0 {
                return (song, voice);
            }
            assert_eq!(voices.len(), n / 8 * 2);
            song.extend(
                out[..n]
                    .chunks_exact(8)
                    .map(|frame| f32::from_le_bytes(frame[..4].try_into().unwrap())),
            );
            voice.extend(voices.iter().step_by(2));
        }
    }

    #[test]
    fn every_frame_comes_with_its_own_voice_at_any_rate() {
        for rate in [44_100, 48_000, 96_000] {
            let frames = u64::from(rate) * 21;
            let source = Box::new(Tones {
                rate,
                frames,
                at: 0,
            });
            let (song, voice) = hear(&mut Splitter::new(source, singing()));
            assert_eq!(song.len() as u64, frames, "no frame lost at {rate}");
            let inside = 100..song.len() - 100;
            for i in inside {
                assert_eq!(song[i], tone(rate, i as u64), "the song is not touched");
                let off = (voice[i] - song[i] * 0.5).abs();
                assert!(off < 2e-3, "voice off by {off} at {i} of {rate}");
            }
        }
    }

    #[test]
    fn the_song_goes_on_when_the_voice_is_asked_for_in_the_middle() {
        let (rate, frames) = (44_100, 44_100 * 30);
        let sing = singing();
        sing.engage(false);
        let source = Box::new(Tones {
            rate,
            frames,
            at: 0,
        });
        let mut splitter = Splitter::new(source, sing.clone());
        let mut out = vec![0u8; 44_100 * 8];
        let mut voices = Vec::new();
        let first = splitter.read(&mut out, &mut voices).unwrap() / 8;
        assert!(voices.iter().all(|&voice| voice == 0.0));
        sing.engage(true);
        let (song, voice) = hear(&mut splitter);
        assert_eq!((first + song.len()) as u64, frames);
        let last = song.len() - 1000;
        assert!((voice[last] - song[last] * 0.5).abs() < 2e-3);
    }

    /// Bytes handed out as they are.
    struct Bytes(Vec<u8>, usize, SourceQuality);

    impl TrackSource for Bytes {
        fn describe(&self) -> String {
            "bytes".into()
        }
        fn quality(&self) -> SourceQuality {
            self.2
        }
        fn duration(&self) -> Option<Duration> {
            None
        }
        fn read(&mut self, out: &mut [u8]) -> Result<usize> {
            let width = self.2.sample_kind.bytes() * 2;
            let n = out.len().min(self.0.len() - self.1) / width * width;
            out[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
            self.1 += n;
            Ok(n)
        }
        fn seek(&mut self, _to: Duration) -> Result<()> {
            self.1 = 0;
            Ok(())
        }
        fn is_exhausted(&self) -> bool {
            self.1 == self.0.len()
        }
    }

    #[test]
    fn with_sing_off_a_hi_res_song_is_handed_out_byte_for_byte() {
        for kind in [SampleKind::S16, SampleKind::S24, SampleKind::S32] {
            let quality = SourceQuality {
                codec: Codec::Alac,
                sample_kind: kind,
                sample_rate: 192_000,
                channels: ChannelLayout::Stereo,
                bitrate: None,
                dolby: false,
            };
            let width = kind.bytes() * 2;
            let bytes: Vec<u8> = (0..100_000 * width).map(|i| (i * 31 % 251) as u8).collect();
            let sing = singing();
            sing.engage(false);
            let source = Box::new(Bytes(bytes.clone(), 0, quality));
            let mut splitter = Splitter::new(source, sing);
            let (mut out, mut voices) = (vec![0u8; 4096 * width], Vec::new());
            let mut heard = Vec::new();
            loop {
                let n = splitter.read(&mut out, &mut voices).unwrap();
                if n == 0 {
                    break;
                }
                assert!(voices.iter().all(|&voice| voice == 0.0));
                heard.extend_from_slice(&out[..n]);
            }
            assert!(heard == bytes, "{kind:?} changed on the way");
        }
    }

    #[test]
    fn with_the_slider_at_the_top_no_sample_changes() {
        let sing = singing();
        sing.set_level(1.0);
        assert_eq!(sing.removed(), 0.0);
        sing.set_level(0.0);
        assert_eq!(sing.removed(), 1.0);
        sing.engage(false);
        assert_eq!(sing.removed(), 0.0);
    }

    #[test]
    fn with_the_singer_at_full_voice_no_passage_is_looked_at() {
        /// Counts what it is asked.
        #[derive(Default)]
        struct Asked(AtomicU32, AtomicU32);
        impl Separator for Asked {
            fn frames(&self) -> usize {
                4_096
            }
            fn rest(&self) {
                self.1.fetch_add(1, Ordering::SeqCst);
            }
            fn voice(&self, song: &[f32]) -> std::result::Result<Vec<f32>, String> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(vec![0.0; song.len()])
            }
        }
        let asked = Arc::new(Asked::default());
        let sing = Arc::new(Sing::default());
        sing.set_separator(Some(asked.clone()));
        sing.engage(true);
        sing.set_level(1.0);
        assert_eq!(asked.1.load(Ordering::SeqCst), 1, "told to rest");
        let source = Box::new(Tones {
            rate: 44_100,
            frames: 44_100,
            at: 0,
        });
        let (song, _) = hear(&mut Splitter::new(source, sing));
        assert_eq!(song.len(), 44_100);
        assert_eq!(asked.0.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn taking_the_voice_out_leaves_the_rest() {
        let mut sound: Vec<u8> = [1000i16, -1000]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let quarter = 250.0f32 / 32_768.0;
        let voices: Vec<u8> = [quarter, -quarter]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        take_out(&mut sound, &voices, SampleKind::S16, 2, (1.0, 1.0));
        let left = i16::from_le_bytes([sound[0], sound[1]]);
        let right = i16::from_le_bytes([sound[2], sound[3]]);
        assert!((left - 750).abs() <= 1 && (right + 750).abs() <= 1);
    }
}

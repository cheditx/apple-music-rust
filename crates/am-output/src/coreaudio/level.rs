//! The volume of a device in hog mode.
//!
//! The system gives up a device somebody else has: its volume keys do nothing. The
//! volume of the app then moves the one of the device, which leaves the samples alone,
//! and the keys can be handed to [`turn`]. The app only lowers the volume the device
//! was found with, so taking it is never louder, and that volume is put back.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once, Weak};
use std::time::{Duration, Instant};

use super::{code, get, set, Address, ObjectId, Range, OUTPUT};
use super::{OsStatus, OutputError};

const DECIBELS: u32 = code(b"vold");
const RANGE: u32 = code(b"vdb#");
const MUTE: u32 = code(b"mute");

/// A key moves the volume by one part of these, as the system does, but not by more
/// decibels than [`STEP`]. The decibels are counted because the scale of the system is
/// not the same in its two directions: a key up would not undo a key down.
const STEPS: f32 = 16.0;
const STEP: f32 = 4.0;
/// A device says it has moved a little later.
const MOVING: Duration = Duration::from_secs(1);
/// Closer than this, in decibels, is the same volume.
const CLOSE: f32 = 0.5;

extern "C" {
    fn AudioObjectIsPropertySettable(
        object: ObjectId,
        address: *const Address,
        settable: *mut u8,
    ) -> OsStatus;
    fn atexit(done: extern "C" fn()) -> i32;
}

/// What a volume key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Up,
    Down,
    Mute,
}

/// The device in hog mode, for who doesn't have its sink.
static TAKEN: Mutex<Weak<Mutex<Level>>> = Mutex::new(Weak::new());

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Turns the volume of the device this program has for itself. False when there is
/// none, and the key is for the system.
pub fn turn(way: Turn) -> bool {
    let taken = lock(&TAKEN).upgrade();
    taken.is_some_and(|level| lock(&level).turn(way))
}

fn on(selector: u32, element: u32) -> Address {
    Address {
        selector,
        scope: OUTPUT,
        element,
    }
}

fn settable(device: ObjectId, address: Address) -> bool {
    let mut settable = 0;
    // SAFETY: only the answer is written.
    let status = unsafe { AudioObjectIsPropertySettable(device, &address, &mut settable) };
    status == 0 && settable != 0
}

/// The controls of a device. Element 0 is all of it, the others its channels.
trait Panel: Send {
    /// The least and the most decibels, if this volume can be moved.
    fn range(&self, element: u32) -> Option<(f32, f32)>;
    fn read(&self, element: u32) -> Option<f32>;
    fn write(&self, element: u32, decibels: f32) -> Result<(), OutputError>;
    fn is_muted(&self) -> bool;
    /// False when the device can't be silenced.
    fn mute(&self, on: bool) -> bool;
}

struct Real(ObjectId);

impl Panel for Real {
    fn range(&self, element: u32) -> Option<(f32, f32)> {
        if !settable(self.0, on(DECIBELS, element)) {
            return None;
        }
        let range = get::<Range>(self.0, on(RANGE, element)).ok()?;
        Some((range.least as f32, range.most as f32))
    }

    fn read(&self, element: u32) -> Option<f32> {
        let now = get::<f32>(self.0, on(DECIBELS, element)).ok()?;
        now.is_finite().then_some(now)
    }

    fn write(&self, element: u32, decibels: f32) -> Result<(), OutputError> {
        set(self.0, on(DECIBELS, element), decibels)
    }

    fn is_muted(&self) -> bool {
        get::<u32>(self.0, on(MUTE, 0)).is_ok_and(|on| on != 0)
    }

    fn mute(&self, muted: bool) -> bool {
        set(self.0, on(MUTE, 0), u32::from(muted)).is_ok()
    }
}

/// Where the device goes for a gain of the app, from `base` decibels, and the gain left
/// to the samples when it can't go that low.
fn shared_out(base: f32, gain: f32, least: f32) -> (f32, f32) {
    if gain <= 0.0 {
        return (least, 0.0);
    }
    let wanted = base + 20.0 * gain.min(1.0).log10();
    if wanted >= least {
        (wanted, 1.0)
    } else {
        (least, 10f32.powf((wanted - least) / 20.0))
    }
}

/// One control of the device: all of it, or a channel.
struct Knob {
    element: u32,
    least: f32,
    most: f32,
    /// Its volume when the one of the app is at the maximum.
    base: f32,
    /// Where the app left it.
    last: f32,
}

pub(super) struct Level {
    panel: Box<dyn Panel>,
    knobs: Vec<Knob>,
    gain: f32,
    /// The gain that is left to the samples.
    left: Arc<AtomicU32>,
    moved: Option<Instant>,
}

impl Level {
    /// The volume of a device, if it has one that can be moved.
    pub(super) fn of(device: ObjectId, channels: u32) -> Option<Arc<Mutex<Self>>> {
        let level = Arc::new(Mutex::new(Self::with(Box::new(Real(device)), channels)?));
        static LEAVING: Once = Once::new();
        // SAFETY: the function needs nothing that is gone at the end of the program.
        LEAVING.call_once(|| unsafe {
            atexit(give_back);
        });
        *lock(&TAKEN) = Arc::downgrade(&level);
        Some(level)
    }

    fn with(panel: Box<dyn Panel>, channels: u32) -> Option<Self> {
        let knob = |element: u32| {
            let (least, most) = panel.range(element)?;
            let base = panel.read(element)?;
            (least < most).then_some(Knob {
                element,
                least,
                most,
                base,
                last: base,
            })
        };
        let knobs = match knob(0) {
            Some(whole) => vec![whole],
            // A channel without would stay loud.
            None => (1..=channels).map(knob).collect::<Option<Vec<_>>>()?,
        };
        (!knobs.is_empty()).then(|| Self {
            panel,
            knobs,
            gain: 1.0,
            left: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            moved: None,
        })
    }

    pub(super) fn left(&self) -> Arc<AtomicU32> {
        self.left.clone()
    }

    /// Whether the device does all of it, and the samples stay as they are.
    pub(super) fn is_whole(&self) -> bool {
        f32::from_bits(self.left.load(Ordering::Relaxed)) >= 1.0
    }

    /// Applies the volume of the app.
    pub(super) fn set(&mut self, gain: f32) {
        self.notice();
        self.gain = gain.clamp(0.0, 1.0);
        self.apply();
    }

    /// Waits for the device to be as low as it was told, before it plays.
    pub(super) fn settle(&self) {
        let limit = Instant::now() + Duration::from_millis(200);
        let high = |knob: &Knob| {
            let now = self.panel.read(knob.element);
            now.is_some_and(|now| now > knob.last + CLOSE)
        };
        while self.knobs.iter().any(high) && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Takes what was changed on the device itself, such as the knob of a converter.
    fn notice(&mut self) {
        if self.moved.is_some_and(|at| at.elapsed() < MOVING) {
            return;
        }
        for knob in &mut self.knobs {
            if let Some(now) = self.panel.read(knob.element) {
                if (now - knob.last).abs() > CLOSE {
                    knob.base = (knob.base + now - knob.last).clamp(knob.least, knob.most);
                    knob.last = now;
                }
            }
        }
    }

    fn apply(&mut self) {
        let mut left = 1.0f32;
        for knob in &mut self.knobs {
            let (wanted, rest) = shared_out(knob.base, self.gain, knob.least);
            left = left.min(rest);
            match self.panel.write(knob.element, wanted) {
                Ok(()) => knob.last = wanted,
                Err(error) => tracing::info!(%error, "the volume of the device did not move"),
            }
        }
        self.left.store(left.to_bits(), Ordering::Relaxed);
        self.moved = Some(Instant::now());
    }

    fn turn(&mut self, way: Turn) -> bool {
        let muted = self.panel.is_muted();
        if way == Turn::Mute {
            return self.panel.mute(!muted);
        }
        if muted && way == Turn::Up {
            self.panel.mute(false);
        }
        self.notice();
        for knob in &mut self.knobs {
            let step = ((knob.most - knob.least) / STEPS).min(STEP);
            let step = if way == Turn::Up { step } else { -step };
            knob.base = (knob.base + step).clamp(knob.least, knob.most);
        }
        self.apply();
        true
    }

    fn put_back(&mut self) {
        self.notice();
        for knob in &self.knobs {
            if let Err(error) = self.panel.write(knob.element, knob.base) {
                tracing::info!(%error, "the volume of the device was not put back");
            }
        }
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        self.put_back();
    }
}

/// Quitting from the menu of the Mac ends the program without dropping the sink.
extern "C" fn give_back() {
    let taken = TAKEN.try_lock().ok().and_then(|taken| taken.upgrade());
    let Some(level) = taken else { return };
    if let Ok(mut level) = level.try_lock() {
        // The song may still be playing: it must not end at the volume of the system.
        level.left.store(0.0f32.to_bits(), Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(150));
        level.put_back();
        for knob in &mut level.knobs {
            knob.last = knob.base;
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_does_what_it_can_and_the_samples_the_rest() {
        // The maximum is the volume the device was found with, never louder.
        assert_eq!(shared_out(-20.0, 1.0, -63.5), (-20.0, 1.0));
        assert_eq!(shared_out(-20.0, 4.0, -63.5), (-20.0, 1.0));
        let (wanted, left) = shared_out(-20.0, 0.1, -63.5);
        assert!((wanted + 40.0).abs() < 1e-3);
        assert_eq!(left, 1.0);
        // Ten decibels too low for the device.
        let (wanted, left) = shared_out(-53.5, 0.1, -63.5);
        assert_eq!(wanted, -63.5);
        assert!((left - 10f32.powf(-0.5)).abs() < 1e-3);
        assert_eq!(shared_out(0.0, 0.0, -63.5), (-63.5, 0.0));
    }

    /// A device of 60 decibels, whose volume anybody can read.
    #[derive(Clone, Default)]
    struct Pretend {
        channels: Arc<Mutex<Vec<f32>>>,
        muted: Arc<Mutex<bool>>,
        whole: bool,
    }

    impl Pretend {
        fn new(whole: bool, channels: &[f32]) -> Self {
            Self {
                channels: Arc::new(Mutex::new(channels.to_vec())),
                whole,
                ..Self::default()
            }
        }
        fn now(&self) -> Vec<f32> {
            lock(&self.channels).clone()
        }
        fn at(&self, element: u32) -> Option<usize> {
            let first = u32::from(!self.whole);
            let at = element.checked_sub(first)? as usize;
            (at < lock(&self.channels).len()).then_some(at)
        }
        fn level(&self, channels: u32) -> Option<Level> {
            Level::with(Box::new(self.clone()), channels)
        }
    }

    impl Panel for Pretend {
        fn range(&self, element: u32) -> Option<(f32, f32)> {
            self.at(element).map(|_| (-60.0, 0.0))
        }
        fn read(&self, element: u32) -> Option<f32> {
            self.at(element).map(|at| lock(&self.channels)[at])
        }
        fn write(&self, element: u32, decibels: f32) -> Result<(), OutputError> {
            let at = self.at(element).ok_or(OutputError::NoDevice)?;
            lock(&self.channels)[at] = decibels;
            Ok(())
        }
        fn is_muted(&self) -> bool {
            *lock(&self.muted)
        }
        fn mute(&self, on: bool) -> bool {
            *lock(&self.muted) = on;
            true
        }
    }

    fn close(now: &[f32], wanted: &[f32]) {
        let same = now.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(same && now.len() == wanted.len(), "{now:?} not {wanted:?}");
    }

    #[test]
    fn the_app_lowers_the_device_and_gives_it_back() {
        let device = Pretend::new(true, &[-15.0]);
        let mut level = device.level(2).expect("a volume");
        for (gain, wanted) in [(1.0, -15.0), (0.1, -35.0), (0.01, -55.0), (1.0, -15.0)] {
            level.set(gain);
            close(&device.now(), &[wanted]);
            assert!(level.is_whole());
        }
        level.set(0.0);
        assert!(!level.is_whole());
        assert_eq!(f32::from_bits(level.left().load(Ordering::Relaxed)), 0.0);
        drop(level);
        close(&device.now(), &[-15.0]);
    }

    #[test]
    fn the_balance_of_the_channels_stays() {
        let device = Pretend::new(false, &[-10.0, -14.0]);
        let mut level = device.level(2).expect("a volume");
        level.set(0.1);
        close(&device.now(), &[-30.0, -34.0]);
        drop(level);
        close(&device.now(), &[-10.0, -14.0]);
        // A channel has no volume: the samples are lowered as before.
        assert!(device.level(3).is_none());
    }

    #[test]
    fn the_keys_move_the_volume_of_the_system() {
        let device = Pretend::new(true, &[-15.0]);
        let mut level = device.level(2).expect("a volume");
        level.set(0.1);
        assert!(level.turn(Turn::Down));
        close(&device.now(), &[-38.75]);
        level.turn(Turn::Mute);
        assert!(device.is_muted());
        level.turn(Turn::Up);
        assert!(!device.is_muted());
        close(&device.now(), &[-35.0]);
        for _ in 0..20 {
            level.turn(Turn::Up);
        }
        close(&device.now(), &[-20.0]);
        // What the keys did stays, as it does without this program.
        drop(level);
        close(&device.now(), &[0.0]);
    }

    #[test]
    fn a_knob_on_the_device_counts_but_a_late_answer_does_not() {
        let device = Pretend::new(true, &[-15.0]);
        let mut level = device.level(2).expect("a volume");
        level.set(0.1);
        // Still where it was, a moment after it was told to move.
        *lock(&device.channels) = vec![-15.0];
        level.set(0.1);
        close(&device.now(), &[-35.0]);
        // Much later somebody turned it down by five.
        *lock(&device.channels) = vec![-40.0];
        level.moved = None;
        level.set(1.0);
        close(&device.now(), &[-20.0]);
        drop(level);
        close(&device.now(), &[-20.0]);
    }

    #[test]
    fn without_a_device_the_keys_are_for_the_system() {
        for way in [Turn::Up, Turn::Down, Turn::Mute] {
            assert!(!turn(way));
        }
    }
}

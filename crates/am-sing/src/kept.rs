//! Something big that is held only while it is in use.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

struct State<T> {
    value: Option<T>,
    used: Instant,
    /// A thread is waiting to let the value go.
    watched: bool,
}

struct Shared<T> {
    state: Mutex<State<T>>,
    /// Asked to rest while in use.
    resting: AtomicBool,
}

impl<T> Shared<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Dropped after `idle` without use, or when told to rest, and made again at
/// the next use. One use at a time.
pub(crate) struct Kept<T> {
    shared: Arc<Shared<T>>,
    idle: Duration,
}

impl<T: Send + 'static> Kept<T> {
    pub(crate) fn new(value: T, idle: Duration) -> Self {
        let kept = Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    value: Some(value),
                    used: Instant::now(),
                    watched: false,
                }),
                resting: AtomicBool::new(false),
            }),
            idle,
        };
        kept.watch(&mut kept.shared.lock());
        kept
    }

    pub(crate) fn with<R, E>(
        &self,
        make: impl FnOnce() -> Result<T, E>,
        work: impl FnOnce(&T) -> R,
    ) -> Result<R, E> {
        let mut state = self.shared.lock();
        self.shared.resting.store(false, Ordering::SeqCst);
        let value = match state.value.take() {
            Some(value) => value,
            None => make()?,
        };
        let found = work(&value);
        state.used = Instant::now();
        if !self.shared.resting.swap(false, Ordering::SeqCst) {
            state.value = Some(value);
            self.watch(&mut state);
        }
        Ok(found)
    }

    /// Lets the value go now, or as soon as its use ends. Never waits.
    pub(crate) fn rest(&self) {
        match self.shared.state.try_lock() {
            Ok(mut state) => state.value = None,
            Err(TryLockError::Poisoned(state)) => state.into_inner().value = None,
            Err(TryLockError::WouldBlock) => self.shared.resting.store(true, Ordering::SeqCst),
        }
    }

    fn watch(&self, state: &mut State<T>) {
        if state.watched {
            return;
        }
        let shared = Arc::downgrade(&self.shared);
        let idle = self.idle;
        let watch = move || {
            let mut wait = idle;
            loop {
                std::thread::sleep(wait);
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                let mut state = shared.lock();
                let quiet = state.used.elapsed();
                if state.value.is_none() || quiet >= idle {
                    state.value = None;
                    state.watched = false;
                    return;
                }
                wait = idle - quiet;
            }
        };
        state.watched = std::thread::Builder::new()
            .name("sing-rest".into())
            .spawn(watch)
            .is_ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Big(Arc<AtomicBool>);

    impl Drop for Big {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    fn big() -> (Big, Arc<AtomicBool>) {
        let gone = Arc::new(AtomicBool::new(false));
        (Big(gone.clone()), gone)
    }

    #[test]
    fn it_leaves_after_a_quiet_time_and_comes_back_at_the_next_use() {
        let (value, gone) = big();
        let kept = Kept::new(value, Duration::from_millis(30));
        let end = Instant::now() + Duration::from_secs(5);
        while !gone.load(Ordering::SeqCst) {
            assert!(Instant::now() < end, "never let go");
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut made = 0;
        let (value, _) = big();
        let used: Result<u8, ()> = kept.with(
            || {
                made += 1;
                Ok(value)
            },
            |_| 7,
        );
        assert_eq!((used, made), (Ok(7), 1));
    }

    #[test]
    fn told_to_rest_it_leaves_at_once_also_in_the_middle_of_a_use() {
        let (value, gone) = big();
        let kept = Kept::new(value, Duration::from_secs(60));
        kept.rest();
        assert!(gone.load(Ordering::SeqCst));

        let (value, gone) = big();
        let used: Result<(), ()> = kept.with(|| Ok(value), |_| kept.rest());
        assert_eq!(used, Ok(()));
        assert!(gone.load(Ordering::SeqCst));
    }
}

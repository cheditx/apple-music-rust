//! The volume keys of the Mac while the app has the output for itself.
//!
//! The system has no output to turn then, so the keys do nothing. They still reach the
//! app in front, which turns the volume of the device in its place.

use std::cell::Cell;
use std::ptr::NonNull;

use am_output::coreaudio::{turn, Turn};
use block2::RcBlock;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};

/// The kind of system event the special keys have.
const SPECIAL_KEYS: i16 = 8;

/// What a special key asks for, from the number in its event: the key is in the high
/// half, and the byte after tells a press, also a repeated one, from a release.
fn asked(data: isize) -> Option<Turn> {
    if (data >> 8) & 0xFF != 0x0A {
        return None;
    }
    match (data >> 16) & 0xFFFF {
        0 => Some(Turn::Up),
        1 => Some(Turn::Down),
        7 => Some(Turn::Mute),
        _ => None,
    }
}

/// Starts listening, once. Only from the thread of the window.
pub(crate) fn listen() {
    thread_local!(static LISTENING: Cell<bool> = const { Cell::new(false) });
    if LISTENING.replace(true) {
        return;
    }
    let heard = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: the system hands over an event that lives for the call.
        let key = unsafe { event.as_ref() };
        let special = key.r#type() == NSEventType::SystemDefined && key.subtype().0 == SPECIAL_KEYS;
        let way = special.then(|| asked(key.data1())).flatten();
        if way.is_some_and(turn) {
            return std::ptr::null_mut();
        }
        event.as_ptr()
    });
    // SAFETY: the block returns the event it was given, or null.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::SystemDefined, &heard)
    };
    // It listens for as long as the app is open.
    std::mem::forget(monitor);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_press_of_a_volume_key_is_heard() {
        let event = |key: isize, state: isize| (key << 16) | (state << 8);
        assert_eq!(asked(event(0, 0x0A)), Some(Turn::Up));
        assert_eq!(asked(event(1, 0x0A) | 1), Some(Turn::Down));
        assert_eq!(asked(event(7, 0x0A)), Some(Turn::Mute));
        assert_eq!(asked(event(0, 0x0B)), None);
        // Play, which the media controls already get.
        assert_eq!(asked(event(16, 0x0A)), None);
    }
}

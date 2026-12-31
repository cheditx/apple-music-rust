//! The colors of the welcome, light or dark.

use std::cell::Cell;

use rust_glass::prelude::*;

thread_local! {
    static DARKNESS: Cell<f32> = const { Cell::new(0.0) };
}

/// Sets how dark the screens of this frame are, from 0 to 1.
pub(super) fn set_darkness(darkness: f32) {
    DARKNESS.set(darkness);
}

fn shade(light: u32, dark: u32) -> Color {
    Color::hex(light).lerp(Color::hex(dark), DARKNESS.get())
}

pub(super) fn page() -> Color {
    shade(0xFFFFFF, 0x000000)
}
pub(super) fn cell() -> Color {
    shade(0xF2F2F7, 0x1C1C1E)
}
pub(super) fn cell_pressed() -> Color {
    shade(0xD9D9DE, 0x3A3A3C)
}
pub(super) fn line() -> Color {
    shade(0xDCDCE0, 0x38383A)
}
pub(super) fn text() -> Color {
    shade(0x000000, 0xFFFFFF)
}
pub(super) fn secondary() -> Color {
    shade(0x6C6C72, 0x98989F)
}
pub(super) fn disabled() -> Color {
    shade(0xA9A9AE, 0x5E5E63)
}

//! Liquid Glass design tokens and responsive layout metrics.
//!
//! Colors used by genres belong to the content layer. Interface state uses
//! `SYSTEM_BLUE`, replaced by the color of the song while one is in the player,
//! and raised glass is tinted with it too (see `song_tone`).

use std::cell::Cell;

use am_config::DesignStyle;
use rust_glass::prelude::*;

pub mod colors {
    use super::Color;

    pub const SYSTEM_BLUE: Color = Color::hex(0x007AFF);
    pub const DANGER: Color = Color::hex(0xFF3B30);
    /// The heart of a favourite: red whatever the cover of the song.
    pub const FAVOURITE: Color = Color::hex(0xFF3B30);

    pub const GLASS_CONTROL: Color = Color::rgba(120.0 / 255.0, 120.0 / 255.0, 128.0 / 255.0, 0.24);
    pub const GLASS_DIVIDER: Color = Color::rgba(60.0 / 255.0, 60.0 / 255.0, 67.0 / 255.0, 0.18);

    pub const CANVAS: Color = Color::hex(0xFFFFFF);
    pub const CANVAS_DARK: Color = Color::hex(0x1E1E1E);
    pub const CANVAS_GROUPED: Color = Color::hex(0xF2F2F7);
    pub const CANVAS_GROUPED_DARK: Color = Color::hex(0x2C2C2E);
    pub const ACTION_BLACK: Color = Color::hex(0x000000);

    pub const LABEL: Color = Color::hex(0x000000);
    pub const LABEL_DARK: Color = Color::hex(0xFFFFFF);
    pub const LABEL_SECONDARY: Color = Color::rgba(60.0 / 255.0, 60.0 / 255.0, 67.0 / 255.0, 0.60);
    pub const LABEL_SECONDARY_DARK: Color = Color::rgba(1.0, 1.0, 1.0, 0.62);
    pub const LABEL_ON_COLOR: Color = Color::hex(0xFFFFFF);

    // Window frame and sidebar.
    pub const SEPARATOR: Color = Color::hex(0xD1D1D6);
    pub const SEPARATOR_DARK: Color = Color::hex(0x3A3A3E);
    /// Over the sidebar, whatever tints it.
    pub const SELECTION: Color = Color::black(0.1);
    pub const SELECTION_DARK: Color = Color::white(0.12);
    pub const TEXT: Color = Color::hex(0x202027);
    pub const TEXT_SECONDARY: Color = Color::hex(0x777780);

    // Content palette: never use these values for interface state.
    pub const CONTENT_YELLOW: Color = Color::hex(0xE6B800);
    pub const CONTENT_OLIVE: Color = Color::hex(0xC9C000);
    pub const CONTENT_PINK: Color = Color::hex(0xF0507F);
    pub const CONTENT_BLUE: Color = Color::hex(0x5B86F0);
    pub const CONTENT_ORANGE: Color = Color::hex(0xE08A1E);
    pub const CONTENT_GREEN: Color = Color::hex(0x10C070);
    pub const CONTENT_CORAL: Color = Color::hex(0xEA5A3C);
    pub const CONTENT_MAGENTA: Color = Color::hex(0xE8308A);
    pub const CONTENT_PURPLE: Color = Color::hex(0x8C6EE0);

    pub fn label(dark: bool) -> Color {
        crate::song_tone::text(if dark { LABEL_DARK } else { LABEL })
    }

    pub fn secondary(dark: bool) -> Color {
        crate::song_tone::text(if dark {
            LABEL_SECONDARY_DARK
        } else {
            LABEL_SECONDARY
        })
    }

    pub fn canvas(dark: bool) -> Color {
        crate::song_tone::canvas(if dark { CANVAS_DARK } else { CANVAS }, dark)
    }

    pub fn grouped(dark: bool) -> Color {
        crate::song_tone::surface(if dark {
            CANVAS_GROUPED_DARK
        } else {
            CANVAS_GROUPED
        })
    }
}

pub mod spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 20.0;
    pub const XXL: f32 = 32.0;
}

pub mod rounded {
    pub const TILE: f32 = 20.0;
    pub const COVER: f32 = 8.0;
    pub const SMALL_COVER: f32 = 6.0;
}

pub mod typography {
    pub const TITLE_LARGE: f32 = 34.0;
    pub const SUBTITLE: f32 = 22.0;
    pub const TILE_LABEL: f32 = 20.0;
    pub const META: f32 = 14.0;
    pub const BODY: f32 = 17.0;
    pub const BUTTON: f32 = 22.0;
}

thread_local! {
    /// The style chosen in Settings, for the thread that draws.
    static STYLE: Cell<DesignStyle> = const { Cell::new(DesignStyle::LiquidGlass) };
}

/// Draws every material made from now on in this style.
pub fn set_style(style: DesignStyle) {
    STYLE.set(style);
}

pub fn solid() -> bool {
    STYLE.get() == DesignStyle::Solid
}

/// `glass` without the liquid look: flat edges and a wide blur for frosted
/// glass, and no glass at all for the solid style.
fn styled(glass: Material, dark: bool) -> Material {
    let flat = Material {
        blur: glass.blur.max(24.0),
        refraction: 0.0,
        outer_refraction: 0.0,
        pinch: 0.0,
        dispersion: 0.0,
        magnify: 1.0,
        rim: glass.rim * 0.3,
        light_spill: 0.0,
        inner_glow: 0.0,
        ..glass
    };
    match STYLE.get() {
        DesignStyle::LiquidGlass => glass,
        DesignStyle::Frosted => flat,
        DesignStyle::Solid => {
            let base = if dark {
                colors::CANVAS_GROUPED_DARK
            } else {
                colors::CANVAS_GROUPED
            };
            // The tint laid over the page gives the color it had as glass.
            let fill = glass
                .tint
                .map_or(base, |tint| base.lerp(tint.alpha(1.0), tint.a * 0.5));
            Material {
                blur: 0.0,
                rim: 0.0,
                dark_edge: 0.12,
                edge_sides: 0.0,
                inner_shadow: 0.0,
                saturation: 1.0,
                tint: Some(fill),
                tint_follow: 0.0,
                glass_tint_response: 0.0,
                ..flat
            }
        }
    }
}

/// Selections and knobs sit on top of their own labels: they keep letting
/// them through, and only stop bending them.
pub fn moving(glass: Material) -> Material {
    if STYLE.get() == DesignStyle::LiquidGlass {
        return glass;
    }
    Material {
        refraction: 0.0,
        outer_refraction: 0.0,
        pinch: 0.0,
        dispersion: 0.0,
        magnify: 1.0,
        ..glass
    }
}

/// The glass of bars and buttons, fitted to the player of Music for macOS 27.2.
/// Light glass is within five levels of 255 of it on average over the same
/// picture, at each notch of the setting. Dark glass is less close: it was only
/// seen in a video and on the page of an album.
const GLASS: Material = Material {
    refraction: 27.0,
    outer_refraction: 0.0,
    blur: 0.6,
    dark_range: (0.18, 0.62),
    range_slope: (0.34, 0.6),
    dark_edge: 0.55,
    ..Material::REGULAR
};

/// It has no color of its own: that of the song or the page comes through it.
pub fn regular(dark: bool) -> Material {
    styled(glass(dark), dark)
}

/// Dark glass makes what is behind it more vivid.
fn glass(dark: bool) -> Material {
    let saturation = if dark { 1.35 } else { GLASS.saturation };
    Material {
        saturation,
        ..GLASS
    }
}

/// The light of the covers beside the sidebar reaches far into it: measured on
/// a Mac, it fades like a blur of 56 points.
const SIDEBAR_BLUR: f32 = 97.0;
/// Over the lyrics it only softens what is under its words.
const OPEN_BLUR: f32 = 40.0;
/// At the edge of the window a blur takes from beyond it, where the ground of a
/// page has to go on this far.
pub const BEYOND: f32 = 64.0;

/// The sidebar over what runs under it. A Mac lightens the page and keeps its
/// color, wherever the slider of the glass is: white gives EDEDEC and the navy
/// page of an album (9, 25, 62) gives (133, 148, 182).
/// At `open` 1 nothing covers the light of the lyrics.
pub fn sidebar(dark: bool, open: f32) -> Material {
    let glass = Material {
        light_range: (0.515, 0.929),
        dark_range: (0.114, 0.516),
        range_slope: (0.65, 0.25),
        saturation: if dark { 0.6 } else { 0.92 },
        ..Material::blur(SIDEBAR_BLUR)
    };
    styled(glass.lerp(&Material::blur(OPEN_BLUR), open), dark)
}

/// `regular` for buttons and the other controls, in the color of the song.
pub fn button(dark: bool) -> Material {
    let tint = crate::song_tone::button(dark);
    styled(
        Material {
            tint,
            ..glass(dark)
        },
        dark,
    )
}

/// Menus, dialogs, toasts and tooltips.
pub fn raised(dark: bool) -> Material {
    let tint = crate::song_tone::glass(dark);
    let glass = Material {
        tint,
        ..Material::THICK
    };
    styled(glass, dark)
}

pub fn control(dark: bool) -> Material {
    let tint = Some(crate::song_tone::accent(colors::GLASS_CONTROL));
    let glass = Material {
        tint,
        ..Material::CLEAR
    };
    styled(glass, dark)
}

/// Width of the sidebar; its separator sits right after it.
pub const SIDEBAR_WIDTH: f32 = 208.0;

#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    pub compact: bool,
    pub sidebar: bool,
    pub content_x: f32,
    pub content_width: f32,
    pub player_x: f32,
    pub player_y: f32,
    pub player_width: f32,
    pub player_height: f32,
    pub tab_y: f32,
    pub bottom_inset: f32,
}

impl Metrics {
    pub fn new(width: f32, height: f32) -> Self {
        let compact = width < 900.0;
        let sidebar = !compact;
        let content_x = if sidebar {
            SIDEBAR_WIDTH + 34.0
        } else {
            spacing::XL
        };
        let right = if sidebar { 34.0 } else { spacing::XL };
        let content_width = (width - content_x - right).max(0.0);
        let player_height = 54.0;
        let player_width = if compact {
            (width - 40.0).clamp(0.0, 640.0)
        } else {
            content_width.min(700.0)
        };
        let player_x = if compact {
            (width - player_width) * 0.5
        } else {
            content_x + (content_width - player_width) * 0.5
        };
        let player_y = if compact {
            (height - 137.0).max(80.0)
        } else {
            (height - player_height - spacing::XL).max(80.0)
        };
        let tab_y = (height - 76.0).max(0.0);
        let bottom_inset = if compact { 156.0 } else { 104.0 };
        Self {
            compact,
            sidebar,
            content_x,
            content_width,
            player_x,
            player_y,
            player_width,
            player_height,
            tab_y,
            bottom_inset,
        }
    }

    pub fn genre_columns(self) -> usize {
        if self.content_width >= 1080.0 {
            4
        } else if self.content_width >= 640.0 {
            3
        } else {
            2
        }
    }

    pub fn album_columns(self) -> usize {
        if self.content_width >= 1180.0 {
            5
        } else if self.content_width >= 900.0 {
            4
        } else if self.content_width >= 560.0 {
            3
        } else {
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Metrics;

    #[test]
    fn compact_layout_stacks_player_above_tabs() {
        let metrics = Metrics::new(390.0, 844.0);
        assert!(metrics.compact);
        assert_eq!(metrics.genre_columns(), 2);
        assert!(metrics.player_y + metrics.player_height <= metrics.tab_y);
        assert_eq!(metrics.player_x, 20.0);
    }

    #[test]
    fn wide_layout_centers_a_narrower_player() {
        let metrics = Metrics::new(1440.0, 900.0);
        assert!(metrics.sidebar);
        assert_eq!(metrics.player_width, 700.0);
        assert!(metrics.player_x >= metrics.content_x);
        assert_eq!(metrics.album_columns(), 4);
    }
}

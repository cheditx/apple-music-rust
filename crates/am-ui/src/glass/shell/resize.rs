//! The divider uses logical points, like the window and the rest of the sidebar.
use crate::{chrome::TITLE_BAR, lang::tr, theme};
use rust_glass::accessibility::{Action, Role};
use rust_glass::context::Cursor;
use rust_glass::input::Key;
use rust_glass::prelude::*;

const MIN: f32 = 184.;
const MAX: f32 = 420.;
const STEP: f32 = 8.;

fn fitted(preferred: Option<u16>, limit: f32) -> f32 {
    preferred
        .map(f32::from)
        .unwrap_or_else(theme::default_sidebar_width)
        .clamp(MIN, limit)
}

/// Only a release, a reset or a keyboard/accessibility action changes the
/// preference. Shrinking the window or opening the queue only limits this frame.
pub(in crate::glass) fn place(ctx: &mut Context, preferred: &mut Option<u16>, limit: f32) {
    let limit = limit.floor().clamp(MIN, MAX);
    let mut width = fitted(*preferred, limit);
    let id = Id::new("library-divider");
    let layer = ctx.layer(id, Order::Bar);
    let top = TITLE_BAR / ctx.zoom;
    let height = (ctx.screen.height() - top - 6.).max(0.);
    // Keep most of the hit area in the gutter, clear of the scrollbar.
    let hit = rect(width - 2., top, 10., height);
    let response = ctx.interact(id, hit, hit, layer, Sense::Drag);
    ctx.focusable(id);
    let focused = ctx.shows_focus(id);
    let key = |ctx: &mut Context, key| {
        focused
            && !ctx.input.modifiers.command
            && !ctx.input.modifiers.alt
            && ctx.input.take_key(key)
    };
    let grab = id.with("grab");
    let mut next = None;
    if response.double_clicked || key(ctx, Key::Enter) {
        ctx.set(grab, None::<f32>);
        *preferred = None;
        width = fitted(None, limit);
    } else if response.held || response.released {
        if response.pressed {
            ctx.set(grab, Some(width));
        }
        if ctx.input.take_key(Key::Escape) {
            ctx.set(grab, None::<f32>);
        }
        if let (Some(start), Some(at)) = (ctx.get::<Option<f32>>(grab), response.pointer) {
            width = (start + at.x - ctx.input.press_origin.x)
                .round()
                .clamp(MIN, limit);
            if response.released && width != start {
                next = Some(width);
            }
        }
    } else if key(ctx, Key::Left) || ctx.access_requested(id, &Action::Decrement) {
        next = Some(width - STEP);
    } else if key(ctx, Key::Right) || ctx.access_requested(id, &Action::Increment) {
        next = Some(width + STEP);
    } else if let Some(value) = ctx.take_access_number(id).filter(|v| v.is_finite()) {
        next = Some(value as f32);
    }
    if let Some(value) = next {
        width = value.round().clamp(MIN, limit);
        *preferred = Some(width as u16);
    }
    theme::place_sidebar(width);
    let bounds = rect(width - 2., top, 10., height);
    if let Some(node) = ctx.access_node(id, Role::Slider, bounds, layer) {
        node.label(tr("Sidebar Width"));
        node.numeric(width.into(), MIN.into(), limit.into(), Some(STEP.into()));
    }
    let hover = (response.hovered || response.held) && !ctx.input.touch;
    if hover {
        ctx.cursor = Cursor::ResizeHorizontal;
    }
    let on = hover || focused;
    let amount = if ctx.theme.reduce_motion {
        f32::from(on)
    } else {
        ctx.animate_bool(id.with("lit"), on, Tuning::SNAP)
    };
    if amount > 0. {
        let ink = ctx
            .theme
            .accent
            .fade(amount * if focused || response.held { 0.9 } else { 0.55 });
        let screen = ctx.screen;
        ctx.painter(layer, screen)
            .fill(rect(width - 1., top, 3., height), Corner::Capsule, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::input::Event;

    fn frame(ctx: &mut Context, pref: &mut Option<u16>, events: &[Event]) -> f32 {
        ctx.begin_frame(vec2(1280., 800.), 1., ctx.time + 1. / 60., events);
        place(ctx, pref, 612.);
        ctx.end_frame();
        theme::sidebar_width()
    }

    #[test]
    fn dragging_keeps_the_grab_offset_and_commits_once() {
        let mut ctx = Context::new();
        let mut pref = None;
        let at = |x| Event::PointerMoved(vec2(x, 180.));
        frame(&mut ctx, &mut pref, &[at(244.)]);
        frame(&mut ctx, &mut pref, &[Event::PointerDown]);
        assert_eq!(frame(&mut ctx, &mut pref, &[at(324.)]), 320.);
        assert_eq!(pref, None);
        assert_eq!(frame(&mut ctx, &mut pref, &[Event::PointerUp]), 320.);
        assert_eq!(pref, Some(320));
        frame(&mut ctx, &mut pref, &[at(321.)]);
        frame(&mut ctx, &mut pref, &[Event::PointerDown]);
        assert_eq!(frame(&mut ctx, &mut pref, &[at(700.)]), MAX);
        frame(&mut ctx, &mut pref, &[Event::Key(Key::Escape)]);
        assert_eq!(frame(&mut ctx, &mut pref, &[Event::PointerUp]), 320.);
        assert_eq!(pref, Some(320));
        for _ in 0..60 {
            frame(&mut ctx, &mut pref, &[]);
        }
        assert!(!ctx.wants_repaint());
        frame(&mut ctx, &mut pref, &[at(322.)]);
        for _ in 0..2 {
            frame(&mut ctx, &mut pref, &[Event::PointerDown]);
            frame(&mut ctx, &mut pref, &[Event::PointerUp]);
        }
        assert_eq!(pref, None);
        assert_eq!(theme::sidebar_width(), 240.);
    }

    #[test]
    fn resetting_uses_the_current_layout_and_clamps_saved_values() {
        theme::set_interface(am_config::InterfaceStyle::Golden);
        assert_eq!(fitted(None, MAX), 208.);
        assert_eq!(fitted(Some(0), MAX), MIN);
        assert_eq!(fitted(Some(u16::MAX), MAX), MAX);
        theme::set_interface(am_config::InterfaceStyle::Classic);
        assert_eq!(fitted(None, MAX), 240.);
    }

    #[test]
    fn keyboard_resize_and_temporary_limits_keep_the_preference() {
        let mut ctx = Context::new();
        ctx.theme.reduce_motion = true;
        ctx.set_accessibility(true);
        let mut pref = Some(380);
        frame(&mut ctx, &mut pref, &[]);
        frame(&mut ctx, &mut pref, &[Event::Key(Key::Tab)]);
        assert_eq!(frame(&mut ctx, &mut pref, &[Event::Key(Key::Left)]), 372.);
        let slider = ctx
            .access_nodes()
            .iter()
            .find(|n| n.role == Role::Slider)
            .unwrap();
        assert!(slider.focusable && !slider.label.is_empty());
        assert_eq!(slider.numeric.unwrap().value, 372.);
        assert_eq!(fitted(pref, 260.), 260.);
        assert_eq!(frame(&mut ctx, &mut pref, &[]), 372.);
        frame(&mut ctx, &mut pref, &[Event::Key(Key::Enter)]);
        assert_eq!(pref, None);
    }
}

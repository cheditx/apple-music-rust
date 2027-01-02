//! How the menus of a Mac, see [`super`], come and go. They move less than
//! those of iOS: a menu is there at once, and goes in a short fade after the
//! chosen row has blinked. Measured on Music for macOS 27.2 at 40 fps.

use super::{END, MORE, PAD, place};
use crate::context::{Context, Id, Order, Response, Sense};
use crate::geometry::{Rect, Vec2, vec2};
use crate::input::Key;
use crate::material::{Corner, Glass};
use crate::ui::Ui;

const CORNER: f32 = 12.0;
/// The widest a menu gets for its labels.
const WIDEST: f32 = 420.0;
/// Seconds a menu takes to fade, and the chosen row to blink before that: off
/// until the first, back until the second.
const FADE: f32 = 0.22;
const BLINK: (f32, f32) = (0.09, 0.15);

/// What the rows of one menu share, kept by layer.
#[derive(Clone, Copy, Default)]
pub(crate) struct Host {
    frame: u64,
    /// The row that was clicked, and whether it shows now that the menu goes.
    picked: Option<Id>,
    going: Option<bool>,
    /// Where the longest row ends, and whether one leads to more.
    longest: f32,
    leads: bool,
    /// A line is due before the next row.
    line: bool,
}

impl Host {
    fn key(layer: usize) -> Id {
        Id::new("desktop menu host").with(layer)
    }

    /// Runs `f` on what the rows around `ui` share, if they are those of a
    /// menu of a Mac.
    pub(super) fn with<R>(ui: &mut Ui, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        ui.ctx.theme.desktop_menu?;
        let key = Self::key(ui.layer);
        let mut host: Self = ui.ctx.get(key);
        let result = (host.frame == ui.ctx.frame).then(|| f(&mut host))?;
        ui.ctx.set(key, host);
        Some(result)
    }

    /// Whether the row `r` is drawn as the chosen one.
    pub(super) fn lit(ui: &mut Ui, r: &Response) -> bool {
        let shows = Self::with(ui, |host| {
            if r.clicked {
                host.picked = Some(r.id);
            }
            host.going.map(|on| on && host.picked == Some(r.id))
        });
        shows.flatten().unwrap_or(r.hovered || ui.ctx.shows_focus(r.id))
    }

    /// Notes a row whose words end at `end`.
    pub(super) fn note(ui: &mut Ui, end: f32, leads: bool) {
        Self::with(ui, |host| {
            host.longest = host.longest.max(end);
            host.leads |= leads;
        });
    }

    /// Asks for a line before the next row. Returns whether `ui` is inside
    /// such a menu.
    pub(crate) fn line(ui: &mut Ui) -> bool {
        Self::with(ui, |host| host.line |= host.longest > 0.0).is_some()
    }

    /// Whether a line comes before the row that is drawn next.
    pub(super) fn line_due(ui: &mut Ui) -> bool {
        Self::with(ui, |host| std::mem::take(&mut host.line)) == Some(true)
    }

    /// How wide the panel is for its rows, between the two widths of `room`.
    fn width(&self, room: (f32, f32), screen: Rect) -> f32 {
        if self.longest == 0.0 {
            return room.1;
        }
        let end = if self.leads { MORE } else { END };
        let most = WIDEST.min(screen.width() - 24.0).max(room.1);
        (self.longest + PAD * 2.0 + end).ceil().min(most).max(room.0)
    }
}

#[derive(Clone, Copy, Default)]
struct Menu {
    live: bool,
    born: u64,
    /// The last frame that drew it, and whether it was open there.
    seen: (u64, bool),
    anchor: Rect,
    size: Vec2,
    picked: Option<Id>,
    /// Seconds since it was closed.
    gone: f32,
}

/// The menu `id` with the rows of `f`, at the point or under the button
/// `anchor`. It is as wide as its longest row, and at least the first width of
/// `room`. The second one is for a menu without rows.
pub(in crate::widgets::menu) fn show(
    ctx: &mut Context,
    id: Id,
    anchor: Rect,
    room: (f32, f32),
    f: impl FnOnce(&mut Ui),
) {
    let key = id.with("desktop menu");
    let mut s: Menu = ctx.get(key);
    if s.live && ctx.popup_left(id, s.seen) {
        s.live = false;
    }
    let open = ctx.popup_open(id);
    let moved = !anchor.is_positive() && anchor != s.anchor;
    if open && (!s.live || !s.seen.1 || moved) {
        s = Menu { live: true, born: ctx.frame, size: s.size, ..Menu::default() };
    }
    if open {
        s.anchor = anchor;
    } else if s.live {
        s.gone += ctx.dt;
    }
    let blink = if s.picked.is_some() { BLINK.1 } else { 0.0 };
    let shown = 1.0 - ease((s.gone - blink) / FADE);
    if !s.live || !open && (ctx.theme.reduce_motion || shown <= 0.0) {
        s.live = false;
        ctx.set(key, s);
        return;
    }
    s.seen = (ctx.frame, open);
    if !open {
        ctx.request_repaint();
    }
    let rect = place(s.anchor, s.size, ctx.screen);
    let layer = ctx.layer(key, Order::Popup);
    if open {
        ctx.interact(key.with("block"), rect, Rect::EVERYTHING, layer, Sense::Hover);
        ctx.hold_focus_unless_typing(layer, s.anchor.is_positive());
    }
    // The frame it opens in only measures its rows, and is drawn again.
    let young = ctx.frame == s.born;
    let host = Host {
        frame: ctx.frame,
        picked: s.picked.filter(|_| !open),
        going: (!open).then_some(!(0.0..BLINK.0).contains(&s.gone)),
        ..Host::default()
    };
    ctx.set(Host::key(layer), host);
    let height = panel(ctx, layer, key, rect, if young { 0.0 } else { shown }, open, f);
    if open {
        let host: Host = ctx.get(Host::key(layer));
        s.picked = host.picked;
        let size = vec2(host.width(room, ctx.screen), height);
        if size != s.size {
            s.size = size;
            ctx.request_relayout();
        }
        let own = rect.union(if s.anchor.is_positive() { s.anchor } else { rect });
        if !young && (ctx.pressed_outside(own) || ctx.input.take_key(Key::Escape)) {
            s.picked = None;
            ctx.set_popup(id, false);
        }
    }
    ctx.set(key, s);
}

/// The glass and the rows of a menu. Returns the height they need.
fn panel(
    ctx: &mut Context,
    layer: usize,
    key: Id,
    rect: Rect,
    shown: f32,
    open: bool,
    f: impl FnOnce(&mut Ui),
) -> f32 {
    let mut glass = Glass::new(rect, Corner::Radius(CORNER), ctx.theme.thick).presence(shown);
    let behind = ctx.prepare_glass(key, &mut glass, false);
    ctx.painter(layer, Rect::EVERYTHING).glass(&glass);
    let mut ui = Ui::new(ctx, layer, key, rect.shrink(PAD));
    ui.max_rect.max.y = 1.0e5;
    ui.clip = rect.shrink(1.0);
    ui.opacity = shown;
    ui.surface = behind.surface();
    ui.spacing = 0.0;
    ui.still = !open;
    f(&mut ui);
    ui.used().height() + 2.0 * PAD
}

/// The default curve of Core Animation, which sets off fast and lands softly:
/// a cubic Bezier by way of (0.25, 0.1) and (0.25, 1).
fn ease(x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let at = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let middle = (low + high) * 0.5;
        if at(0.25, 0.25, middle) < x { low = middle } else { high = middle }
    }
    at(0.1, 1.0, (low + high) * 0.5)
}

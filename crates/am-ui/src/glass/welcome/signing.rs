//! The page of an account that is being connected: its picture in rings of
//! coloured dots that turn, with what it brings going round among them.

use std::f32::consts::TAU;

use rust_glass::geometry::{lerp, smoothstep};
use rust_glass::prelude::*;

use super::badge::{self, BADGE};
use super::{appearance as look, GlassApp};
use crate::theme::colors;
use crate::{widgets, App};

/// Radius of the picture, in points.
const PICTURE: f32 = 73.0;
/// Radius of each ring and of its dots, in radii of the picture, and how far
/// the ring is turned, in dots.
const RINGS: [(f32, f32, f32); 4] = [
    (1.29, 0.053, 0.0),
    (1.47, 0.067, 0.5),
    (1.63, 0.071, 0.0),
    (1.86, 0.100, 0.5),
];
const DOTS: usize = 24;
/// Turns in a second, clockwise.
const PACE: f32 = 1.0 / 12.0;
/// The colors around the picture, from the top on, one every 15 degrees after
/// the first 7.5. They stay in place while the dots run through them.
const COLORS: [u32; 24] = [
    0xFF5984, 0xF6579F, 0xF44DBC, 0xF04ED2, 0xEC50EC, 0xDD50FB, 0xC652FA, 0xB553F9, 0xA666FF,
    0xA07AFF, 0x8495FF, 0x74AEFF, 0x7EB8F4, 0x94B8DE, 0xB4BBCB, 0xC3C1BC, 0xD0BEAA, 0xE0AF97,
    0xDDA48B, 0xEC9B83, 0xED9479, 0xEC8179, 0xEF7179, 0xFF6176,
];

/// Seconds from the page being there: the mark becomes the picture, then the
/// dots come out from behind it, then the first icon.
const TURN: f32 = 0.35;
const BURST: f32 = 0.7;
const FIRST: f32 = 1.75;
/// Seconds between an icon and the next, a quarter of the way further on, and
/// seconds each one is there.
const EVERY: f32 = 1.5;
const STAY: f32 = 1.75;
/// Radius of an icon, in radii of the picture.
const ICON: f32 = 0.56;

const ICONS: [(Icon, u32, u32); 6] = [
    (Icon::Music, 0xFF6482, 0xFA2D48),
    (Icon::MusicLibrary, 0x5AC8FA, 0x0A84FF),
    (Icon::Heart, 0xFF7AA2, 0xFF2D6B),
    (Icon::Radio, 0xFFB340, 0xFF8A00),
    (Icon::Mic, 0xC48BFF, 0x8E44EC),
    (Icon::Download, 0x63E07F, 0x28B84B),
];

/// The color at `turn`, clockwise from the top.
fn color(turn: f32) -> Color {
    let at = (turn * DOTS as f32 - 0.5).rem_euclid(DOTS as f32);
    let (index, share) = (at as usize % DOTS, at.fract());
    Color::hex(COLORS[index]).lerp(Color::hex(COLORS[(index + 1) % DOTS]), share)
}

fn around(turn: f32) -> Vec2 {
    let angle = turn * TAU;
    vec2(angle.sin(), -angle.cos())
}

/// An icon on its way round: which one, where and how large.
struct Passing {
    index: usize,
    at: Vec2,
    grown: f32,
}

/// The icons there are after `elapsed` seconds, in radii from the middle.
fn passing(elapsed: f32) -> impl Iterator<Item = Passing> {
    let since = elapsed - FIRST;
    let last = (since / EVERY).floor();
    [last - 1.0, last].into_iter().filter_map(move |index| {
        let age = since - index * EVERY;
        if index < 0.0 || age >= STAY {
            return None;
        }
        let come = smoothstep(0.0, 0.22, age);
        let go = 1.0 - smoothstep(STAY - 0.45, STAY, age);
        Some(Passing {
            index: index as usize,
            at: around(0.035 + index * 0.25 + age * PACE) * RINGS[3].0,
            grown: come * go,
        })
    })
}

/// The dots after `elapsed` seconds. Those near an icon make way for it.
fn rings(ui: &mut Ui, center: Vec2, radius: f32, elapsed: f32, icons: &[Passing]) {
    let out = smoothstep(0.0, 0.5, elapsed - BURST);
    if out <= 0.0 {
        return;
    }
    let mut painter = ui.painter();
    for (ring, dot, turned) in RINGS {
        for index in 0..DOTS {
            let turn = (index as f32 + turned) / DOTS as f32 + elapsed * PACE;
            let mut at = around(turn) * lerp(0.8, ring, out);
            let mut size = dot * lerp(0.3, 1.0, out);
            for icon in icons {
                let room = ICON * icon.grown;
                let away = at - icon.at;
                let distance = away.length().max(1e-3);
                let reach = room * 1.75;
                if distance < reach {
                    let near = distance / reach;
                    at = icon.at + away / distance * lerp(room * 1.12, reach, near);
                    size *= lerp(0.3, 1.0, near);
                }
            }
            let place =
                Rect::from_center_size(center + at * radius, Vec2::splat(size * radius * 2.0));
            painter.fill(place, Corner::Capsule, color(turn.fract()).fade(out));
        }
    }
}

fn icon(ui: &mut Ui, center: Vec2, radius: f32, passing: &Passing) {
    let (icon, top, bottom) = ICONS[passing.index % ICONS.len()];
    let size = ICON * passing.grown * radius * 2.0;
    if size < 1.0 {
        return;
    }
    let center = center + passing.at * radius;
    let place = Rect::from_center_size(center, Vec2::splat(size));
    let (top, bottom) = (Color::hex(top), Color::hex(bottom));
    let mut painter = ui.painter();
    painter.gradient(place, Corner::Capsule, top, bottom, vec2(0.0, 1.0));
    painter.icon(center, size * 0.56, icon, Color::WHITE);
}

impl GlassApp {
    pub(super) fn draw_signing(&mut self, ui: &mut Ui, app: &App, area: Rect) {
        let now = ui.ctx.time;
        let since = now - *self.welcome.signing_at.get_or_insert(now);
        let still = ui.ctx.theme.reduce_motion;
        // With less motion the rings are there from the start, and rest.
        let elapsed = if still {
            BURST + 0.5
        } else {
            ui.ctx.request_repaint();
            since as f32
        };
        let radius = PICTURE.min(area.width() * 0.2).min(area.height() * 0.14);
        let center = area.center() - vec2(0.0, area.height() * 0.08);
        let icons: Vec<Passing> = passing(elapsed).collect();
        rings(ui, center, radius, elapsed, &icons);

        let turned = smoothstep(0.0, 0.22, elapsed - TURN);
        if turned < 1.0 {
            let size = lerp(1.0, radius * 2.0 / BADGE, turned);
            badge::draw(ui, center, size, 1.0 - turned);
        }
        if turned > 0.0 {
            let size = lerp(BADGE, radius * 2.0, turned);
            let place = Rect::from_center_size(center, Vec2::splat(size));
            let opacity = std::mem::replace(&mut ui.opacity, turned);
            self.draw_picture(ui, app, place);
            ui.opacity = opacity;
        }
        for passing in &icons {
            icon(ui, center, radius, passing);
        }

        // What is known until it is connected may be of another account.
        let typed = if self.welcome.web {
            ""
        } else {
            &self.welcome.email
        };
        let profile = app.profile.as_ref().filter(|_| !app.account_busy);
        let name = profile.and_then(|profile| profile.name.as_deref());
        let name = name.unwrap_or(typed);
        let below = center.y + radius * (RINGS[3].0 + RINGS[3].1) + 34.0;
        let line = |y: f32| rect(area.min.x + 24.0, y, area.width() - 48.0, 28.0);
        let mut write = |text: &str, y: f32, size: f32, weight: Weight, color: Color| {
            let layout = ui.layout_text(text, &TextStyle::new(size).weight(weight));
            let fitted = (line(y).width() / layout.size.x.max(1.0)).min(1.0);
            ui.painter().text_centered(line(y), &layout, color, fitted);
        };
        write(name, below, 22.0, Weight::Bold, look::text());
        let status = self.welcome.texts().signing_in;
        write(
            status,
            below + 32.0,
            15.0,
            Weight::Regular,
            look::secondary(),
        );
    }

    /// The picture of the account, or a person until it is known.
    fn draw_picture(&mut self, ui: &mut Ui, app: &App, place: Rect) {
        let (top, bottom) = (Color::hex(0x7CC0FF), colors::SYSTEM_BLUE);
        let mut painter = ui.painter();
        painter.gradient(place, Corner::Capsule, top, bottom, vec2(0.0, 1.0));
        painter.icon(
            place.center(),
            place.width() * 0.5,
            Icon::User,
            Color::WHITE,
        );
        let picture = self.artwork(app.avatar().filter(|_| !app.account_busy));
        let known = ui.make_id("picture-known");
        let known = ui
            .ctx
            .animate_bool(known, picture.is_some(), Tuning::SMOOTH)
            .clamp(0.0, 1.0);
        if picture.is_some() {
            let opacity = ui.opacity;
            ui.opacity = opacity * known;
            widgets::cover(ui, place, picture, place.width() * 0.5, app.dark);
            ui.opacity = opacity;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_icon_leaves_while_the_next_one_comes() {
        assert_eq!(passing(FIRST - 0.1).count(), 0);
        assert_eq!(passing(FIRST + 0.5).count(), 1);
        assert_eq!(passing(FIRST + EVERY + 0.1).count(), 2);
        assert_eq!(passing(FIRST + EVERY + 0.5).count(), 1);
        for step in 0..400 {
            for icon in passing(step as f32 * 0.05) {
                assert!((0.0..=1.0).contains(&icon.grown));
            }
        }
    }

    #[test]
    fn the_colors_join_at_the_top() {
        let (before, after) = (color(0.9999), color(0.0001));
        assert!((before.r - after.r).abs() < 0.01 && (before.g - after.g).abs() < 0.01);
    }
}

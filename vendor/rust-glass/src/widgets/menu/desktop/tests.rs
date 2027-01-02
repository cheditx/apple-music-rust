//! The menus of macOS against what a recording of Music shows, 40 times a
//! second.

use crate::geometry::{rect, vec2};
use crate::input::{Event, Key};
use crate::paint::GLYPH;
use crate::prelude::*;

const STEP: f64 = 0.025;
const HIGHLIGHT: Color = Color::hex(0x0A70F8);
const LONG: &str = "A label that is longer than its menu";

/// A song with a menu of three rows, in two groups.
struct Stage {
    ctx: Context,
    time: f64,
    /// A click on the button opens the menu, instead of a secondary one.
    button: bool,
}

impl Stage {
    fn new(button: bool) -> Self {
        let mut ctx = Context::new();
        ctx.theme.desktop_menu = Some(HIGHLIGHT);
        let mut stage = Self { ctx, time: 0.0, button };
        stage.step(&[]);
        stage
    }

    fn step(&mut self, events: &[Event]) {
        self.time += STEP;
        self.ctx.begin_frame(vec2(600.0, 400.0), 1.0, self.time, events);
        let button = self.button;
        region(&mut self.ctx, "page", rect(100.0, 20.0, 60.0, 30.0), |ui| {
            let mut song = ui.allocate_response(vec2(60.0, 30.0), Sense::Click);
            song.secondary_clicked |= button && song.clicked;
            let menu = song.id.with("ctx");
            context_menu(ui.ctx, &song, 100.0, |ui| {
                ui.separator();
                if ui.add(MenuItem::new("Play")).clicked() {
                    ui.ctx.set_popup(menu, false);
                }
                ui.add(MenuItem::new(LONG).checked(true));
                ui.separator();
                ui.separator();
                ui.add(MenuItem::new("Share"));
                ui.separator();
            });
        });
        self.ctx.end_frame();
    }

    fn click(&mut self, at: Vec2) {
        for event in [Event::PointerMoved(at), Event::PointerDown, Event::PointerUp] {
            self.step(&[event]);
        }
    }

    fn open(&mut self) {
        self.step(&[Event::PointerMoved(vec2(120.0, 40.0))]);
        self.step(&[Event::SecondaryDown]);
    }

    /// Place and opacity of the glass of the menu, while it shows.
    fn menu(&self) -> Option<(Rect, f32)> {
        let data = &self.ctx.paint.data;
        let glass = data.glasses.iter().find(|glass| glass.opacity > 0.0)?;
        let shape = &data.gshapes[glass.shape_start as usize];
        let size = vec2(shape.half[0], shape.half[1]) * 2.0;
        Some((Rect::from_center_size(vec2(shape.center[0], shape.center[1]), size), glass.opacity))
    }

    /// Whether a row is drawn as the chosen one.
    fn lit(&self) -> bool {
        let blue = |color: [f32; 4]| (color[2] / color[3].max(0.001) - HIGHLIGHT.b).abs() < 0.01 && color[0] < 0.1;
        self.ctx.paint.data.shapes.iter().any(|s| s.kind != GLYPH && blue(s.color))
    }
}

#[test]
fn a_menu_is_there_in_one_image_as_wide_as_its_rows() {
    let mut stage = Stage::new(false);
    stage.open();
    assert_eq!(stage.menu(), None, "it is being measured");
    stage.step(&[]);
    let (area, opacity) = stage.menu().unwrap();
    assert_eq!((opacity, area.min), (1.0, vec2(120.0, 40.0)));
    // Three rows and the one line that stands between two of them.
    assert_eq!(area.height(), 3.0 * 24.0 + 11.0 + 10.0);
    let words = stage.ctx.text.layout(LONG, &TextStyle::new(13.0)).size.x;
    let wanted = words + super::START + super::CHECKS + super::END + 10.0;
    assert!((area.width() - wanted).abs() <= 1.0, "{} instead of {wanted}", area.width());
    stage.step(&[]);
    assert_eq!(stage.menu(), Some((area, 1.0)), "it does not move");
}

#[test]
fn a_button_keeps_its_menu_under_it_and_closes_it_again() {
    let mut stage = Stage::new(true);
    let button = vec2(150.0, 35.0);
    stage.click(button);
    stage.step(&[]);
    assert_eq!(stage.menu().unwrap().0.min, vec2(100.0, 50.0));
    stage.click(button);
    for _ in 0..12 {
        stage.step(&[]);
    }
    assert_eq!(stage.menu(), None);
}

/// How much of the chosen row is left in a recording, by milliseconds since
/// the menu sets off, and the blink before.
#[test]
fn the_chosen_row_blinks_and_the_menu_fades() {
    const SEEN: [(f32, f32); 5] = [(25.0, 0.95), (41.0, 0.71), (96.0, 0.30), (120.0, 0.10), (175.0, 0.01)];
    let mut stage = Stage::new(false);
    stage.open();
    stage.step(&[]);
    stage.click(vec2(140.0, 57.0));
    assert!(stage.lit());
    let mut film = Vec::new();
    for _ in 0..16 {
        stage.step(&[]);
        film.push((stage.lit(), stage.menu().map_or(0.0, |(_, opacity)| opacity)));
    }
    let off = film.iter().take_while(|(lit, _)| !lit).count();
    let still = film.iter().take_while(|(_, opacity)| *opacity == 1.0).count();
    assert!((3..=4).contains(&off), "off for 92 ms: {film:?}");
    assert!((5..=6).contains(&still), "150 ms until it fades: {film:?}");
    for (ms, left) in SEEN {
        let at = (150.0 + ms) / 25.0 - 1.0;
        let (before, after) = (film[at as usize].1, film[at as usize + 1].1);
        let ours = before + (after - before) * at.fract();
        assert!((ours - left).abs() < 0.13, "{ms} ms: {ours} instead of {left}");
    }
}

#[test]
fn without_motion_a_menu_is_gone_at_once() {
    let mut stage = Stage::new(false);
    stage.ctx.theme.reduce_motion = true;
    stage.open();
    stage.step(&[]);
    assert!(stage.menu().is_some());
    stage.step(&[Event::Key(Key::Escape)]);
    stage.step(&[]);
    assert_eq!(stage.menu(), None);
}

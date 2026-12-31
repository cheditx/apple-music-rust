//! The glass against what was measured on a Mac, and its slider in the settings.
use super::*;
use rust_glass::input::Event;
use rust_glass::widgets::panel::Panel;

const SIZE: (u32, u32) = (1280, 860);

/// Glass over a page of one color.
struct Plate {
    page: Color,
    glass: Material,
    dark: bool,
}

impl rust_glass::App for Plate {
    fn update(&mut self, ctx: &mut Context, _: &rust_glass::FrameInfo) {
        ctx.theme.dark = self.dark;
        let ground = ctx.screen.expand(theme::BEYOND);
        ctx.background().fill(ground, 0.0, self.page);
        Panel::new("plate", rect(40.0, 40.0, 220.0, 54.0))
            .corner(Corner::Capsule)
            .material(self.glass)
            .show(ctx, |_| {});
    }
}

#[test]
#[ignore = "requires a GPU"]
fn glass_over_the_page_of_an_album_is_that_of_a_mac() {
    let page = Color::rgb(9.0 / 255.0, 25.0 / 255.0, 62.0 / 255.0);
    for (name, glass, dark, expected, near) in [
        (
            "sidebar",
            theme::sidebar(false, 0.0),
            false,
            [133, 148, 182],
            3,
        ),
        ("buttons", theme::regular(false), false, [129, 145, 180], 20),
        ("player", theme::regular(true), true, [37, 58, 106], 20),
    ] {
        let mut host = Headless::new(300, 134, 1.0).expect("GPU headless renderer");
        let mut plate = Plate { page, glass, dark };
        host.settle(&mut plate, 1.0);
        let pixels = host.pixels();
        let at = (67 * 300 + 150) * 4;
        let color = &pixels[at..at + 3];
        for (ours, mac) in color.iter().zip(expected) {
            assert!(
                (*ours as i32 - mac).abs() <= near,
                "{name}: {color:?}, {expected:?} on a Mac"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/glass-level-*.png"]
async fn the_slider_of_the_glass_changes_it_at_once() {
    let services = services().await;
    let mut app = preview_app(services.clone());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.input = tx;
    let mut host = Headless::new(SIZE.0, SIZE.1, 1.0).expect("GPU headless renderer");
    host.ctx.set_accessibility(true);
    app.setup(&mut host.ctx);
    {
        let mut state = app.app.lock();
        state.screen = Screen::Settings;
        drop(state.open_settings(Some(crate::preferences::Page::Appearance), None));
    }
    for dark in [false, true] {
        app.app.lock().dark = dark;
        for (name, share) in [("clear", 0.0), ("medium", 0.5), ("tinted", 1.0)] {
            host.settle(&mut app, 1.0);
            let slider = host
                .ctx
                .access_nodes()
                .iter()
                .find(|node| {
                    node.label == tr("Transparency")
                        && node.role == rust_glass::accessibility::Role::Slider
                })
                .expect("slider")
                .rect;
            let to = vec2(
                slider.min.x + slider.width() * (0.02 + 0.96 * share),
                slider.center().y,
            );
            for event in [
                Event::PointerMoved(to),
                Event::PointerDown,
                Event::PointerUp,
            ] {
                host.step(&mut app, 1.0 / 60.0, &[event]);
                while let Ok(message) = rx.try_recv() {
                    drop(app.app.lock().dispatch(message));
                }
            }
            let level = services.config.lock().ui.glass;
            assert!((level - share).abs() < 0.06, "{name}: {level}");
            host.settle(&mut app, 1.0);
            assert_eq!(host.ctx.theme.glass_tint, level);
            let theme = if dark { "dark" } else { "light" };
            save_preview(
                &host,
                SIZE.0,
                SIZE.1,
                &format!("glass-level-{theme}-{name}"),
            );
        }
    }
    services.engine.shutdown();
}

use super::*;
use rust_glass::input::Event;

/// At both scales: the marks are so thin that one pixel per point can wash them out.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/window-buttons-*.png"]
async fn renders_the_mac_buttons_in_every_state() {
    let services = services().await;
    let over = [Event::PointerMoved(vec2(45.0, 20.0))];
    let held = [over[0].clone(), Event::PointerDown];
    let away = [Event::PointerLeft, Event::Focus(false)];
    let behind = [Event::Focus(false), over[0].clone()];
    for (theme, dark, scale) in [
        ("light", false, 1),
        ("dark", true, 1),
        ("light", false, 2),
        ("dark", true, 2),
    ] {
        for (state, maximized, events) in [
            ("rest", false, &[][..]),
            ("hover", false, &over[..]),
            ("press", false, &held[..]),
            ("restore", true, &over[..]),
            ("behind", false, &away[..]),
            ("behind-hover", false, &behind[..]),
        ] {
            let mut app = preview_app(services.clone());
            app.app.lock().dark = dark;
            app.window_buttons = am_config::WindowButtons::Mac;
            app.window_maximized = maximized;
            let (width, height) = (600 * scale, 400 * scale);
            let mut host = Headless::new(width, height, scale as f32).expect("preview renderer");
            app.setup(&mut host.ctx);
            host.settle(&mut app, 0.5);
            host.step(&mut app, 1.0 / 60.0, events);
            host.settle(&mut app, 0.5);
            let name = format!("window-buttons-{state}-{theme}-{scale}x");
            save_preview(&host, width, height, &name);
        }
    }
    services.engine.shutdown();
}

/// The marks on their way in and out, and a dot turning grey, frame by frame.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/window-buttons-motion-*.png"]
async fn renders_the_mac_buttons_in_motion() {
    let services = services().await;
    let mut app = preview_app(services.clone());
    app.app.lock().dark = true;
    app.window_buttons = am_config::WindowButtons::Mac;
    let (width, height) = (1200, 800);
    let mut host = Headless::new(width, height, 2.0).expect("preview renderer");
    app.setup(&mut host.ctx);
    host.settle(&mut app, 0.5);
    let away = Event::PointerMoved(vec2(400.0, 300.0));
    for (name, events) in [
        ("in", &[Event::PointerMoved(vec2(45.0, 20.0))][..]),
        ("press", &[Event::PointerDown][..]),
        ("out", &[away, Event::PointerUp][..]),
        ("behind", &[Event::Focus(false)][..]),
    ] {
        host.step(&mut app, 1.0 / 60.0, events);
        for frame in 1..=15 {
            if frame % 3 == 0 {
                let name = format!("window-buttons-motion-{name}-{frame:02}");
                save_preview(&host, width, height, &name);
            }
            host.step(&mut app, 1.0 / 60.0, &[]);
        }
    }
    services.engine.shutdown();
}

/// The welcome shows the buttons before there is a sidebar, which then came to
/// the front and hid them.
#[tokio::test]
#[ignore = "requires a GPU"]
async fn the_buttons_stay_above_the_sidebar_that_comes_after_them() {
    let services = services().await;
    let mut app = preview_app(services.clone());
    app.window_buttons = am_config::WindowButtons::Mac;
    let (width, height) = (1200, 800);
    let mut host = Headless::new(width, height, 1.0).expect("preview renderer");
    app.setup(&mut host.ctx);
    host.ctx.layer(Id::new("window-buttons"), Order::Modal);
    host.settle(&mut app, 0.5);
    let pixels = host.pixels();
    let at = (27 * width as usize + 25) * 4;
    let (red, green) = (pixels[at], pixels[at + 1]);
    assert!(red > 200 && green < 130, "{:?}", &pixels[at..at + 3]);
    services.engine.shutdown();
}

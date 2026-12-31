use super::*;
use rust_glass::input::Event;

fn stage(services: Arc<Services>, dark: bool, size: (u32, u32)) -> (GlassApp, Headless) {
    let mut app = preview_app(services);
    app.app.lock().dark = dark;
    let mut host = Headless::new(size.0, size.1, 1.0).expect("preview renderer");
    app.setup(&mut host.ctx);
    let cover = host.ctx.add_image(256, 256, cover_pixels());
    app.covers
        .insert("preview://cover/800/800".into(), cover, None);
    host.settle(&mut app, 0.6);
    (app, host)
}

/// The bar in its three layouts, and each thing that opens on it.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/player-bar-*.png"]
async fn renders_the_player_bar() {
    let services = services().await;
    for (theme, dark) in [("light", false), ("dark", true)] {
        for size in [(1280, 800), (700, 700), (390, 844)] {
            let (mut app, mut host) = stage(services.clone(), dark, size);
            let mut save = |app: &mut GlassApp, state: &str, events: &[Event]| {
                for event in events {
                    host.step(app, 1.0 / 60.0, std::slice::from_ref(event));
                }
                host.settle(app, 0.6);
                let name = format!("player-bar-{state}-{}-{theme}", size.0);
                save_preview(&host, size.0, size.1, &name);
            };
            let mut explicit = track(1);
            explicit.artist = "Studio Aurora, Night Choir".into();
            {
                let mut state = app.app.lock();
                state.now = Some(explicit);
                state.transport = am_audio::Transport::Playing;
            }
            save(&mut app, "playing", &[]);
            let metrics = Metrics::new(size.0 as f32, size.1 as f32);
            let bar = vec2(metrics.player_x, metrics.player_y);
            let line = bar + vec2(320.0, metrics.player_height - 6.0);
            save(&mut app, "times", &[Event::PointerMoved(line)]);
            let dots = bar + vec2(metrics.player_width - 142.0, 26.0);
            let click = [
                Event::PointerMoved(dots),
                Event::PointerDown,
                Event::PointerUp,
            ];
            if metrics.player_width > 616.0 {
                save(&mut app, "menu", &click);
                assert!(host.ctx.popup_shown());
            }
        }
        let (mut app, mut host) = stage(services.clone(), dark, (1280, 800));
        app.app.lock().now = None;
        host.settle(&mut app, 1.0);
        save_preview(&host, 1280, 800, &format!("player-bar-rest-{theme}"));
        // From the rest to the song, frame by frame.
        {
            let mut state = app.app.lock();
            state.now = Some(track(0));
            state.transport = am_audio::Transport::Playing;
        }
        for frame in 1..=24 {
            host.step(&mut app, 1.0 / 60.0, &[]);
            if frame % 4 == 0 {
                let name = format!("player-bar-waking-{frame:02}-{theme}");
                save_preview(&host, 1280, 800, &name);
            }
        }
    }
    services.engine.shutdown();
}

use super::*;
use rust_glass::input::Event;

/// The button of Sing on the lyrics page, and the slider it grows into.
#[tokio::test]
#[ignore = "requires a GPU"]
async fn the_microphone_grows_into_a_slider() {
    let services = services().await;
    let sing = services.engine.sing();
    let mut app = preview_app(services);
    {
        let mut state = app.app.lock();
        state.dark = true;
        state.screen = Screen::Lyrics;
        state.transport = am_audio::Transport::Paused;
        state.now.as_mut().expect("song").artwork = Some(artwork());
    }
    let mut host = Headless::new(1280, 800, 1.0).expect("GPU headless renderer");
    app.setup(&mut host.ctx);
    host.ctx.set_accessibility(true);
    let image = host.ctx.add_image(256, 256, cover_pixels());
    app.covers
        .insert("preview://cover/800/800".into(), image, Some(image));
    host.settle(&mut app, 1.0);
    save_preview(&host, 1280, 800, "sing-button");
    let name = tr("Lower the singer's voice");
    let button = host
        .ctx
        .access_nodes()
        .iter()
        .find(|node| node.label == name)
        .expect("the button")
        .rect;
    let at = button.center();
    // The messages of the click are not run here: Sing is turned on by hand.
    host.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(at)]);
    host.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    sing.engage(true);
    sing.set_level(0.5);
    host.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);

    for _ in 0..60 {
        host.step(&mut app, 1.0 / 60.0, &[]);
    }
    save_preview(&host, 1280, 800, "sing-open");
}

use super::*;
use rust_glass::input::Event;

fn find(host: &Headless, label: &str) -> Vec<Rect> {
    let nodes = host.ctx.access_nodes().iter();
    nodes
        .filter(|node| node.label == label)
        .map(|node| node.rect)
        .collect()
}

fn click(app: &mut GlassApp, host: &mut Headless, at: Vec2, button: Event) {
    let up = matches!(button, Event::PointerDown).then_some(Event::PointerUp);
    for event in [Event::PointerMoved(at), button].into_iter().chain(up) {
        host.step(app, 1.0 / 60.0, &[event]);
    }
}

#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn every_page_of_a_wide_window_has_one_way_back() {
    let services = services().await;
    let mut app = preview_app(services.clone());
    let (input, mut sent) = tokio::sync::mpsc::unbounded_channel();
    app.input = input;
    let mut host = Headless::new(1280, 800, 1.0).expect("GPU headless renderer");
    host.ctx.set_accessibility(true);
    app.setup(&mut host.ctx);
    app.app.lock().history.clear();
    app.app.lock().screen = Screen::Albums;
    host.settle(&mut app, 0.8);
    assert!(
        find(&host, tr("Back")).is_empty(),
        "there is no page before"
    );

    app.app.lock().history.push(Screen::Home);
    for (name, screen, page) in [
        ("albums", Screen::Albums, None),
        ("home", Screen::Home, None),
        ("queue", Screen::Queue, None),
        ("lyrics", Screen::Lyrics, None),
        ("account", Screen::Account, None),
        ("calendar", Screen::ListeningCalendar, None),
        (
            "settings",
            Screen::Settings,
            Some(crate::preferences::Page::Playback),
        ),
    ] {
        app.app.lock().screen = screen;
        app.app.lock().preferences.page = page;
        for dark in [false, true] {
            app.app.lock().dark = dark;
            host.settle(&mut app, 1.2);
            let tone = if dark { "dark" } else { "light" };
            save_preview(&host, 1280, 800, &format!("back-{name}-{tone}"));
        }
        let arrows = find(&host, tr("Back"));
        assert_eq!(arrows.len(), 1, "{name}");
        while sent.try_recv().is_ok() {}
        click(&mut app, &mut host, arrows[0].center(), Event::PointerDown);
        let back = std::iter::from_fn(|| sent.try_recv().ok());
        let back = back.filter(|message| matches!(message, Message::Back));
        assert_eq!(back.count(), 1, "{name}");
    }
    services.engine.shutdown();
}

#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn the_menu_of_the_playlists_remembers_the_place_and_the_last_ones() {
    let services = services().await;
    let mut app = preview_app(services.clone());
    let (input, mut sent) = tokio::sync::mpsc::unbounded_channel();
    app.input = input;
    {
        let mut state = app.app.lock();
        state.trust_library();
        state.screen = Screen::Songs;
        let (playlists, folders) = filed_playlists();
        state.playlists = playlists;
        for playlist in &mut state.playlists {
            playlist.editable = true;
        }
        state.playlist_folders = folders;
        let recent = state.playlists.iter().rev().take(2).map(|p| p.id.0.clone());
        let recent = recent.collect();
        let mut config = services.config.lock();
        config.ui.recent_playlists = recent;
        config.ui.playlist_place = am_config::PlaylistPlace::Random;
    }
    let mut host = Headless::new(1280, 900, 1.0).expect("GPU headless renderer");
    host.ctx.set_accessibility(true);
    app.setup(&mut host.ctx);
    host.settle(&mut app, 0.5);
    let song = find(&host, &track(1).title).last().expect("a row").center();
    click(&mut app, &mut host, song, Event::SecondaryDown);
    host.settle(&mut app, 0.6);
    let add = find(&host, tr("Add to Playlist"))
        .last()
        .expect("a row")
        .center();
    click(&mut app, &mut host, add, Event::PointerDown);
    host.settle(&mut app, 0.6);
    save_preview(&host, 1280, 900, "playlist-menu");
    while sent.try_recv().is_ok() {}
    let start = find(&host, tr("At the start"))
        .last()
        .expect("a row")
        .center();
    click(&mut app, &mut host, start, Event::PointerDown);
    let place = std::iter::from_fn(|| sent.try_recv().ok());
    let place = place.filter(|message| {
        matches!(
            message,
            Message::SetPlaylistPlace(am_config::PlaylistPlace::Start)
        )
    });
    assert_eq!(place.count(), 1);
    services.engine.shutdown();
}

use super::home::stage;
use super::*;
use am_applemusic::home::HomeSection;
use rust_glass::input::Event;

/// The pins, the playlists and the listener, with and without a name.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/sidebar-*.png"]
async fn renders_the_sidebar_as_on_a_mac() {
    let services = services().await;
    for (name, dark, hidden) in [("name", true, false), ("photo", false, true)] {
        let (mut app, mut host) = stage(services.clone(), dark, (980, 900));
        {
            let mut state = app.app.lock();
            state.collapsed_sections.clear();
            state.playlists = filed_playlists().0;
            for (index, playlist) in state.playlists.iter_mut().enumerate() {
                playlist.name = ["Night Drive", "Sunday", "Focus", "Rain"][index % 4].into();
                playlist.artwork = track(index).artwork;
            }
            state.playlists[2].id = am_core::Id::new("p.favourites");
            state.pinned_playlists = (0..2)
                .map(|index| (state.playlists[index].id.0.clone(), None))
                .collect();
            state.profile = Some(am_applemusic::AccountProfile {
                picture: track(1).artwork,
                name: Some("Mira Lane".into()),
                handle: None,
                subscribed: None,
                storefront: None,
            });
            if hidden {
                drop(state.update(Message::ToggleSidebarPage(shell::ACCOUNT_NAME)));
            }
        }
        host.settle(&mut app, 1.0);
        save_preview(&host, 980, 900, &format!("sidebar-{name}"));
    }
    services.engine.shutdown();
}

/// Hidden, two names look the same, and neither is seen before the ink.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/account-ink-*.png"]
async fn the_ink_says_nothing_of_the_name_under_it() {
    let services = services().await;
    let named = |name: &str| am_applemusic::AccountProfile {
        picture: None,
        name: Some(name.into()),
        handle: None,
        subscribed: None,
        storefront: None,
    };
    for dark in [true, false] {
        let shot = |name: &str| {
            let (mut app, mut host) = stage(services.clone(), dark, (980, 700));
            {
                let mut state = app.app.lock();
                drop(state.update(Message::ToggleSidebarPage(shell::ACCOUNT_NAME)));
                state.profile = None;
            }
            host.settle(&mut app, 0.5);
            app.app.lock().profile = Some(named(name));
            let mut frames = Vec::new();
            for frame in 0..40 {
                host.step(&mut app, 1.0 / 60.0, &[]);
                if frame % 13 == 0 {
                    frames.push(host.pixels());
                }
            }
            save_preview(&host, 980, 700, &format!("account-ink-{dark}"));
            drop(
                app.app
                    .lock()
                    .update(Message::ToggleSidebarPage(shell::ACCOUNT_NAME)),
            );
            frames
        };
        let (short, long) = (shot("Al"), shot("Wilhelmina Longname"));
        assert!(short == long, "the ink depends on the name");
        assert!(short[0] != short[1], "the grains stay still");
    }
    services.engine.shutdown();
}

/// A shelf of songs, between the shelves of covers.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/home-songs.png"]
async fn renders_a_shelf_of_songs_like_the_others() {
    let services = services().await;
    let (mut app, mut host) = stage(services.clone(), true, (1200, 900));
    {
        let mut state = app.app.lock();
        let shelves = &mut state.home.sections;
        shelves.remove(0);
        shelves.insert(
            0,
            HomeSection {
                title: "Songs of the Week".into(),
                hero: false,
                recent: false,
                items: Vec::new(),
                tracks: (0..12).map(track).collect(),
            },
        );
    }
    host.settle(&mut app, 1.0);
    save_preview(&host, 1200, 900, "home-songs");
    services.engine.shutdown();
}

/// The page of an album and of a playlist, as in Apple's guide and on a Mac.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/page-*.png"]
async fn renders_albums_and_playlists_as_on_a_mac() {
    let services = services().await;
    for (name, dark, size, playlist) in [
        ("album-light", false, (980, 602), false),
        ("album-dark", true, (980, 602), false),
        ("playlist-dark", true, (1090, 696), true),
        ("playlist-light", false, (1440, 900), true),
    ] {
        let (mut app, mut host) = stage(services.clone(), dark, size);
        {
            let mut state = app.app.lock();
            state.history.push(Screen::Home);
            let titles = [
                "First Lantern",
                "Paper Boats",
                "Slow Weather",
                "Harbour",
                "Night Drive",
                "Glass Garden",
            ];
            state.detail_tracks = Arc::new(
                (0..12)
                    .map(|index| {
                        let mut song = track(index % 4);
                        song.id = am_core::Id::new(format!("song-{index}"));
                        song.title = titles[index % 6].into();
                        song.track_number = Some(index as u32 + 1);
                        song.info.explicit = index % 5 == 1;
                        song
                    })
                    .collect(),
            );
            state.favourite_ids = ["song-0".to_string(), "song-3".to_string()].into();
            state.now = Some(state.detail_tracks[3].clone());
            state.transport = am_audio::Transport::Playing;
            // The two pages of the guide: a night and a sky.
            let color = if name == "album-light" {
                0x09193E
            } else {
                0x9FB5C2
            };
            app.covers
                .set_color("preview://cover/800/800", Color::hex(color));
            if playlist {
                state.screen = Screen::Playlist("p.example".into());
                state.detail_title = "Favourite Songs".into();
            } else {
                state.screen = Screen::Album("album-0".into());
                let mut album = state.library.albums[0].clone();
                album.artist = "Studio Aurora".into();
                album.about.description = Some("Recorded over one winter in a house by the sea, the second album of the band keeps the sound of the room: rain on the roof, a clock, a door left open. The songs follow a single night, from the last ferry to the first light, and the synthesizers of the early records give way to strings and a piano that was never quite in tune.".into());
                state.detail_album = Some(album);
                state.detail_title = "Tidelines".into();
            }
        }
        host.settle(&mut app, 2.0);
        save_preview(&host, size.0, size.1, &format!("page-{name}"));
        // What opens on the bar has the look of the window, not that of the bar.
        let metrics = Metrics::new(size.0 as f32, size.1 as f32);
        let bar = vec2(metrics.player_x, metrics.player_y);
        for (opened, from_right) in [("menu", 142.0), ("volume", 26.0)] {
            let at = bar + vec2(metrics.player_width - from_right, 26.0);
            for event in [
                Event::PointerMoved(at),
                Event::PointerDown,
                Event::PointerUp,
            ] {
                host.step(&mut app, 1.0 / 60.0, &[event]);
            }
            host.settle(&mut app, 1.0);
            assert!(host.ctx.popup_shown(), "{name}: {opened}");
            let pixels = host.pixels();
            let inside = at - vec2(20.0, 40.0);
            let start = (inside.y as usize * size.0 as usize + inside.x as usize) * 4;
            let light = pixels[start..start + 3].iter().map(|part| *part as u32);
            let light = light.sum::<u32>() / 3;
            assert_eq!(light < 128, dark, "{name}: {opened} is at {light}");
            save_preview(&host, size.0, size.1, &format!("page-{name}-{opened}"));
            host.step(
                &mut app,
                1.0 / 60.0,
                &[Event::Key(rust_glass::input::Key::Escape)],
            );
            host.settle(&mut app, 0.6);
        }
    }
    services.engine.shutdown();
}

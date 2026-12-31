use super::home::{sections, stage};
use super::*;
use crate::album_page::{section, AlbumPageMsg};
use am_applemusic::home::ItemKind;
use am_applemusic::video::AlbumShelf;
use rust_glass::input::Event;

const NIGHT: u32 = 0x09193E;
const SKY: u32 = 0x9FB5C2;
const LIBRARY: &str = "l.tidelines";
const CATALOG: &str = "1440000001";

/// An album of `count` songs, the second one in the player.
fn open(app: &mut GlassApp, id: &str, color: u32, count: usize) {
    app.covers
        .set_color("preview://cover/800/800", Color::hex(color));
    let mut state = app.app.lock();
    let titles = ["First Lantern", "Paper Boats", "Slow Weather", "Harbour"];
    state.history.push(Screen::Home);
    state.detail_tracks = Arc::new(
        (0..count)
            .map(|index| {
                let mut song = track(index % 4);
                song.id = am_core::Id::new(format!("song-{index}"));
                song.title = titles[index % 4].into();
                song.track_number = Some(index as u32 + 1);
                song.info.explicit = index % 5 == 2;
                song
            })
            .collect(),
    );
    state.favourite_ids = ["song-0".to_string(), "song-1".to_string()].into();
    state.now = Some(state.detail_tracks[1].clone());
    state.transport = am_audio::Transport::Playing;
    let mut album = state.library.albums[0].clone();
    album.id = am_core::Id::new(id);
    album.title = "Tidelines".into();
    album.release_date = Some("2024-11-08".into());
    album.about.genre = Some("Electronic".into());
    album.about.url = Some("https://music.apple.com/it/album/42".into());
    state.screen = Screen::Album(id.into());
    state.detail_title = album.title.clone();
    state.detail_album = Some(album);
}

/// The answer of the catalog about the album of the library.
fn whole(app: &GlassApp, songs: usize) {
    let mut state = app.app.lock();
    let mut album = state.detail_album.clone().unwrap();
    album.about.copyright = Some("℗ 2024 Lantern House / Harbour Records".into());
    state.update_album_page(AlbumPageMsg::Whole {
        id: LIBRARY.into(),
        found: Some((Box::new(album), songs)),
    });
}

/// The first line of the window that is not the same. The glass around the page
/// reflects it, which changes nothing one can see.
fn first_change(before: &[u8], after: &[u8], width: u32) -> Option<usize> {
    let at = before
        .iter()
        .zip(after)
        .position(|(a, b)| a.abs_diff(*b) > 8)?;
    Some(at / (width as usize * 4))
}

#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/albums-*.png"]
async fn renders_albums_of_the_library_and_of_the_catalog() {
    let services = services().await;
    let size = (1207, 840);
    for (theme, dark, color) in [("dark", true, NIGHT), ("light", false, SKY)] {
        let (mut app, mut host) = stage(services.clone(), dark, size);
        open(&mut app, LIBRARY, color, 5);
        app.app.lock().album_page.asking = true;
        host.settle(&mut app, 2.0);
        let before = host.pixels();
        whole(&app, 5);
        host.settle(&mut app, 0.5);
        let after = host.pixels();
        let changed = first_change(&before, &after, size.0).expect("the rights");
        whole(&app, 12);
        host.step(
            &mut app,
            1.0 / 60.0,
            &[Event::PointerMoved(vec2(800.0, 515.0))],
        );
        host.settle(&mut app, 0.5);
        save_preview(&host, size.0, size.1, &format!("albums-library-{theme}"));
        assert!(changed > 640, "{theme}: the page moved at {changed}");
    }

    // A dark cover in a light window makes the whole page dark.
    for (theme, dark, color) in [
        ("dark", true, NIGHT),
        ("light", false, SKY),
        ("light-night", false, NIGHT),
    ] {
        let size = (1207, 1500);
        let (mut app, mut host) = stage(services.clone(), dark, size);
        open(&mut app, CATALOG, color, 11);
        {
            let cards: Vec<_> = sections().into_iter().flat_map(|s| s.items).collect();
            let albums: Vec<_> = cards
                .iter()
                .filter(|card| card.kind == ItemKind::Album)
                .cloned()
                .collect();
            let shelf = |shelf| (shelf, section(shelf, "Studio Aurora", albums.clone()));
            let mut state = app.app.lock();
            let about = &mut state.detail_album.as_mut().unwrap().about;
            about.copyright = Some("℗ 2024 Lantern House".into());
            let shelves = vec![shelf(AlbumShelf::MoreByArtist), shelf(AlbumShelf::AlsoLike)];
            state.update_album_page(AlbumPageMsg::Shelves {
                album: CATALOG.into(),
                shelves,
            });
        }
        host.settle(&mut app, 2.0);
        save_preview(&host, size.0, size.1, &format!("albums-catalog-{theme}"));
    }

    let (mut app, mut host) = stage(services.clone(), true, size);
    open(&mut app, LIBRARY, NIGHT, 5);
    app.app.lock().screen = Screen::Playlist("p.example".into());
    host.settle(&mut app, 2.0);
    save_preview(&host, size.0, size.1, "albums-playlist-dark");
    services.engine.shutdown();
}

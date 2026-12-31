use am_applemusic::artist::Wide;
use am_core::Artwork;
use rust_glass::app::App as _;
use rust_glass::headless::Headless;

use super::*;
use crate::glass::preview_tests::{preview_app, save_preview, services, track};
use crate::Screen;

const NAME: &str = "Studio Aurora";

fn picture(name: &str, width: u32, height: u32) -> Artwork {
    Artwork {
        url_template: format!("preview://{name}"),
        width: Some(width),
        height: Some(height),
    }
}

const CONCERTS: &str = "https://music.apple.com/it/concerts/artist/7";

fn page() -> ArtistPage {
    let card = |index: usize, link| ArtistCard {
        title: [
            "Night Drive",
            "Songs From The Motion Picture Deluxe",
            "Blue",
        ][index % 3]
            .into(),
        subtitle: format!("{}", 2026 - index),
        artwork: Some(picture(&format!("cover-{}", index % 4), 400, 400)),
        explicit: index % 2 == 0,
        link,
    };
    let album = |index: usize| card(index, CardLink::Album(index.to_string()));
    let artist = |index: usize| {
        card(
            index,
            CardLink::Artist {
                id: index.to_string(),
                name: "Other".into(),
            },
        )
    };
    let shelf = |title: &str, shape, cards| ArtistShelf {
        title: title.into(),
        shape,
        cards,
    };
    ArtistPage {
        id: "7".into(),
        name: NAME.into(),
        portrait: Some(picture("portrait", 600, 600)),
        logo: Some(picture("logo", 800, 320)),
        favourite: Some(false),
        url: Some("https://music.apple.com/it/artist/7".into()),
        concerts: Some(CONCERTS.into()),
        featured: Some(Featured {
            heading: Heading::Pinned,
            card: album(0),
            date: "2026-04-24".into(),
            tracks: Some(1),
        }),
        top: (0..20).map(track).collect(),
        top_years: vec!["1982".into(); 20],
        shelves: vec![
            shelf("Albums", CardShape::Cover, (0..9).map(album).collect()),
            shelf(
                "Music Videos",
                CardShape::Video,
                (0..5).map(album).collect(),
            ),
            shelf("Compilations", CardShape::Cover, vec![album(3)]),
            shelf(
                "Similar Artists",
                CardShape::Circle,
                (0..9).map(artist).collect(),
            ),
        ],
        ..ArtistPage::default()
    }
}

/// Made-up pictures: a face on a pale ground, letters on a clear one.
fn paint(url: &str, width: u32, height: u32) -> image::RgbaImage {
    let hue = url.bytes().map(u32::from).sum::<u32>() % 160;
    image::RgbaImage::from_fn(width, height, |x, y| {
        let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
        if url.contains("logo") {
            let ink = (u * 7.0).fract() < 0.7 && !(0.3..0.7).contains(&v) || u * 7.0 % 2.0 < 0.5;
            return image::Rgba([255, 255, 255, if ink { 255 } else { 0 }]);
        }
        let ratio = width as f32 / height as f32;
        let away = ((u - 0.5) * ratio).hypot(v - 0.4);
        if away < 0.22 || (v > 0.7 && ((u - 0.5) * ratio).abs() < 0.32) {
            return image::Rgba([60, 40 + (hue / 4) as u8, 70, 255]);
        }
        let shade = 120 + (v * 80.0) as u32;
        image::Rgba([shade as u8, (60 + hue) as u8, 170, 255])
    })
}

fn open_page(app: &mut GlassApp, host: &mut Headless, page: ArtistPage, dark: bool) {
    app.setup(&mut host.ctx);
    app.covers = Default::default();
    {
        let mut state = app.app.lock();
        state.dark = dark;
        state.history.push(Screen::Home);
        state.screen = Screen::Artist(page.name.clone());
        state.artists.pages.insert(page.name.clone(), page);
    }
    for (url, width, height) in [
        ("preview://portrait", 600, 600),
        ("preview://logo", 800, 320),
        ("preview://wide", 1600, 800),
        ("preview://cover-0", 400, 400),
        ("preview://cover-1", 400, 400),
        ("preview://cover-2", 400, 400),
        ("preview://cover-3", 400, 400),
    ] {
        let pixels = image::DynamicImage::ImageRgba8(paint(url, width, height));
        let soft = crate::glass::lyrics::backdrop(&pixels);
        let (color, light) = crate::song_tone::analyse(&soft);
        let middle = super::middle(&soft);
        let image = host
            .ctx
            .add_image(width, height, pixels.into_rgba8().into_raw());
        let (across, down) = soft.dimensions();
        let soft = host.ctx.add_image(across, down, soft.into_raw());
        app.covers.insert(url.into(), image, Some(soft));
        app.covers.set_tone(url, color, light);
        app.covers.set_middle(url, middle);
    }
}

#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn render_artist_pages() {
    let services = services().await;
    let plain = || ArtistPage {
        logo: None,
        concerts: None,
        featured: None,
        ..page()
    };
    let wide = || ArtistPage {
        wide: Some(Wide {
            picture: picture("wide", 1600, 800),
            paper: 0x0010_0c14,
            video: None,
        }),
        tint: Some(0x00af_b8be),
        ..page()
    };
    for (width, height, dark, page, name) in [
        (1440, 1100, true, page(), "artist-page-pinned"),
        (1440, 1100, false, page(), "artist-page-pinned-light"),
        (920, 900, true, page(), "artist-page-narrow"),
        (2558, 1300, true, page(), "artist-page-large"),
        (1207, 1000, true, plain(), "artist-page-plain"),
        (1440, 1000, true, wide(), "artist-page-picture"),
        (390, 1100, true, page(), "artist-page-phone"),
    ] {
        let mut app = preview_app(services.clone());
        let mut host = Headless::new(width, height, 1.0).expect("GPU headless renderer");
        open_page(&mut app, &mut host, page, dark);
        host.settle(&mut app, 1.5);
        save_preview(&host, width, height, name);
        assert_eq!(app.app.lock().dark, dark, "the choice of the user stays");
        assert!(!host.ctx.wants_repaint(), "{name} rests");
    }
}

#[tokio::test]
#[ignore = "requires a GPU; checks the page using simulated input"]
async fn a_title_unfolds_its_row() {
    use rust_glass::input::Event;
    let mut app = preview_app(services().await);
    let (input, mut messages) = tokio::sync::mpsc::unbounded_channel();
    app.input = input;
    let mut host = Headless::new(1440, 1100, 1.0).expect("GPU headless renderer");
    open_page(&mut app, &mut host, page(), true);
    host.settle(&mut app, 1.0);
    let mut click = |app: &mut GlassApp, at: Vec2| {
        while messages.try_recv().is_ok() {}
        for event in [
            Event::PointerMoved(at),
            Event::PointerDown,
            Event::PointerUp,
        ] {
            host.step(app, 1.0 / 60.0, &[event]);
        }
        std::iter::from_fn(|| messages.try_recv().ok()).collect::<Vec<_>>()
    };
    let row = |sent: &[Message]| {
        sent.iter().find_map(|message| match message {
            Message::UnfoldArtistRow(name, row) => Some((name.clone(), *row)),
            _ => None,
        })
    };
    let sent = click(&mut app, vec2(262.0, 758.0));
    assert_eq!(row(&sent), Some((NAME.to_string(), 1)), "Albums");
    let sent = click(&mut app, vec2(660.0, 508.0));
    let (name, index) = row(&sent).expect("Top Songs");
    assert_eq!(index, 0);
    // The other songs come under the first ones, beside what is pinned.
    app.app.lock().artists.unfold(name, index);
    let sent = click(&mut app, vec2(720.0, 732.0));
    let song = |message: &Message| matches!(message, Message::PlayTracks { start: 6, .. });
    assert!(sent.iter().any(song), "the seventh song plays");
    let sent = click(&mut app, vec2(320.0, 610.0));
    let album = |message: &Message| matches!(message, Message::OpenAlbum(id) if id == "0");
    assert!(sent.iter().any(album), "the pinned album opens");
    let sent = click(&mut app, vec2(823.0, 271.0));
    let concerts = |message: &Message| matches!(message, Message::OpenLink(url) if url == CONCERTS);
    assert!(sent.iter().any(concerts), "the list of the concerts opens");
    host.settle(&mut app, 0.6);
    save_preview(&host, 1440, 1100, "artist-page-unfolded");
}

/// `AM_PUBLIC_ARTISTS=fr/123,us/456` reads those pages as a visitor of the web
/// player does, to look at them beside the real ones.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a GPU and the network; writes previews under target/ui-previews"]
async fn render_public_artists() {
    use crate::{ARTWORK_DETAIL_SIZE, ARTWORK_THUMBNAIL_SIZE};
    let services = services().await;
    let wanted = std::env::var("AM_PUBLIC_ARTISTS").unwrap_or_else(|_| "us/159260351".into());
    let size = std::env::var("AM_SIZE").unwrap_or_else(|_| "1440x1300".into());
    let (width, height) = size.split_once('x').expect("AM_SIZE");
    let (width, height) = (width.parse().unwrap(), height.parse().unwrap());
    for artist in wanted.split(',') {
        let (storefront, id) = artist.split_once('/').expect("storefront/id");
        let client = am_applemusic::AppleClient::new(am_applemusic::ClientConfig {
            storefront: am_core::Storefront::new(storefront.to_string()),
            ..Default::default()
        })
        .expect("client");
        let hour = std::time::Duration::from_secs(3600);
        client.ensure_token(hour).await.expect("public token");
        let start = std::time::Instant::now();
        let page = client.artist_page(id).await.expect("artist");
        println!("{}: {:?}", page.name, start.elapsed());

        let mut app = preview_app(services.clone());
        let (input, mut messages) = tokio::sync::mpsc::unbounded_channel();
        app.input = input;
        let mut host = Headless::new(width, height, 1.0).expect("GPU headless renderer");
        open_page(&mut app, &mut host, page, true);
        for _ in 0..4 {
            host.settle(&mut app, 0.6);
            let mut urls = Vec::new();
            while let Ok(message) = messages.try_recv() {
                match message {
                    Message::LoadArtwork(art) => urls.push(art.sized(ARTWORK_DETAIL_SIZE)),
                    Message::PrefetchArtworks(all) => {
                        urls.extend(all.iter().map(|art| art.sized(ARTWORK_THUMBNAIL_SIZE)))
                    }
                    Message::LoadCardMotion(key, width, slot) => {
                        *slot.lock() = client.cover_motion(&key, width).await.ok().flatten();
                    }
                    _ => {}
                }
            }
            for url in urls.into_iter().filter(|url| url.starts_with("https://")) {
                let Ok(answer) = reqwest::get(&url).await else {
                    continue;
                };
                let bytes = answer.bytes().await.expect("picture");
                if let Some(art) = crate::glass::decode_artwork(url, &bytes) {
                    app.pending_artwork.lock().ready.push(art);
                }
            }
        }
        host.settle(&mut app, 1.5);
        save_preview(&host, width, height, &format!("artist-real-{id}-{width}"));
    }
}

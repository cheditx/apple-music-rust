use serde_json::{json, Value};

use super::*;

fn album(name: &str) -> Value {
    json!({ "id": "1", "type": "albums", "attributes": {
        "name": name, "releaseDate": "2026-09-24", "trackCount": 16,
        "contentRating": "explicit" } })
}

fn shelf_of(marker: &str, contents: Value) -> Value {
    json!({
        "id": format!("artists_7_default.marker.{marker}"),
        "attributes": { "title": "A title of Apple" },
        "relationships": { "contents": { "data": contents } },
    })
}

fn page(attributes: Value, beside: Value, shelves: &[Value]) -> ArtistPage {
    let song = json!({ "id": "5", "type": "songs", "attributes": {
        "name": "Song", "artistName": "Name", "albumName": "One",
        "durationInMillis": 1000, "releaseDate": "2025-01-02" } });
    let mut canvas = vec![json!({
        "id": "default.marker.shelfgroup.FeaturedContent.TopSongs",
        "relationships": { "children": { "data": [beside, shelf_of("TopSongs", json!([song]))] } },
    })];
    canvas.extend_from_slice(shelves);
    let body = json!({ "data": [{
        "id": "7", "attributes": attributes, "views": { "canvas": { "data": canvas } },
    }] });
    parse(&body).expect("page")
}

#[test]
fn a_page_keeps_the_order_of_apple() {
    let artist = json!({ "id": "9", "type": "artists", "attributes": { "name": "Other" } });
    let concert = json!({ "id": "8", "type": "concerts", "attributes": { "name": "Live" } });
    let page = page(
        json!({
            "name": "Name", "artistBio": "Real <i>pop</i>", "inFavorites": true,
            "artwork": { "url": "https://a/{w}x{h}bb.jpg" },
            "editorialVideo": { "motionArtistSquare1x1": { "video": "https://v/a.m3u8" } },
        }),
        shelf_of("LatestReleaseFallback", json!([album("One")])),
        &[
            shelf_of("AllUpcomingConcerts", json!([concert])),
            shelf_of("ArtistSingles", json!([])),
            shelf_of("SimilarArtists", json!([artist])),
            shelf_of("Albums", json!([album("One"), concert])),
        ],
    );
    assert_eq!(page.bio.as_deref(), Some("Real pop"));
    let titles: Vec<&str> = page.shelves.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Similar Artists", "Albums"]);
    assert_eq!(page.shelves[1].cards.len(), 1);
    assert!(page.shelves[1].cards[0].explicit);
    assert_eq!((page.id.as_str(), page.favourite), ("7", Some(true)));
    assert_eq!(
        (page.top.len(), &page.top_years[..]),
        (1, &["2025".to_string()][..])
    );
    assert!(page.animated);
    // Never the wide shape: Apple answers with a square all the same.
    let portrait = page.portrait.expect("portrait");
    assert_eq!(portrait.sized(600), "https://a/600x600cc.jpg");
    let featured = page.featured.expect("featured");
    assert_eq!(featured.heading, Heading::Latest);
    assert_eq!(featured.date, "2026-09-24");
    assert_eq!(featured.tracks, Some(16));
    assert_eq!(featured.card.link, CardLink::Album("1".into()));
    assert!(page.logo.is_none() && page.wide.is_none() && page.tint.is_none());
}

#[test]
fn a_page_has_what_the_artist_chose() {
    let picture = |name: &str| {
        json!({ "url": format!("https://a/{name}.png/{{w}}x{{h}}bb.jpg"),
            "width": 4800, "height": 1200, "bgColor": "0a0b0c" })
    };
    let playlist = json!({ "id": "pl.1", "type": "playlists", "attributes": {
        "name": "Mix", "curatorName": "Name" } });
    let page = page(
        json!({
            "name": "Name", "keyColor": "afb8be",
            "editorialArtwork": {
                "musicContentColorLogoTrimmed": picture("logo"),
                "centeredFullscreenBackground": picture("wide"),
            },
            "editorialVideo": { "motionArtistWide16x9": { "video": "https://v/w.m3u8" } },
        }),
        shelf_of("ArtistPinned", json!([playlist])),
        &[],
    );
    // Only a PNG keeps the ground of the logo clear.
    let logo = page.logo.expect("logo");
    assert_eq!(logo.sized(256), "https://a/logo.png/800x200bb.png");
    assert_eq!((logo.width, logo.height), (Some(800), Some(200)));
    let wide = page.wide.expect("wide");
    assert_eq!(wide.picture.sized(256), "https://a/wide.png/2400x600bb.jpg");
    assert_eq!(wide.paper, 0x000a_0b0c);
    assert_eq!(wide.video.as_deref(), Some("https://v/w.m3u8"));
    assert_eq!(page.tint, Some(0x00af_b8be));
    let pinned = page.featured.expect("pinned");
    assert_eq!(pinned.heading, Heading::Pinned);
    assert_eq!(pinned.card.link, CardLink::Playlist("pl.1".into()));
    assert_eq!(
        (pinned.card.subtitle.as_str(), pinned.tracks),
        ("Name", None)
    );
}

#[test]
fn a_portrait_may_be_cut_wide() {
    let hero = |crops: Value| {
        json!({ "name": "Name", "artwork": { "url": "https://a/p.png/{w}x{h}bb.jpg" },
            "hero": [{ "content": [{ "artwork": {
                "url": "https://a/p.png/{w}x{h}bb.jpg", "bgColor": "98b8be",
                "width": 1000, "height": 1000, "recommendedCropCodes": crops,
            } }] }] })
    };
    let beside = || shelf_of("ArtistPinned", json!([]));
    let round = page(hero(json!(["va", "vb"])), beside(), &[]);
    assert!(round.wide.is_none() && round.featured.is_none());
    let wide = page(hero(json!(["va", "vf"])), beside(), &[])
        .wide
        .expect("wide");
    assert_eq!(wide.picture.sized(256), "https://a/p.png/2400x1350vf.jpg");
    assert_eq!(wide.paper, 0x0098_b8be);
}

#[test]
fn another_choice_of_apple_keeps_its_title() {
    let beside = shelf_of("EditorialPick", json!([album("One")]));
    let page = page(json!({ "name": "Name" }), beside, &[]);
    let heading = page.featured.expect("featured").heading;
    assert_eq!(heading, Heading::Other("A title of Apple".into()));
}

#[test]
fn the_concerts_are_announced_only_when_there_are_some() {
    let concerts = |contents: Value| {
        let shelf = json!({
            "attributes": {
                "kind": "ALL_UPCOMING_CONCERTS",
                "seeMoreUrl": "https://music.apple.com/us/concerts/artist/7",
            },
            "relationships": { "contents": { "data": contents } },
        });
        let beside = shelf_of("ArtistPinned", json!([]));
        page(json!({ "name": "Name" }), beside, &[shelf]).concerts
    };
    assert_eq!(concerts(json!([])), None);
    let some = concerts(json!([{ "id": "ce.1", "type": "concerts" }]));
    assert_eq!(
        some.as_deref(),
        Some("https://music.apple.com/us/concerts/artist/7")
    );
}

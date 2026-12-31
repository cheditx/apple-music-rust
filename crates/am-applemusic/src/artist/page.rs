//! Reads the page Apple lays out for an artist: its header, the release beside
//! the top songs, and the shelves.

use am_core::Artwork;
use serde_json::Value;

use super::{ArtistCard, ArtistPage, ArtistShelf, CardLink, CardShape, Featured, Heading, Wide};
use crate::model::{ResourceList, SongResource};

/// The shelves the app can draw, by the end of their id. Apple titles them in
/// the language of the catalog, which may not be the one of the interface.
const SHELVES: [(&str, &str, CardShape); 11] = [
    ("Essentials", "Essential Albums", CardShape::Noted),
    ("Albums", "Albums", CardShape::Cover),
    ("ArtistSingles", "Singles & EPs", CardShape::Cover),
    ("MusicVideos", "Music Videos", CardShape::Video),
    ("ArtistPlaylists", "Artist Playlists", CardShape::Cover),
    ("LiveAlbums", "Live Albums", CardShape::Cover),
    ("CompilationAlbums", "Compilations", CardShape::Cover),
    ("AppearsOn", "Appears On", CardShape::Cover),
    ("MoreToHear", "More To Hear", CardShape::Cover),
    ("MoreToSee", "More To See", CardShape::Video),
    ("SimilarArtists", "Similar Artists", CardShape::Circle),
];
/// Widest logo, in pixels: three times the room it is given.
const LOGO: u32 = 800;
/// Widest picture of the header, in pixels.
const WIDE: u32 = 2400;
/// Stands for the shelf of what is beside the top songs.
const FEATURED: &str = "FeaturedContent";
/// How Apple marks a portrait that can also be cut wide.
const WIDE_CROP: &str = "vf";

fn text<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn list<'a>(value: &'a Value, pointer: &str) -> &'a [Value] {
    let list = value.pointer(pointer).and_then(Value::as_array);
    list.map_or(&[], Vec::as_slice)
}

fn color(value: Option<&str>) -> Option<u32> {
    u32::from_str_radix(value?, 16).ok()
}

/// An image of exactly `width` by `height`, cut around the center.
fn cut(url: &str, width: u32, height: u32) -> Artwork {
    Artwork {
        url_template: url
            .replace("{w}x{h}bb", &format!("{width}x{height}cc"))
            .replace("{w}", &width.to_string())
            .replace("{h}", &height.to_string())
            .replace("{c}", "cc")
            .replace("{f}", "jpg"),
        width: Some(width),
        height: Some(height),
    }
}

/// The whole of `image`, at most `most` pixels wide.
fn whole(image: &Value, most: u32, format: &str) -> Option<Artwork> {
    let side = |name: &str| image.get(name)?.as_u64().filter(|side| *side > 0);
    let (width, height) = (side("width")?, side("height")?);
    let wide = most.min(u32::try_from(width).ok()?);
    let tall = u32::try_from(height * u64::from(wide) / width).ok()?.max(1);
    let url = text(image, "/url")?;
    let address = url.rsplit_once('.').map_or(url, |(address, _)| address);
    Some(Artwork {
        url_template: format!("{address}.{format}")
            .replace("{w}", &wide.to_string())
            .replace("{h}", &tall.to_string())
            .replace("{c}", "bb"),
        width: Some(wide),
        height: Some(tall),
    })
}

/// The picture over the whole width of the header, and its animation.
fn wide(artist: &Value) -> Option<Wide> {
    let video = [
        "motionArtistFullscreen16x9",
        "motionArtistWide16x9",
        "motionArtistSingular16x9",
    ]
    .iter()
    .find_map(|name| artist.pointer(&format!("/attributes/editorialVideo/{name}")));
    let made = artist
        .pointer("/attributes/editorialArtwork/centeredFullscreenBackground")
        .or_else(|| video?.get("previewFrame"));
    let (still, picture) = if let Some(made) = made {
        (made, whole(made, WIDE, "jpg")?)
    } else {
        let portrait = artist.pointer("/attributes/hero/0/content/0/artwork")?;
        let crops = list(portrait, "/recommendedCropCodes");
        crops.iter().find(|crop| *crop == WIDE_CROP)?;
        let url = text(portrait, "/url")?.replace("bb.", &format!("{WIDE_CROP}."));
        (portrait, cut(&url, WIDE, WIDE * 9 / 16))
    };
    Some(Wide {
        picture,
        paper: color(text(still, "/bgColor")).unwrap_or_default(),
        video: video
            .and_then(|video| text(video, "/video"))
            .map(str::to_string),
    })
}

fn card(resource: &Value, shape: CardShape, shelf: &str) -> Option<ArtistCard> {
    let id = text(resource, "/id")?.to_string();
    let title = text(resource, "/attributes/name")?.to_string();
    let link = match text(resource, "/type")? {
        "albums" => CardLink::Album(id),
        "playlists" => CardLink::Playlist(id),
        "stations" => CardLink::Station(id),
        "artists" => CardLink::Artist {
            id,
            name: title.clone(),
        },
        "music-videos" | "music-movies" => {
            CardLink::Web(text(resource, "/attributes/url")?.to_string())
        }
        _ => return None,
    };
    let year = || text(resource, "/attributes/releaseDate").and_then(|date| date.get(..4));
    let notes = || text(resource, "/attributes/editorialNotes/short");
    let subtitle = match link {
        CardLink::Playlist(_) if shelf == FEATURED => {
            notes().or_else(|| text(resource, "/attributes/curatorName"))
        }
        CardLink::Playlist(_) => text(resource, "/attributes/curatorName"),
        CardLink::Artist { .. } | CardLink::Station(_) => None,
        _ if shelf == "AppearsOn" => text(resource, "/attributes/artistName"),
        _ if shape == CardShape::Noted => notes().or_else(year),
        _ => year(),
    };
    let artwork = text(resource, "/attributes/artwork/url").map(|url| match shape {
        CardShape::Video => cut(url, 640, 360),
        _ => Artwork {
            url_template: url.replace("{c}", "cc").replace("{f}", "jpg"),
            width: None,
            height: None,
        },
    });
    Some(ArtistCard {
        title,
        subtitle: plain(subtitle.unwrap_or_default()),
        artwork,
        explicit: text(resource, "/attributes/contentRating") == Some("explicit"),
        link,
    })
}

/// The notes of Apple carry a few HTML tags.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
}

/// What Apple calls a shelf, whatever the language: `Albums` in
/// `artists_1_default.marker.Albums`.
fn marker(shelf: &Value) -> &str {
    let id = text(shelf, "/id").unwrap_or_default();
    id.rsplit('.').next().unwrap_or_default()
}

fn contents(shelf: &Value) -> &[Value] {
    list(shelf, "/relationships/contents/data")
}

fn featured(shelf: &Value) -> Option<Featured> {
    let release = contents(shelf).first()?;
    let heading = match marker(shelf) {
        "ArtistPinned" => Heading::Pinned,
        "LatestReleaseFallback" => Heading::Latest,
        _ => Heading::Other(text(shelf, "/attributes/title")?.to_string()),
    };
    Some(Featured {
        heading,
        card: card(release, CardShape::Cover, FEATURED)?,
        date: text(release, "/attributes/releaseDate")
            .unwrap_or_default()
            .to_string(),
        tracks: release
            .pointer("/attributes/trackCount")
            .and_then(Value::as_u64),
    })
}

fn shelf(shelf: &Value) -> Option<ArtistShelf> {
    let marker = marker(shelf);
    let &(_, title, shape) = SHELVES.iter().find(|(name, ..)| *name == marker)?;
    let cards: Vec<ArtistCard> = contents(shelf)
        .iter()
        .filter_map(|resource| card(resource, shape, marker))
        .collect();
    (!cards.is_empty()).then(|| ArtistShelf {
        title: title.to_string(),
        shape,
        cards,
    })
}

pub(super) fn parse(body: &Value) -> Option<ArtistPage> {
    let artist = body.pointer("/data/0")?;
    let attribute = |name: &str| text(artist, &format!("/attributes/{name}")).map(plain);
    let portrait = text(artist, "/attributes/artwork/url").map(|url| Artwork {
        url_template: url
            .replace("{w}x{h}bb", "{w}x{h}cc")
            .replace("{c}", "cc")
            .replace("{f}", "jpg"),
        width: None,
        height: None,
    });
    let animated = artist
        .pointer("/attributes/editorialVideo")
        .and_then(crate::motion::square_of)
        .is_some();
    let logo = artist
        .pointer("/attributes/editorialArtwork/musicContentColorLogoTrimmed")
        .and_then(|logo| whole(logo, LOGO, "png"));

    let canvas = list(artist, "/views/canvas/data");
    // The top songs and the release beside them are in a group of their own.
    let (songs, beside): (Vec<&Value>, Vec<&Value>) = canvas
        .iter()
        .flat_map(|group| list(group, "/relationships/children/data"))
        .partition(|shelf| marker(shelf) == "TopSongs");
    let songs = songs.first().map_or(&[][..], |shelf| contents(shelf));
    let songs: ResourceList<SongResource> =
        serde_json::from_value(serde_json::json!({ "data": songs }))
            .map_err(|error| tracing::warn!(%error, "top songs unreadable"))
            .ok()?;

    Some(ArtistPage {
        id: text(artist, "/id").unwrap_or_default().to_string(),
        name: attribute("name")?,
        portrait,
        animated,
        logo,
        wide: wide(artist),
        tint: color(text(artist, "/attributes/keyColor")),
        favourite: artist
            .pointer("/attributes/inFavorites")
            .and_then(Value::as_bool),
        url: text(artist, "/attributes/url").map(str::to_string),
        concerts: canvas
            .iter()
            .find(|shelf| text(shelf, "/attributes/kind") == Some("ALL_UPCOMING_CONCERTS"))
            .filter(|shelf| !contents(shelf).is_empty())
            .and_then(|shelf| text(shelf, "/attributes/seeMoreUrl"))
            .map(str::to_string),
        bio: attribute("artistBio"),
        born: attribute("bornOrFormed"),
        origin: attribute("origin"),
        genre: text(artist, "/attributes/genreNames/0").map(str::to_string),
        featured: beside.into_iter().find_map(featured),
        top_years: songs
            .data
            .iter()
            .map(|song| {
                let date = song.attributes.release_date.as_deref();
                date.and_then(|date| date.get(..4))
                    .unwrap_or_default()
                    .to_string()
            })
            .collect(),
        top: songs.data.iter().map(SongResource::to_track).collect(),
        shelves: canvas.iter().filter_map(shelf).collect(),
    })
}

#[cfg(test)]
mod tests;

//! The artist page of the web player.

use am_core::{Artwork, Track};
use reqwest::Method;
use serde_json::Value;

use crate::{AppleClient, Result};

mod page;

/// The web player asks for the page as Apple lays it out, with only what the
/// app shows of each card.
const QUERY: [(&str, &str); 10] = [
    ("views", "canvas"),
    ("platform", "web"),
    ("include[canvas-shelves]", "contents,children"),
    ("include[songs]", "albums"),
    ("limit[canvas-shelves-collection:contents]", "25"),
    (
        "limit[canvas-shelves-collection:contents{displayStyle}]",
        "artist-featured-track-lockup:24",
    ),
    ("omit[resource]", "autos"),
    (
        "fields[albums]",
        "name,artistName,artwork,contentRating,editorialNotes,releaseDate,trackCount,url",
    ),
    (
        "fields[playlists]",
        "name,artwork,curatorName,editorialNotes",
    ),
    (
        "fields[music-videos]",
        "name,artwork,contentRating,releaseDate,url",
    ),
];
const EXTEND: &str = "artistBio,bornOrFormed,editorialArtwork,editorialVideo,hero,keyColor,origin";

#[derive(Debug, Clone, Default)]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    /// The square portrait behind the name.
    pub portrait: Option<Artwork>,
    /// Apple has an animation of the portrait.
    pub animated: bool,
    /// The name as the artist draws it, on a clear ground.
    pub logo: Option<Artwork>,
    /// For the artists with a picture as wide as a large window.
    pub wide: Option<Wide>,
    /// Color the artist chose for the play button, as `0xRRGGBB`.
    pub tint: Option<u32>,
    /// Whether it is among the favourites, if there is an account to tell.
    pub favourite: Option<bool>,
    /// Its page on the web, to share.
    pub url: Option<String>,
    /// Where Apple lists the concerts to come, for those who have some.
    pub concerts: Option<String>,
    pub bio: Option<String>,
    pub born: Option<String>,
    pub origin: Option<String>,
    pub genre: Option<String>,
    /// The release shown beside the top songs.
    pub featured: Option<Featured>,
    pub top: Vec<Track>,
    /// Release year of each top song.
    pub top_years: Vec<String>,
    pub shelves: Vec<ArtistShelf>,
}

#[derive(Debug, Clone)]
pub struct Wide {
    pub picture: Artwork,
    /// Color the picture ends in, as `0xRRGGBB`.
    pub paper: u32,
    /// The HLS playlist of its animation.
    pub video: Option<String>,
}

/// Why a release is beside the top songs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heading {
    /// The artist put it there.
    Pinned,
    Latest,
    /// Apple did, with a title in the language of the catalog.
    Other(String),
}

#[derive(Debug, Clone)]
pub struct Featured {
    pub heading: Heading,
    pub card: ArtistCard,
    /// As Apple writes it, `2026-09-24`.
    pub date: String,
    pub tracks: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardShape {
    Cover,
    /// A larger cover, with what Apple says of it.
    Noted,
    /// 16:9.
    Video,
    Circle,
}

#[derive(Debug, Clone)]
pub struct ArtistShelf {
    pub title: String,
    pub shape: CardShape,
    pub cards: Vec<ArtistCard>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardLink {
    Album(String),
    Playlist(String),
    Station(String),
    Artist {
        id: String,
        name: String,
    },
    /// Music videos open in the browser.
    Web(String),
}

#[derive(Debug, Clone)]
pub struct ArtistCard {
    pub title: String,
    pub subtitle: String,
    pub artwork: Option<Artwork>,
    pub explicit: bool,
    pub link: CardLink,
}

impl AppleClient {
    pub async fn artist_page(&self, id: &str) -> Result<ArtistPage> {
        let path = format!("/v1/catalog/{}/artists/{id}", self.config().storefront.0);
        let query = |extend: &str| {
            let mut query: Vec<_> = QUERY.map(|(name, value)| (name, value.to_string())).into();
            query.push(("extend", extend.to_string()));
            query.push(("l", self.language()));
            query
        };
        // Only an account has favourites. Without one, or when Apple does not
        // take it, the page is the public one.
        let own = query(&format!("{EXTEND},inFavorites"));
        let own = self.request(Method::GET, &path, &own, true, None).await;
        let body: Value = match own {
            Ok(body) => body,
            Err(_) => {
                self.request(Method::GET, &path, &query(EXTEND), false, None)
                    .await?
            }
        };
        page::parse(&body).ok_or_else(|| crate::AppleError::NoRendition(id.to_string()))
    }

    /// Puts an artist among the favourites of the account, or takes it out.
    pub async fn set_favourite_artist(&self, id: &str, favourite: bool) -> Result<()> {
        let method = if favourite {
            Method::POST
        } else {
            Method::DELETE
        };
        let query = [("ids[artists]", id.to_string())];
        self.request::<Value>(method, "/v1/me/favorites", &query, true, None)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod live {
    use crate::{AppleClient, ClientConfig, SessionStore};

    /// Reads the live page of `AM_ARTIST` with the saved session.
    #[tokio::test]
    #[ignore = "needs a signed-in account and the network"]
    async fn read_live_artist() {
        let session = std::env::var("AM_SESSION").expect("AM_SESSION");
        let id = std::env::var("AM_ARTIST").unwrap_or_else(|_| "159260351".into());
        let session = SessionStore::new(session).load().expect("session");
        let client = AppleClient::new(ClientConfig {
            storefront: am_core::Storefront::new(session.storefront.clone().expect("storefront")),
            language: "it".to_string(),
            ..Default::default()
        })
        .expect("client");
        client.set_credentials(session.credentials());
        client
            .ensure_token(std::time::Duration::from_secs(600))
            .await
            .expect("token");
        let page = client.artist_page(&id).await.expect("artist");
        println!("{}: {} songs", page.name, page.top.len());
        println!("animated {}, favourite {:?}", page.animated, page.favourite);
        println!("logo {:?}, wide {:?}", page.logo, page.wide);
        if page.animated {
            let key = format!("artists/{id}");
            let video = client.cover_motion(&key, 480).await.expect("motion");
            println!("video: {} byte", video.map_or(0, |video| video.len()));
        }
        if let Some(featured) = &page.featured {
            println!("{:?}: {}", featured.heading, featured.card.title);
        }
        for shelf in &page.shelves {
            println!("{}: {}", shelf.title, shelf.cards.len());
        }
    }
}

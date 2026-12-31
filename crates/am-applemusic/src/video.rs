//! The videos of songs and albums, and the pages of Apple's editors.

use reqwest::Method;
use serde_json::Value;

use crate::browse::card;
use crate::home::{self, HomeItem};
use crate::link::Room;
use crate::search::{self, Item};
use crate::{AppleClient, Result};

/// The shelves under the songs of an album of the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbumShelf {
    OtherVersions,
    Videos,
    MoreByArtist,
    FeaturedOn,
    AlsoLike,
}

/// The name Apple gives each shelf, in the order of the web player.
const ALBUM_SHELVES: [(AlbumShelf, &str); 5] = [
    (AlbumShelf::OtherVersions, "other-versions"),
    (AlbumShelf::Videos, "related-videos"),
    (AlbumShelf::MoreByArtist, "more-by-artist"),
    (AlbumShelf::FeaturedOn, "appears-on"),
    (AlbumShelf::AlsoLike, "you-might-also-like"),
];

#[derive(Debug, Clone, Default)]
pub struct AlbumShelves {
    /// Who the album is credited to.
    pub artist: String,
    /// Without the empty ones.
    pub shelves: Vec<(AlbumShelf, Vec<HomeItem>)>,
}

impl AppleClient {
    async fn catalog_json(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let path = format!("/v1/catalog/{}/{path}", self.config().storefront.0);
        let mut query: Vec<(&str, String)> =
            query.iter().map(|(k, v)| (*k, v.to_string())).collect();
        query.push(("l", self.language()));
        self.request(Method::GET, &path, &query, false, None).await
    }

    /// The videos Apple ties to a song. Often none, even when there is one.
    pub async fn song_videos(&self, id: &str) -> Result<Vec<HomeItem>> {
        let query = [("include", "music-videos")];
        let body = self.catalog_json(&format!("songs/{id}"), &query).await?;
        Ok(videos(&body["data"][0]["relationships"]["music-videos"]))
    }

    pub async fn album_shelves(&self, id: &str) -> Result<AlbumShelves> {
        let views = ALBUM_SHELVES.map(|(_, view)| view).join(",");
        let query = [("views", views.as_str())];
        let body = self.catalog_json(&format!("albums/{id}"), &query).await?;
        Ok(shelves_of(&body["data"][0]))
    }

    pub async fn search_videos(&self, term: &str) -> Result<Vec<HomeItem>> {
        let query = [("term", term), ("types", "music-videos"), ("limit", "15")];
        let body = self.catalog_json("search", &query).await?;
        Ok(videos(&body["results"]["music-videos"]))
    }

    /// The name of a page of Apple's editors and everything on it.
    pub async fn room(&self, room: &Room) -> Result<(String, Vec<Item>)> {
        let body = match room {
            Room::Curator(id) => {
                let query = [("include", "playlists")];
                let path = format!("apple-curators/{id}");
                self.catalog_json(&path, &query).await?
            }
            Room::Collection(id) => {
                let path = format!("/v1/editorial/{}/rooms/{id}", self.config().storefront.0);
                let query = [
                    ("platform", "web".to_string()),
                    ("include", "contents".to_string()),
                    ("l", self.language()),
                ];
                self.request(Method::GET, &path, &query, false, None)
                    .await?
            }
            Room::Grouping(id) => self.grouping_by_id(id).await?,
        };
        let page = &body["data"][0];
        let name = ["title", "name"]
            .iter()
            .find_map(|key| page["attributes"][key].as_str());
        let mut found = Vec::new();
        collect(&page["relationships"], &mut found);
        Ok((name.unwrap_or("Apple Music").to_string(), found))
    }
}

fn shelves_of(album: &Value) -> AlbumShelves {
    let read = |(shelf, view): (AlbumShelf, &str)| {
        let list = &album["views"][view];
        let items = match shelf {
            AlbumShelf::Videos => videos(list),
            _ => {
                let list = list["data"].as_array();
                list.into_iter().flatten().filter_map(home::item).collect()
            }
        };
        (!items.is_empty()).then_some((shelf, items))
    };
    AlbumShelves {
        artist: album["attributes"]["artistName"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        shelves: ALBUM_SHELVES.into_iter().filter_map(read).collect(),
    }
}

fn videos(list: &Value) -> Vec<HomeItem> {
    let list = list["data"].as_array();
    list.into_iter().flatten().filter_map(card).collect()
}

/// What can be opened, wherever it is on the page, each thing once.
fn collect(value: &Value, found: &mut Vec<Item>) {
    match value {
        Value::Array(list) => list.iter().for_each(|value| collect(value, found)),
        Value::Object(fields) => {
            let item = search::item(value).filter(|item| !item.title.is_empty());
            match item {
                Some(item) => {
                    if !found.iter().any(|known| known.id == item.id) {
                        found.push(item);
                    }
                }
                None => fields.values().for_each(|value| collect(value, found)),
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_album_has_only_the_shelves_with_something_to_open() {
        let card = |id: &str, kind: &str| {
            json!({"id": id, "type": kind, "attributes": {
                "name": "N", "url": format!("https://music.apple.com/it/music-video/n/{id}")}})
        };
        let album = json!({"attributes": {"artistName": "Aurora"}, "views": {
            "you-might-also-like": {"data": [card("1", "albums")]},
            "appears-on": {"data": [card("pl.2", "playlists")]},
            "more-by-artist": {"data": [card("3", "albums"), card("4", "albums")]},
            "related-videos": {"data": [card("5", "music-videos")]},
            "other-versions": {"data": []}}});
        let read = shelves_of(&album);
        assert_eq!(read.artist, "Aurora");
        let counts: Vec<_> = read.shelves.iter().map(|(s, i)| (*s, i.len())).collect();
        assert_eq!(
            counts,
            [
                (AlbumShelf::Videos, 1),
                (AlbumShelf::MoreByArtist, 2),
                (AlbumShelf::FeaturedOn, 1),
                (AlbumShelf::AlsoLike, 1),
            ]
        );
        assert!(shelves_of(&json!({})).shelves.is_empty());
    }

    #[test]
    fn a_page_gives_each_thing_once() {
        let album = json!({"id": "1", "type": "albums", "attributes": {"name": "A"}});
        let page = json!({"tabs": {"data": [{"type": "editorial-elements", "id": "9",
            "relationships": {"contents": {"data": [album, album,
                {"id": "2", "type": "playlists", "attributes": {"name": "P"}}]}}}]}});
        let mut found = Vec::new();
        collect(&page, &mut found);
        let ids: Vec<&str> = found.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["1", "2"]);
    }

    #[tokio::test]
    #[ignore = "needs a signed-in account and the network"]
    async fn reads_live_videos_and_rooms() {
        let session = std::env::var("AM_SESSION").expect("AM_SESSION");
        let session = crate::SessionStore::new(session).load().expect("session");
        let client = AppleClient::new(crate::ClientConfig {
            storefront: am_core::Storefront::new(session.storefront.clone().expect("storefront")),
            ..Default::default()
        })
        .expect("client");
        client.set_credentials(session.credentials());
        client.sign_in().await.expect("sign in");
        let (song, album, found) = tokio::join!(
            client.song_videos("1440887515"),
            client.album_shelves("1440887343"),
            client.search_videos("Laugh Now Cry Later Drake")
        );
        let shelves = album.expect("shelves").shelves;
        let videos = shelves.into_iter().find(|(s, _)| *s == AlbumShelf::Videos);
        let album = videos.expect("videos of the album").1;
        for list in [song.expect("videos"), album, found.expect("videos")] {
            println!("{:?}", list.iter().map(|v| &v.title).collect::<Vec<_>>());
            assert!(!list.is_empty());
            assert!(list.iter().all(|video| matches!(
                crate::link::AppleLink::parse(&video.id),
                Some(crate::link::AppleLink::Video(_))
            )));
        }
        for room in [
            Room::Collection("6456176471".into()),
            Room::Grouping("188749".into()),
            Room::Curator("1526866702".into()),
        ] {
            let (name, items) = client.room(&room).await.expect("room");
            println!("{room:?} {name} {}", items.len());
            assert!(!items.is_empty());
        }
    }
}

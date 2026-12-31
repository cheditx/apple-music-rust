//! The albums most played at the moment, from the chart Apple publishes for
//! everyone: no account is needed. The welcome shows the app with their covers.

use std::time::Duration;

use am_core::Artwork;
use serde::Deserialize;

use crate::{App, Message, Task};

const CHARTS: &str = "https://rss.marketingtools.apple.com/api/v2";
const WAIT: Duration = Duration::from_secs(10);
/// The end of the address of a cover, which holds its size.
const SIZE: &str = "100x100bb.jpg";

#[derive(Debug, Clone)]
pub enum TopAlbumsMessage {
    /// They are about to show.
    Wanted,
    /// Empty when the chart could not be read.
    Answered(Vec<TopAlbum>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopAlbum {
    pub title: String,
    pub artist: String,
    pub artwork: Artwork,
}

#[derive(Default)]
pub(crate) struct TopAlbums {
    asked: bool,
    pub(crate) list: Vec<TopAlbum>,
}

#[derive(Deserialize)]
struct Chart {
    feed: Feed,
}

#[derive(Deserialize)]
struct Feed {
    results: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    artist_name: String,
    artwork_url100: Option<String>,
}

impl Chart {
    /// Its albums, but those without a cover.
    fn albums(self) -> Vec<TopAlbum> {
        let album = |entry: Entry| {
            let address = entry.artwork_url100?;
            let artwork = Artwork {
                url_template: format!("{}{{w}}x{{h}}bb.jpg", address.strip_suffix(SIZE)?),
                width: None,
                height: None,
            };
            Some(TopAlbum {
                title: entry.name,
                artist: entry.artist_name,
                artwork,
            })
        };
        self.feed.results.into_iter().filter_map(album).collect()
    }
}

async fn ask(client: reqwest::Client, country: String) -> reqwest::Result<Vec<TopAlbum>> {
    let address = format!("{CHARTS}/{country}/music/most-played/10/albums.json");
    let answer = client.get(address).timeout(WAIT).send().await?;
    let chart: Chart = answer.error_for_status()?.json().await?;
    Ok(chart.albums())
}

impl App {
    pub(crate) fn update_top_albums(&mut self, message: TopAlbumsMessage) -> Task<Message> {
        match message {
            TopAlbumsMessage::Wanted if self.top_albums.asked => Task::none(),
            TopAlbumsMessage::Wanted => {
                self.top_albums.asked = true;
                let country = self.config().apple_music.storefront;
                let country = country.unwrap_or_else(|| "us".into());
                let chart = ask(self.services.artwork_http.clone(), country);
                let albums = async move {
                    chart.await.unwrap_or_else(|error| {
                        tracing::debug!("no chart for the welcome: {error}");
                        Vec::new()
                    })
                };
                Task::perform(albums, |albums| {
                    Message::TopAlbums(TopAlbumsMessage::Answered(albums))
                })
            }
            TopAlbumsMessage::Answered(albums) => {
                // Without an answer, they are asked for again when next wanted.
                self.top_albums.asked = !albums.is_empty();
                let covers = albums.iter().map(|album| album.artwork.clone()).collect();
                self.top_albums.list = albums;
                self.prefetch_artworks(covers)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::preview_tests::services;

    #[tokio::test]
    async fn the_chart_is_asked_for_until_it_answers() {
        let (mut app, _) = App::new(services().await);
        drop(app.update_top_albums(TopAlbumsMessage::Wanted));
        assert!(app.top_albums.asked);
        drop(app.update_top_albums(TopAlbumsMessage::Answered(Vec::new())));
        assert!(!app.top_albums.asked);
        let album = TopAlbum {
            title: "First".into(),
            artist: "Somebody".into(),
            artwork: Artwork {
                url_template: "https://covers.test/1/{w}x{h}bb.jpg".into(),
                width: None,
                height: None,
            },
        };
        let answer = TopAlbumsMessage::Answered(vec![album.clone()]);
        drop(app.update_top_albums(answer));
        assert!(app.top_albums.asked);
        assert_eq!(app.top_albums.list, [album]);
    }

    #[test]
    fn the_chart_gives_covers_of_any_size() {
        let chart: Chart = serde_json::from_value(serde_json::json!({"feed": {
            "title": "Top Albums",
            "results": [
                {"name": "First", "artistName": "Somebody", "id": "1",
                    "artworkUrl100": "https://covers.test/1/cover.jpg/100x100bb.jpg"},
                {"name": "Without a cover", "artistName": "Somebody", "id": "2"},
            ]
        }}))
        .unwrap();
        let albums = chart.albums();
        assert_eq!(albums.len(), 1);
        assert_eq!(
            (&*albums[0].title, &*albums[0].artist),
            ("First", "Somebody")
        );
        assert_eq!(
            albums[0].artwork.sized(320),
            "https://covers.test/1/cover.jpg/320x320bb.jpg"
        );
    }
}

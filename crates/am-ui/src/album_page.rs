//! What completes the page of an album once its songs are shown: the shelves
//! under them and, for an album of the library, what only the catalog tells.

use am_applemusic::home::{HomeItem, HomeSection};
use am_applemusic::link::AppleLink;
use am_applemusic::video::AlbumShelf;
use am_core::Album;

use crate::lang::{fill, tr};
use crate::{App, Message, Screen, Task};

type Shelves = Vec<(AlbumShelf, HomeSection)>;

#[derive(Default)]
pub struct AlbumPage {
    /// Those of the last album opened, with its id.
    pub(crate) shelves: Option<(String, Shelves)>,
    /// The catalog was asked about the album of the library on screen.
    pub(crate) asking: bool,
    /// How many songs that album has in the catalog.
    songs: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum AlbumPageMsg {
    Shelves {
        album: String,
        shelves: Shelves,
    },
    /// The album of the catalog behind `id`, with the number of its songs.
    Whole {
        id: String,
        found: Option<(Box<Album>, usize)>,
    },
}

/// The album of the catalog behind the open album of the library. Only the link
/// supplied with that album can lead to it.
pub(crate) fn complete_album(app: &App) -> Option<String> {
    let Screen::Album(id) = &app.screen else {
        return None;
    };
    let album = app.detail_album.as_ref()?;
    if !id.starts_with("l.") || album.id.as_str() != id {
        return None;
    }
    match AppleLink::parse(album.about.url.as_deref()?)? {
        AppleLink::Album { id, song: None } => Some(id),
        _ => None,
    }
}

pub(crate) fn section(shelf: AlbumShelf, artist: &str, items: Vec<HomeItem>) -> HomeSection {
    HomeSection {
        title: match shelf {
            AlbumShelf::OtherVersions => tr("Other Versions").into(),
            AlbumShelf::Videos => tr("Music videos").into(),
            AlbumShelf::MoreByArtist => fill("More By {0}", &[&artist]),
            AlbumShelf::FeaturedOn => tr("Featured On").into(),
            AlbumShelf::AlsoLike => tr("You Might Also Like").into(),
        },
        items,
        ..Default::default()
    }
}

impl App {
    pub(crate) fn load_album_shelves(&self, id: &str) -> Task<Message> {
        // Only the catalog knows them.
        if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Task::none();
        }
        let catalog = self.services.catalog.clone_refs();
        let (asked, album) = (id.to_string(), id.to_string());
        Task::perform(
            async move { catalog.album_shelves(&asked).await },
            move |result| {
                let read = result.unwrap_or_else(|error| {
                    tracing::warn!(%error, "shelves of the album unavailable");
                    Default::default()
                });
                let titled = |(shelf, items)| (shelf, section(shelf, &read.artist, items));
                let shelves = read.shelves.into_iter().map(titled).collect();
                Message::AlbumPage(AlbumPageMsg::Shelves { album, shelves })
            },
        )
    }

    /// Asks the catalog for the rights and the size of the album on screen,
    /// which the library doesn't tell.
    pub(crate) fn load_whole_album(&mut self) -> Task<Message> {
        let whole = complete_album(self);
        self.album_page.songs = None;
        self.album_page.asking = whole.is_some();
        let (Some(whole), Some(album)) = (whole, &self.detail_album) else {
            return Task::none();
        };
        let catalog = self.services.catalog.clone_refs();
        let id = album.id.0.clone();
        Task::perform(
            async move { catalog.apple_album(&whole).await },
            move |result| {
                let found = result
                    .map_err(|error| tracing::warn!(%error, "album of the catalog unavailable"))
                    .ok()
                    .map(|(album, tracks)| (Box::new(album), tracks.len()));
                Message::AlbumPage(AlbumPageMsg::Whole { id, found })
            },
        )
    }

    pub(crate) fn update_album_page(&mut self, message: AlbumPageMsg) {
        match message {
            AlbumPageMsg::Shelves { album, shelves } => {
                self.album_page.shelves = Some((album, shelves));
            }
            AlbumPageMsg::Whole { id, found } => {
                let Some(album) = self.detail_album.as_mut().filter(|a| a.id.0 == id) else {
                    return;
                };
                self.album_page.asking = false;
                let Some((whole, songs)) = found else {
                    return;
                };
                self.album_page.songs = Some(songs);
                let about = &mut album.about;
                about.copyright = about.copyright.take().or(whole.about.copyright);
                about.genre = about.genre.take().or(whole.about.genre);
                if about.formats.is_empty() {
                    about.formats = whole.about.formats;
                }
            }
        }
    }

    /// The album of the catalog, when the library has only some of its songs.
    pub(crate) fn rest_of_album(&self) -> Option<String> {
        let part = self.album_page.songs? > self.detail_tracks.len();
        complete_album(self).filter(|_| part && !self.detail_loading)
    }

    pub(crate) fn album_shelves(&self, id: &str) -> &[(AlbumShelf, HomeSection)] {
        match &self.album_page.shelves {
            Some((album, shelves)) if album == id => shelves,
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::preview_tests::{services, track};

    #[tokio::test]
    async fn the_catalog_completes_only_the_album_on_screen() {
        let services = services().await;
        let (mut app, _) = App::new(services.clone());
        let album = |id: &str| Album {
            id: am_core::Id::new(id),
            title: "Tidelines".into(),
            artist: "Studio Aurora".into(),
            artwork: None,
            track_count: None,
            release_date: None,
            best_quality: None,
            about: am_core::AlbumAbout {
                url: Some("https://music.apple.com/it/album/42".into()),
                ..Default::default()
            },
        };
        let mut whole = album("42");
        whole.about.copyright = Some("℗ 2024 Lantern House".into());
        whole.about.url = None;
        let answer = |id: &str, songs| AlbumPageMsg::Whole {
            id: id.into(),
            found: Some((Box::new(whole.clone()), songs)),
        };
        app.screen = Screen::Album("l.saved".into());
        app.detail_album = Some(album("l.saved"));
        app.detail_tracks = std::sync::Arc::new((0..3).map(track).collect());

        // Only an album of the library has something to ask.
        let _ = app.load_whole_album();
        assert!(app.album_page.asking);
        app.update_album_page(answer("l.before", 9));
        assert!(app.album_page.asking, "the answer of an album left behind");
        assert!(app.rest_of_album().is_none());

        app.update_album_page(answer("l.saved", 9));
        assert!(!app.album_page.asking);
        assert_eq!(app.rest_of_album().as_deref(), Some("42"));
        let shown = app.detail_album.as_ref().unwrap();
        assert_eq!(shown.id.0, "l.saved");
        assert!(shown.about.url.is_some());
        assert_eq!(shown.about.copyright, whole.about.copyright);

        app.update_album_page(answer("l.saved", 3));
        assert!(app.rest_of_album().is_none(), "nothing is missing");

        app.screen = Screen::Album("42".into());
        app.detail_album = Some(album("42"));
        let _ = app.load_whole_album();
        assert!(!app.album_page.asking);
        services.engine.shutdown();
    }
}

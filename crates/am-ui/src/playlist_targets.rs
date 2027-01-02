//! The playlists a song can be added to, in the order the menus show them: the last
//! ones changed here, then the others as in the sidebar.

use std::collections::HashSet;

use crate::collection_menu::CollectionMessage;
use crate::playlist_edit::PlaylistEdit;
use crate::track_menu::TrackMenuMessage;
use crate::{local_playlist_id, App, Message};

/// How many of the last playlists changed come first.
const RECENT: usize = 3;

pub(crate) enum Target<'a> {
    /// Kept on this computer.
    Local(&'a am_db::Playlist),
    /// Of the account, which lets its songs be changed.
    Account(&'a am_core::Playlist),
}

impl Target<'_> {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Local(playlist) => &playlist.name,
            Self::Account(playlist) => &playlist.name,
        }
    }
}

/// The playlist whose songs `message` changes, by the id of its page.
fn changed(message: &Message) -> Option<String> {
    match message {
        Message::AddToPlaylist { playlist, .. }
        | Message::AddToPlaylistRandom { playlist, .. }
        | Message::Collection(CollectionMessage::AddToLocal { playlist, .. }) => {
            Some(local_playlist_id(*playlist))
        }
        Message::UploadToCloudThenAdd { playlist, .. } => playlist.clone(),
        Message::TrackMenu(TrackMenuMessage::AddRandomToAccount { playlist, .. })
        | Message::Collection(CollectionMessage::AddToAccount { playlist, .. })
        | Message::PlaylistEdit(
            PlaylistEdit::AddToAccount { playlist, .. }
            | PlaylistEdit::Remove { playlist, .. }
            | PlaylistEdit::Reorder { playlist, .. },
        ) => Some(playlist.clone()),
        _ => None,
    }
}

impl App {
    /// Keeps the last playlists changed, for the next time.
    pub(crate) fn remember_playlist(&self, message: &Message) {
        let Some(id) = changed(message) else {
            return;
        };
        let recent = &mut self.services.config.lock().ui.recent_playlists;
        if recent.first() != Some(&id) {
            recent.retain(|kept| *kept != id);
            recent.insert(0, id);
            recent.truncate(RECENT);
        }
    }

    /// The playlists that `wanted` leaves, and how many of them come first because
    /// they were changed last.
    pub(crate) fn playlist_targets(
        &self,
        wanted: impl Fn(&Target<'_>) -> bool,
    ) -> (Vec<Target<'_>>, usize) {
        let mut all = self.sidebar_targets(crate::theme::golden());
        all.retain(wanted);
        let recent = self.services.config.lock().ui.recent_playlists.clone();
        let place = |target: &Target<'_>| {
            recent
                .iter()
                .position(|id| self.is_target(target, id))
                .unwrap_or(usize::MAX)
        };
        // The sort keeps the order of the sidebar among the others.
        all.sort_by_key(place);
        let first = all.iter().take_while(|t| place(t) != usize::MAX).count();
        (all, first)
    }

    /// A playlist of this computer linked to one of the account has a single row.
    fn is_target(&self, target: &Target<'_>, id: &str) -> bool {
        match target {
            Target::Local(playlist) => local_playlist_id(playlist.id) == id,
            Target::Account(playlist) => {
                playlist.id.0 == id
                    || self
                        .playlist_links
                        .get(&playlist.id.0)
                        .is_some_and(|row| local_playlist_id(*row) == id)
            }
        }
    }

    /// The order of the rows in the sidebar. The look of macOS 27 has what is pinned
    /// above the library, and so before the playlists of this computer.
    fn sidebar_targets(&self, golden: bool) -> Vec<Target<'_>> {
        let mut seen = HashSet::new();
        let mut account = Vec::new();
        let mut take = |playlist| take_once(&mut seen, &mut account, playlist);
        self.pinned().for_each(&mut take);
        let pinned = self.pinned().filter(|p| p.editable).count();
        let by_id: std::collections::HashMap<_, _> = self
            .playlists
            .iter()
            .map(|playlist| (playlist.id.as_str(), playlist))
            .collect();
        let mut filed = Vec::new();
        self.filed_in(None, 0, &mut filed);
        filed
            .iter()
            .filter_map(|id| by_id.get(id).copied())
            .for_each(&mut take);
        self.playlists.iter().for_each(&mut take);

        let local = self.visible_local_playlists().map(Target::Local);
        let others = account.split_off(pinned.min(account.len()));
        let (pins, others) = (
            account.into_iter().map(Target::Account),
            others.into_iter().map(Target::Account),
        );
        if golden {
            pins.chain(local).chain(others).collect()
        } else {
            local.chain(pins).chain(others).collect()
        }
    }

    /// The playlists in the folders of `parent`, from the first folder to the last.
    fn filed_in<'a>(&'a self, parent: Option<&str>, depth: usize, out: &mut Vec<&'a str>) {
        // More than Apple allows: a folder inside itself would never end.
        if depth > 16 {
            return;
        }
        for folder in &self.playlist_folders {
            if folder.parent.as_deref() == parent {
                self.filed_in(Some(&folder.id), depth + 1, out);
                out.extend(folder.playlists.iter().map(String::as_str));
            }
        }
    }
}

fn take_once<'a>(
    seen: &mut HashSet<&'a str>,
    out: &mut Vec<&'a am_core::Playlist>,
    playlist: &'a am_core::Playlist,
) {
    if playlist.editable && seen.insert(playlist.id.as_str()) {
        out.push(playlist);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::preview_tests::services;

    fn account(id: &str, editable: bool) -> am_core::Playlist {
        let text = format!(r#"{{"id":"{id}","name":"{id}","editable":{editable}}}"#);
        serde_json::from_str(&text).unwrap()
    }

    fn local(id: i64, apple_id: Option<&str>) -> am_db::Playlist {
        am_db::Playlist {
            id,
            name: format!("here {id}"),
            description: None,
            apple_id: apple_id.map(Into::into),
            items: vec![],
        }
    }

    fn names(targets: &[Target<'_>]) -> Vec<String> {
        targets.iter().map(|t| t.name().to_string()).collect()
    }

    async fn app() -> App {
        let (mut app, _) = App::new(services().await);
        app.playlists = vec![
            account("p.a", true),
            account("p.apple", false),
            account("p.b", true),
            account("p.c", true),
            account("p.d", true),
        ];
        app.local_playlists = vec![local(1, None), local(2, Some("p.b"))];
        app.pinned_playlists = vec![
            ("p.d".into(), None),
            ("p.apple".into(), None),
            ("p.b".into(), None),
        ];
        app.playlist_folders = vec![am_core::PlaylistFolder {
            id: "f".into(),
            name: "Folder".into(),
            parent: None,
            playlists: vec!["p.c".into(), "p.d".into()],
        }];
        app.refresh_playlist_links();
        app
    }

    #[tokio::test]
    async fn the_menus_follow_the_sidebar() {
        let app = app().await;
        let pins_first = ["p.d", "p.b", "here 1", "p.c", "p.a"];
        assert_eq!(names(&app.sidebar_targets(true)), pins_first);
        let here_first = ["here 1", "p.d", "p.b", "p.c", "p.a"];
        assert_eq!(names(&app.sidebar_targets(false)), here_first);
    }

    #[tokio::test]
    async fn the_last_playlists_changed_come_first() {
        let app = app().await;
        let remove = |playlist: &str| {
            Message::PlaylistEdit(PlaylistEdit::Reorder {
                playlist: playlist.into(),
                from: 0,
                to: 1,
            })
        };
        app.remember_playlist(&Message::Next);
        assert_eq!(app.playlist_targets(|_| true).1, 0);
        app.remember_playlist(&remove("p.c"));
        app.remember_playlist(&remove("p.a"));
        app.remember_playlist(&remove("p.c"));
        let (targets, first) = app.playlist_targets(|_| true);
        assert_eq!(
            (&names(&targets)[..2], first),
            (&["p.c", "p.a"].map(String::from)[..], 2)
        );
        assert_eq!(targets.len(), 5);

        // The page of this computer and the one of the account are the same playlist.
        app.remember_playlist(&remove("db:2"));
        app.remember_playlist(&remove("db:1"));
        let (targets, first) = app.playlist_targets(|_| true);
        assert_eq!(first, RECENT);
        assert_eq!(names(&targets)[..3], ["here 1", "p.b", "p.c"]);

        // One that is gone, or can't take the song, leaves no gap.
        let (targets, first) = app.playlist_targets(|t| matches!(t, Target::Account(_)));
        assert_eq!((names(&targets)[0].as_str(), first), ("p.b", 2));
    }
}

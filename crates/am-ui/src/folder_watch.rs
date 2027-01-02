//! Adds the songs that appear in the music folders while the app is open.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::{App, Message, Task};

/// Between two looks at the folders.
const EVERY: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(crate) struct FolderWatch {
    looked: Option<Instant>,
    looking: bool,
    /// What the folders held at the last look.
    seen: Option<u64>,
}

impl App {
    /// A look at the folders, when one is due.
    pub(crate) fn watch_folders(&mut self) -> Option<Task<Message>> {
        let library = self.services.config.lock().library.clone();
        if !library.watch {
            self.folder_watch.seen = None;
            return None;
        }
        let watch = &mut self.folder_watch;
        let folders: Vec<PathBuf> = self
            .library
            .local_folders
            .iter()
            .map(PathBuf::from)
            .collect();
        let early = watch.looked.is_some_and(|at| at.elapsed() < EVERY);
        if watch.looking || early || folders.is_empty() {
            return None;
        }
        watch.looking = true;
        watch.looked = Some(Instant::now());
        let seen = watch.seen;
        let db = self.db();
        let config = am_local::ScanConfig {
            extensions: library.extensions,
            min_file_bytes: library.min_file_bytes,
            max_depth: 24,
            max_files: 200_000,
        };
        Some(Task::perform(
            async move {
                let (looked, scan) = (folders.clone(), config.clone());
                let now =
                    tokio::task::spawn_blocking(move || am_local::fingerprint(&looked, &scan))
                        .await
                        .ok()?;
                // The first look also catches what came while the app was closed.
                if seen != Some(now) {
                    for folder in folders {
                        // One on a disk that is not connected must not stop the others.
                        if let Err(error) = am_local::scan_changed(&db, &folder, &config).await {
                            tracing::debug!(%error, "music folder not scanned");
                        }
                    }
                }
                Some(now)
            },
            Message::FoldersLooked,
        ))
    }

    pub(crate) fn folders_looked(&mut self, now: Option<u64>) -> Task<Message> {
        self.folder_watch.looking = false;
        if now.is_none() || now == self.folder_watch.seen {
            return Task::none();
        }
        self.folder_watch.seen = now;
        Task::done(Message::RefreshLibrary)
    }
}

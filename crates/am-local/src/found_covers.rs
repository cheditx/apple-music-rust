//! Covers found with the songs: the picture inside the file, or else an image
//! beside it. A small copy of each is kept, shared by the songs that have the same
//! one, so that the files are only read again when they change.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The folder of the copies, inside the data folder.
pub const FOUND_COVERS: &str = "found-covers";
/// Longest side of a copy.
const SIDE: u32 = 600;
const INDEX: &str = "index.tsv";
/// Songs read at once. Reading waits on the disk more than it computes.
const READERS: usize = 4;
/// Images beside the songs that are their cover, best first.
const NAMES: [&str; 3] = ["cover", "folder", "front"];
const EXTENSIONS: [&str; 3] = ["jpg", "jpeg", "png"];

/// Whether a picture is one found here, not one that somebody chose.
pub fn is_found_cover(picture: &str) -> bool {
    Path::new(picture)
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|folder| folder == FOUND_COVERS)
}

/// A file as it was when it was read: its size and date, and the copy made of
/// its picture. The name is empty when it had none.
#[derive(Clone)]
struct Seen {
    size: u64,
    modified: u64,
    copy: String,
}

/// The size and date of a file.
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs());
    Some((meta.len(), modified))
}

/// The cover image of `folder`.
fn image_in(folder: &Path) -> Option<String> {
    NAMES
        .iter()
        .flat_map(|name| EXTENSIONS.map(|e| folder.join(format!("{name}.{e}"))))
        .find(|image| image.is_file())
        .map(|image| image.display().to_string())
}

pub struct FoundCovers {
    dir: PathBuf,
    seen: Mutex<Option<HashMap<String, Seen>>>,
}

impl FoundCovers {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join(FOUND_COVERS),
            seen: Mutex::new(None),
        }
    }

    /// The cover of each of `songs` that is already known. Opens no song, so the
    /// library never waits for it.
    pub fn of(&self, songs: &[String]) -> HashMap<String, String> {
        let mut beside: HashMap<PathBuf, Option<String>> = HashMap::new();
        let mut covers = HashMap::new();
        for song in songs {
            let path = Path::new(song);
            let Some(mut copy) = self.known(song, path) else {
                continue;
            };
            if copy.is_empty() {
                let image = path.parent().and_then(|folder| {
                    beside
                        .entry(folder.to_path_buf())
                        .or_insert_with(|| image_in(folder))
                        .clone()
                });
                if let Some(image) = image {
                    copy = self.known(&image, Path::new(&image)).unwrap_or_default();
                }
            }
            if !copy.is_empty() {
                covers.insert(song.clone(), self.dir.join(copy).display().to_string());
            }
        }
        covers
    }

    /// Reads those of `songs` that are new or changed, a few at once, until `time`
    /// has passed. Says how many files it read: none means that all are known.
    /// Reads the files, so it belongs on a thread that may block.
    pub fn read(&self, songs: &[String], time: Duration) -> usize {
        let started = Instant::now();
        let next = AtomicUsize::new(0);
        let read = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..READERS {
                scope.spawn(|| {
                    while started.elapsed() < time {
                        let Some(song) = songs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        read.fetch_add(self.read_one(song), Ordering::Relaxed);
                    }
                });
            }
        });
        let read = read.into_inner();
        if read > 0 {
            self.write_index();
        }
        read
    }

    /// Reads a song and the image beside it, where needed. The number of files read.
    fn read_one(&self, song: &str) -> usize {
        let path = Path::new(song);
        let mut read = 0;
        let copy = match self.known(song, path) {
            Some(copy) => copy,
            None => match self.take(song, path) {
                Some(copy) => {
                    read += 1;
                    copy
                }
                None => return read,
            },
        };
        if copy.is_empty() {
            if let Some(image) = path.parent().and_then(image_in) {
                let path = Path::new(&image);
                if self.known(&image, path).is_none() && self.take(&image, path).is_some() {
                    read += 1;
                }
            }
        }
        read
    }

    /// What is held for `path`, if the file is still as it was when read.
    fn known(&self, key: &str, path: &Path) -> Option<String> {
        let (size, modified) = stamp(path)?;
        let mut held = self.seen.lock().unwrap_or_else(|held| held.into_inner());
        let seen = held.get_or_insert_with(|| self.read_index());
        let known = seen.get(key)?;
        let kept = known.copy.is_empty() || self.dir.join(&known.copy).is_file();
        (known.size == size && known.modified == modified && kept).then(|| known.copy.clone())
    }

    /// Reads the picture of `path`, which is a song or an image, and copies it.
    /// The lock is not held meanwhile.
    fn take(&self, key: &str, path: &Path) -> Option<String> {
        let (size, modified) = stamp(path)?;
        let image = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
        let bytes = if image {
            std::fs::read(path).ok()
        } else {
            crate::embedded_cover(path)
        };
        let copy = bytes
            .and_then(|bytes| self.keep(&bytes))
            .unwrap_or_default();
        let mut held = self.seen.lock().unwrap_or_else(|held| held.into_inner());
        held.get_or_insert_with(|| self.read_index()).insert(
            key.to_string(),
            Seen {
                size,
                modified,
                copy: copy.clone(),
            },
        );
        Some(copy)
    }

    /// Writes a small copy of a picture and gives its name.
    fn keep(&self, bytes: &[u8]) -> Option<String> {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let name = format!("{:016x}.jpg", hasher.finish());
        let file = self.dir.join(&name);
        if file.is_file() {
            return Some(name);
        }
        let mut picture = image::load_from_memory(bytes).ok()?;
        if picture.width() > SIDE || picture.height() > SIDE {
            picture = picture.thumbnail(SIDE, SIDE);
        }
        std::fs::create_dir_all(&self.dir).ok()?;
        // A copy cut short by a full disk must not be taken for the picture. Songs
        // of one album are read at once, so each writes its own.
        static PARTS: AtomicUsize = AtomicUsize::new(0);
        let part = file.with_extension(format!("{}.part", PARTS.fetch_add(1, Ordering::Relaxed)));
        let written = picture
            .to_rgb8()
            .save_with_format(&part, image::ImageFormat::Jpeg)
            .is_ok()
            && std::fs::rename(&part, &file).is_ok();
        if !written {
            let _ = std::fs::remove_file(&part);
        }
        written.then_some(name)
    }

    fn read_index(&self) -> HashMap<String, Seen> {
        let text = std::fs::read_to_string(self.dir.join(INDEX)).unwrap_or_default();
        text.lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let key = parts.next()?.to_string();
                let size = parts.next()?.parse().ok()?;
                let modified = parts.next()?.parse().ok()?;
                let copy = parts.next()?.to_string();
                Some((
                    key,
                    Seen {
                        size,
                        modified,
                        copy,
                    },
                ))
            })
            .collect()
    }

    fn write_index(&self) {
        let held = self.seen.lock().unwrap_or_else(|held| held.into_inner());
        let text: String = held
            .iter()
            .flatten()
            .map(|(key, s)| format!("{key}\t{}\t{}\t{}\n", s.size, s.modified, s.copy))
            .collect();
        if std::fs::create_dir_all(&self.dir).is_ok() {
            let _ = std::fs::write(self.dir.join(INDEX), text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_beside_the_songs_is_copied_small_and_shared() {
        let dir = tempfile::tempdir().expect("tempdir");
        let music = dir.path().join("music");
        std::fs::create_dir(&music).expect("folder");
        image::RgbImage::new(900, 900)
            .save(music.join("cover.png"))
            .expect("picture");
        let songs: Vec<String> = ["a.mp3", "b.mp3"]
            .iter()
            .map(|name| {
                let song = music.join(name);
                std::fs::write(&song, b"no tags").expect("song");
                song.display().to_string()
            })
            .collect();

        let covers = FoundCovers::new(dir.path());
        assert!(covers.of(&songs).is_empty(), "nothing is read to answer");
        assert!(covers.read(&songs, Duration::from_secs(60)) > 0);
        assert_eq!(covers.read(&songs, Duration::from_secs(60)), 0);
        let found = covers.of(&songs);
        assert_eq!(found.len(), 2);
        assert_eq!(found[&songs[0]], found[&songs[1]]);
        assert!(is_found_cover(&found[&songs[0]]));
        assert!(!is_found_cover(&songs[0]));
        let copy = image::open(&found[&songs[0]]).expect("copy");
        assert_eq!(copy.width(), SIDE);
        // Read back from what was written down.
        assert_eq!(FoundCovers::new(dir.path()).of(&songs), found);
    }

    #[test]
    fn a_song_without_a_picture_has_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let song = dir.path().join("a.mp3");
        std::fs::write(&song, b"no tags").expect("song");
        let songs = [song.display().to_string()];
        let covers = FoundCovers::new(dir.path());
        assert_eq!(covers.read(&songs, Duration::from_secs(60)), 1);
        assert!(covers.of(&songs).is_empty());
    }
}

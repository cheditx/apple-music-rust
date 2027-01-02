//! Telling whether the music folders changed, by looking: it works on every
//! system and disk, network ones included.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use crate::{list_candidates, ScanConfig};

/// Changes when a song of `folders` is added, removed or rewritten. Walks the
/// folders, so it belongs on a thread that may block.
pub fn fingerprint(folders: &[PathBuf], config: &ScanConfig) -> u64 {
    let mut hasher = DefaultHasher::new();
    for folder in folders {
        for song in list_candidates(folder, config) {
            let meta = std::fs::metadata(&song).ok();
            let size = meta.as_ref().map(std::fs::Metadata::len);
            let modified = meta.and_then(|meta| meta.modified().ok());
            (song, size, modified).hash(&mut hasher);
        }
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_or_rewritten_song_changes_the_fingerprint() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folders = [dir.path().to_path_buf()];
        let config = ScanConfig::default();
        let empty = fingerprint(&folders, &config);
        std::fs::write(dir.path().join("notes.txt"), b"x").expect("write");
        assert_eq!(fingerprint(&folders, &config), empty);
        std::fs::write(dir.path().join("a.mp3"), b"x").expect("write");
        let one = fingerprint(&folders, &config);
        assert_ne!(one, empty);
        std::fs::write(dir.path().join("a.mp3"), b"longer").expect("write");
        assert_ne!(fingerprint(&folders, &config), one);
    }
}

//! Local library scanning.
//!
//! The scanner is deliberately boring and safe: it walks, filters by extension and
//! size, reads tags, and upserts. It never follows symlink loops, never fails a whole
//! folder because one file is broken, and reports every skip so the UI can show why a
//! track is missing instead of silently dropping it.

mod custom;
mod watch;

pub use custom::{cover, embedded_cover, load_custom, save_custom, CustomError, CustomTrack};
pub use watch::fingerprint;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use am_core::{ChannelLayout, Codec, SampleKind, SourceQuality};
use am_db::{Db, DbError, LocalTrack};
use am_meta::{self, MetaError};
use thiserror::Error;
use walkdir::WalkDir;

/// Scan tuning.
#[derive(Debug, Clone)]
pub struct ScanConfig {
    pub extensions: Vec<String>,
    pub min_file_bytes: u64,
    pub max_depth: usize,
    /// Cap on files visited, to bound a runaway folder.
    pub max_files: usize,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            extensions: vec![
                "flac".into(),
                "m4a".into(),
                "alac".into(),
                "mp3".into(),
                "aac".into(),
                "wav".into(),
                "aiff".into(),
                "ogg".into(),
                "opus".into(),
            ],
            min_file_bytes: 4096,
            max_depth: 24,
            max_files: 200_000,
        }
    }
}

/// What a scan did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub visited: usize,
    pub imported: usize,
    pub skipped: usize,
    /// Songs of the folder that are no longer in it, taken out of the library.
    pub removed: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("database: {0}")]
    Db(#[from] DbError),
    #[error("`{0}` is not a directory")]
    NotADirectory(String),
}

/// Whether an extension is in the allow list.
pub fn supported(path: &Path, config: &ScanConfig) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| config.extensions.contains(&e))
}

/// Recursively imports every supported file under `folder`.
pub async fn scan_folder(
    db: &Db,
    folder: &Path,
    config: &ScanConfig,
) -> Result<ScanReport, ScanError> {
    scan(db, folder, config, HashMap::new()).await
}

/// As [`scan_folder`], without reading again the songs whose file has not changed
/// since it was last read.
pub async fn scan_changed(
    db: &Db,
    folder: &Path,
    config: &ScanConfig,
) -> Result<ScanReport, ScanError> {
    let stamps = db.local_scan_stamps().await?;
    scan(db, folder, config, stamps).await
}

/// A file written this close to its last reading, in seconds, is read again.
const STAMP_MARGIN: i64 = 2;

/// Whether the file still has the size it was read with, and was written before.
fn unchanged(path: &Path, (size, read_at): (u64, i64)) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let written = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    meta.len() == size
        && written.is_some_and(|time| (time.as_secs() as i64) < read_at - STAMP_MARGIN)
}

async fn scan(
    db: &Db,
    folder: &Path,
    config: &ScanConfig,
    stamps: HashMap<String, (u64, i64)>,
) -> Result<ScanReport, ScanError> {
    if !folder.is_dir() {
        return Err(ScanError::NotADirectory(folder.display().to_string()));
    }
    let edits = custom::EditedPaths::in_folder(db, folder).await?;
    let mut report = ScanReport::default();
    db.add_folder(&folder.display().to_string()).await?;
    let mut seen = Vec::new();
    let mut read_whole = true;
    let mut found_song = false;

    for entry in WalkDir::new(folder)
        .max_depth(config.max_depth)
        .follow_links(false)
    {
        if report.visited >= config.max_files {
            break;
        }
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(format!("{e}"));
                read_whole = false;
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !supported(path, config) {
            continue;
        }
        if let Some((old, new)) = edits.case_change(path) {
            db.rename_edited_track(old, new).await?;
        }
        report.visited += 1;
        seen.push(path.to_path_buf());

        let stamp = stamps.get(path.to_string_lossy().as_ref());
        if stamp.is_some_and(|stamp| unchanged(path, *stamp)) {
            report.skipped += 1;
            found_song = true;
            continue;
        }

        match import_file(db, path, config).await {
            Ok(true) => {
                report.imported += 1;
                found_song = true;
            }
            Ok(false) => {
                report.skipped += 1;
                found_song = found_song || is_edited_song(db, path, config).await?;
            }
            Err(e) => {
                report.errors.push(format!("{}: {e}", path.display()));
                report.skipped += 1;
            }
        }
    }
    // A folder without a usable song, or that can't be read, may be on a disk that is
    // not connected: its songs stay.
    if read_whole && found_song {
        report.removed = forget_missing(db, folder, &seen).await?;
    }
    Ok(report)
}

/// Removes the songs of `folder` whose file is gone. `seen` are the files just found:
/// a name that differs from one of them only by its capitals, where the disk makes no
/// difference, is that file before it was renamed.
async fn forget_missing(db: &Db, folder: &Path, seen: &[PathBuf]) -> Result<usize, DbError> {
    let exact: HashSet<&Path> = seen.iter().map(PathBuf::as_path).collect();
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    let names: HashSet<String> = seen.iter().map(|path| lower(path)).collect();
    let mut removed = 0;
    for track in db.list_local_tracks().await? {
        let path = Path::new(&track.path);
        if !path.starts_with(folder) || exact.contains(path) {
            continue;
        }
        // A file that can't be asked about is not a missing one.
        if matches!(path.try_exists(), Ok(false)) || names.contains(&lower(path)) {
            removed += db.delete_local_track(&track.path).await? as usize;
        }
    }
    Ok(removed)
}

/// Whether a skipped file is a song of the library with tags edited by hand.
async fn is_edited_song(db: &Db, path: &Path, config: &ScanConfig) -> Result<bool, DbError> {
    let big_enough = std::fs::metadata(path).is_ok_and(|m| m.len() >= config.min_file_bytes);
    Ok(big_enough && db.custom_info(&path.display().to_string()).await?.is_some())
}

/// Imports one file. `Ok(false)` means "skipped on purpose".
pub async fn import_file(db: &Db, path: &Path, config: &ScanConfig) -> Result<bool, ScanError> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            return Err(ScanError::Db(DbError::Dir {
                path: path.display().to_string(),
                source: e,
            }))
        }
    };
    if !meta.is_file() || meta.len() < config.min_file_bytes {
        return Ok(false);
    }

    if db.custom_info(&path.display().to_string()).await?.is_some() {
        return Ok(false);
    }

    let tags = match am_meta::read_tags(path) {
        Ok(t) => t,
        Err(MetaError::Format(_)) => return Ok(false),
        Err(e) => {
            return Err(ScanError::Db(DbError::Dir {
                path: path.display().to_string(),
                source: std::io::Error::other(e.to_string()),
            }))
        }
    };

    let track = track_from_tags(path, &tags, meta.len());
    db.upsert_local_track(&track).await?;
    Ok(true)
}

/// The library row of a file, with fallbacks for the tags it lacks.
fn track_from_tags(path: &Path, tags: &am_meta::Tags, size_bytes: u64) -> LocalTrack {
    let quality = tags
        .quality
        .and_then(|q| q.to_quality())
        .unwrap_or_else(|| {
            SourceQuality::new(Codec::Flac, SampleKind::S16, 44_100, ChannelLayout::Stereo)
        });

    LocalTrack {
        id: 0,
        path: path.display().to_string(),
        title: tags
            .title
            .clone()
            .unwrap_or_else(|| am_meta::fallback_title(path)),
        artist: tags
            .artist
            .clone()
            .unwrap_or_else(|| "Unknown artist".to_string()),
        album: tags
            .album
            .clone()
            .unwrap_or_else(|| am_meta::fallback_album(path)),
        album_artist: tags.album_artist.clone(),
        track_number: tags.track_number,
        disc_number: tags.disc_number,
        year: tags.year,
        genre: tags.genre.clone(),
        duration_ms: tags.duration_ms,
        codec: quality.codec,
        sample_kind: quality.sample_kind,
        sample_rate: quality.sample_rate,
        channels: quality.channels.count(),
        bitrate: quality.bitrate,
        size_bytes,
    }
}

/// Path helper used by the UI to show a folder compactly.
pub fn short_folder(path: &Path) -> String {
    let parts: Vec<_> = path.components().collect();
    if parts.len() <= 3 {
        return path.display().to_string();
    }
    format!("…/{}", parts[parts.len() - 1].as_os_str().to_string_lossy())
}

/// Collects importable paths under `folder`, sorted, without touching the database.
pub fn list_candidates(folder: &Path, config: &ScanConfig) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = WalkDir::new(folder)
        .max_depth(config.max_depth)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_path_buf())
        .filter(|p| supported(p, config))
        .collect();
    out.sort();
    out.truncate(config.max_files);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_filter_is_case_insensitive() {
        let config = ScanConfig::default();
        assert!(supported(Path::new("a.FLAC"), &config));
        assert!(supported(Path::new("a.opus"), &config));
        assert!(!supported(Path::new("a.txt"), &config));
        assert!(!supported(Path::new("a"), &config));
    }

    #[test]
    fn a_lossy_file_is_not_stored_as_flac() {
        let tags = am_meta::Tags {
            quality: Some(am_meta::TagQuality {
                codec: Codec::Mp3,
                sample_kind: None,
                sample_rate: Some(48_000),
                channels: 1,
                bitrate: Some(320_000),
            }),
            ..Default::default()
        };
        let track = track_from_tags(Path::new("/music/a.mp3"), &tags, 1234);
        assert_eq!(track.codec, Codec::Mp3);
        assert_eq!(track.sample_rate, 48_000);
        assert_eq!(track.channels, 1);
        assert_eq!(track.bitrate, Some(320_000));
    }

    #[test]
    fn short_folder_compacts_long_paths() {
        let p = Path::new("/a/b/c/d");
        assert_eq!(short_folder(p), "…/d");
        assert_eq!(short_folder(Path::new("/a/b")), "/a/b");
    }

    #[tokio::test]
    async fn scanning_a_missing_folder_errors() {
        let db = Db::open_memory().await.expect("db");
        let err = scan_folder(
            &db,
            Path::new("/definitely/not/here"),
            &ScanConfig::default(),
        )
        .await;
        assert!(err.is_err());
    }

    #[tokio::test]
    async fn scan_skips_non_audio_and_keeps_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("notes.txt"), b"hello").expect("write");
        std::fs::write(dir.path().join("tiny.flac"), b"x").expect("write");
        let db = Db::open_memory().await.expect("db");
        let report = scan_folder(&db, dir.path(), &ScanConfig::default())
            .await
            .expect("scan");
        assert_eq!(report.imported, 0);
        assert_eq!(db.folders().await.expect("folders").len(), 1);
    }

    #[tokio::test]
    async fn a_rescan_reads_only_what_changed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let song = dir.path().join("song.wav");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let write = |samples: u32| {
            let data = samples * 2;
            let mut bytes = b"RIFF".to_vec();
            bytes.extend((36 + data).to_le_bytes());
            bytes.extend(b"WAVEfmt ");
            bytes.extend([16, 0, 0, 0, 1, 0, 1, 0]);
            bytes.extend(8_000_u32.to_le_bytes());
            bytes.extend(16_000_u32.to_le_bytes());
            bytes.extend([2, 0, 16, 0]);
            bytes.extend(b"data");
            bytes.extend(data.to_le_bytes());
            bytes.resize(bytes.len() + data as usize, 0);
            std::fs::write(&song, bytes).expect("wav");
        };
        let age = || {
            let file = std::fs::File::options().write(true).open(&song);
            file.and_then(|file| file.set_modified(old)).expect("age");
        };
        let db = Db::open_memory().await.expect("db");
        let config = ScanConfig::default();
        write(8_000);
        age();
        let first = scan_changed(&db, dir.path(), &config).await.expect("scan");
        assert_eq!(first.imported, 1);
        let again = scan_changed(&db, dir.path(), &config).await.expect("scan");
        assert_eq!((again.imported, again.removed), (0, 0));
        // A full scan still reads it.
        let full = scan_folder(&db, dir.path(), &config).await.expect("scan");
        assert_eq!(full.imported, 1);

        // Another size, whatever its date.
        write(16_000);
        age();
        let longer = scan_changed(&db, dir.path(), &config).await.expect("scan");
        assert_eq!(longer.imported, 1);

        // The same size, written since it was read.
        write(16_000);
        let rewritten = scan_changed(&db, dir.path(), &config).await.expect("scan");
        assert_eq!(rewritten.imported, 1);

        assert_eq!(db.local_track_count().await.expect("count"), 1);
    }

    #[test]
    fn candidates_are_sorted_and_filtered() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("b.flac"), b"x").expect("write");
        std::fs::write(dir.path().join("a.mp3"), b"x").expect("write");
        std::fs::write(dir.path().join("c.txt"), b"x").expect("write");
        let found = list_candidates(dir.path(), &ScanConfig::default());
        let names: Vec<_> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(names, vec!["a.mp3", "b.flac"]);
    }
}

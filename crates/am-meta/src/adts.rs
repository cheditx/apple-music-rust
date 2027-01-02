//! The frames of a raw AAC file (ADTS), each with a header that says how long it is.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use am_core::Codec;

use crate::TagQuality;

const RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];
const HEADER: usize = 7;
/// Samples of a channel in one block.
const BLOCK: u64 = 1024;

pub(crate) struct Frames {
    pub quality: TagQuality,
    pub duration: Duration,
}

struct Header {
    sample_rate: u32,
    channels: u8,
    /// Of the whole frame, this header included.
    length: usize,
    blocks: u64,
}

impl Header {
    fn parse(bytes: &[u8; HEADER]) -> Option<Self> {
        // Twelve bits of sync, then the two of the layer, which are always 0.
        if bytes[0] != 0xFF || bytes[1] & 0xF6 != 0xF0 {
            return None;
        }
        let length = usize::from(bytes[3] & 0b11) << 11
            | usize::from(bytes[4]) << 3
            | usize::from(bytes[5]) >> 5;
        Some(Self {
            sample_rate: *RATES.get(usize::from(bytes[2] >> 2 & 0b1111))?,
            channels: match (bytes[2] & 1) << 2 | bytes[3] >> 6 {
                // Described inside the sound: stereo is the likely answer.
                0 => 2,
                7 => 8,
                n => n,
            },
            length: (length >= HEADER).then_some(length)?,
            blocks: u64::from(bytes[6] & 0b11) + 1,
        })
    }
}

/// Goes from one header to the next. `None` when the file doesn't start with frames,
/// after its tag.
pub(crate) fn read(path: &Path) -> Option<Frames> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let size = file.get_ref().metadata().ok()?.len();
    let mut at = tag_length(&mut file)?;
    let mut first = None;
    let (mut frames, mut bytes, mut blocks) = (0_u64, 0_u64, 0_u64);
    file.seek(SeekFrom::Start(at)).ok()?;
    loop {
        let mut header = [0; HEADER];
        if file.read_exact(&mut header).is_err() {
            break;
        }
        let Some(header) = Header::parse(&header) else {
            break;
        };
        at += header.length as u64;
        // A file cut short ends in a frame that can't be played.
        if at > size {
            break;
        }
        frames += 1;
        bytes += header.length as u64;
        blocks += header.blocks;
        file.seek_relative((header.length - HEADER) as i64).ok()?;
        first.get_or_insert(header);
    }
    // One header alone may be chance.
    let first = first.filter(|_| frames > 1)?;
    let duration = Duration::from_secs_f64((blocks * BLOCK) as f64 / f64::from(first.sample_rate));
    Some(Frames {
        quality: TagQuality {
            codec: Codec::Aac,
            sample_kind: None,
            sample_rate: Some(first.sample_rate),
            channels: first.channels,
            bitrate: Some((bytes as f64 * 8.0 / duration.as_secs_f64()).round() as u32),
        },
        duration,
    })
}

/// Length of the ID3v2 tag at the start, 0 without one.
fn tag_length(file: &mut (impl Read + Seek)) -> Option<u64> {
    let mut tag = [0; 10];
    file.read_exact(&mut tag).ok()?;
    if !tag.starts_with(b"ID3") {
        return Some(0);
    }
    // Seven bits in each byte.
    let size = tag[6..]
        .iter()
        .fold(0, |size, byte| size << 7 | u64::from(byte & 0x7F));
    let footer = if tag[5] & 0x10 != 0 { 10 } else { 0 };
    Some(10 + size + footer)
}

#[cfg(test)]
mod tests {
    use am_core::{ChannelLayout, Codec};

    use crate::{read_tags, MetaError};

    /// A stereo frame at 44.1 kHz. Its sound holds what looks like another header,
    /// with a sample rate that doesn't exist.
    fn frame() -> Vec<u8> {
        let length = 512_usize;
        let mut frame = vec![
            0xFF,
            0xF1,
            0x50,
            0x80 | (length >> 11) as u8,
            (length >> 3) as u8,
            (length << 5) as u8 | 0x1F,
            0xFC,
        ];
        frame.extend([0xFF, 0xF1, 0x7C, 0x80]);
        frame.resize(length, 0);
        frame
    }

    fn write(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("song.aac");
        std::fs::write(&path, bytes).expect("write");
        (dir, path)
    }

    #[test]
    fn sound_that_looks_like_a_header_does_not_refuse_the_song() {
        let (_dir, path) = write(&frame().repeat(100));
        let tags = read_tags(&path).expect("tags");
        // 100 frames of 1024 samples.
        assert_eq!(tags.duration_ms, Some(2_321));
        let quality = tags.quality.and_then(|q| q.to_quality()).expect("quality");
        assert_eq!(quality.codec, Codec::Aac);
        assert_eq!(quality.sample_rate, 44_100);
        assert_eq!(quality.channels, ChannelLayout::Stereo);
        assert_eq!(quality.bitrate, Some(176_400));
    }

    #[test]
    fn the_tag_before_the_frames_is_read() {
        // ID3v2.3 with a title, "Song".
        let mut bytes = b"ID3\x03\0\0\0\0\0\x0FTIT2\0\0\0\x05\0\0\0Song".to_vec();
        bytes.extend(frame().repeat(100));
        // The last frame is cut short.
        bytes.extend(&frame()[..50]);
        let (_dir, path) = write(&bytes);
        let tags = read_tags(&path).expect("tags");
        assert_eq!(tags.title.as_deref(), Some("Song"));
        assert_eq!(tags.duration_ms, Some(2_321));
    }

    #[test]
    fn a_file_without_frames_is_refused() {
        for bytes in [&b"not music, whatever the name says"[..], &frame()[..]] {
            let (_dir, path) = write(bytes);
            assert!(matches!(read_tags(&path), Err(MetaError::Format(_))));
        }
    }
}

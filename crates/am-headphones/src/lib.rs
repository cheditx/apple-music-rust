//! The headphones somebody measured, as collected by AutoEq.
//!
//! The program carries only their names and four targets. A measurement is downloaded
//! when its headphones are chosen, and kept. `scripts/headphone-list.py` makes the
//! files in `assets`.
//!
//! | module | what it does |
//! |---|---|
//! | [`list`] | who measured what, and the search |
//! | [`target`] | what headphones of each type should sound like |
//! | [`download`] | gets a measurement and keeps it |

pub mod download;
pub mod list;
pub mod target;

/// Where headphones are worn. A target is good for only one of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    InEar,
    OverEar,
}

/// A file of `assets`, which `build.rs` compressed.
fn unpacked(file: &[u8]) -> Vec<u8> {
    miniz_oxide::inflate::decompress_to_vec(file).unwrap_or_default()
}

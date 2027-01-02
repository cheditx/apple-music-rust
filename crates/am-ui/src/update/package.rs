//! Keep one complete manual download across restarts. Trust the release digest,
//! never a checksum or an executable path supplied by the cache.
use super::{Asset, Sha256, LARGEST};
use sha2::Digest;
use std::io::{self, Read, Write};
use std::path::Path;

pub(super) const FILE: &str = "update.package";

/// When installing, hash the exact bytes copied into the private staging folder.
/// A cache file may have changed since we last showed Install & Restart.
pub(super) fn verified(cache: &Path, asset: &Asset, to: Option<&Path>) -> io::Result<bool> {
    let path = cache.join(FILE);
    let meta = std::fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() != asset.size || !(1..=LARGEST).contains(&asset.size) {
        return Ok(false);
    }
    let mut input = std::fs::File::open(path)?.take(asset.size + 1);
    let mut output = to.map(std::fs::File::create_new).transpose()?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    let mut size = 0;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hash.update(&buf[..n]);
        if let Some(file) = &mut output {
            file.write_all(&buf[..n])?;
        }
    }
    Ok(size == asset.size && format!("{:x}", hash.finalize()) == asset.sha256)
}

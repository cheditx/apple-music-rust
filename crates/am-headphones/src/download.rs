//! Gets the measurement of the headphones that were chosen, and keeps it.
//!
//! Nothing is sent but the request for that file: no name of the program, no cookies.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use am_audio::headphone::{HeadphoneError, Response};
use reqwest::{Client, ClientBuilder, StatusCode};
use sha2::{Digest, Sha256};

use crate::list::{commit, Entry};

const SITE: &str = "https://raw.githubusercontent.com/jaakkopasanen/AutoEq";
/// The most a file can be, in bytes. The real ones are about 9 KB.
const MOST: usize = 256 << 10;

#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum Error {
    /// No network, or one that is too slow or stopped halfway.
    #[error("GitHub can't be reached, check the connection")]
    Offline,
    #[error("the measurement isn't there any more")]
    NotFound,
    #[error("GitHub answered with error {0}")]
    Refused(u16),
    #[error("the measurement is bigger than it should be")]
    TooBig,
    #[error("the measurement can't be read: {0}")]
    Unreadable(#[from] HeadphoneError),
}

/// The measurement of `entry`: the copy kept in a folder of `cache_dir`, or else
/// downloaded. Dropping the future stops it.
pub async fn measurement(cache_dir: &Path, entry: &Entry) -> Result<Response, Error> {
    let client = client().https_only(true).build().map_err(|error| {
        tracing::warn!(%error, "no client for the measurements");
        Error::Offline
    })?;
    get(&client, SITE, &cache_dir.join("headphones"), entry).await
}

fn client() -> ClientBuilder {
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        // The file is there or it isn't: nobody else is to be asked.
        .redirect(reqwest::redirect::Policy::none())
}

async fn get(client: &Client, site: &str, folder: &Path, entry: &Entry) -> Result<Response, Error> {
    let place = folder.join(kept_name(entry));
    let kept = place.clone();
    if let Ok(Some(response)) = tokio::task::spawn_blocking(move || read_kept(&kept)).await {
        return Ok(response);
    }
    let url = format!("{site}/{}/{}", commit(), encoded(&entry.path()));
    let file = download(client, &url).await?;
    let response = Response::read(&file)?;
    // Without a copy it only has to be downloaded again.
    let kept = tokio::task::spawn_blocking(move || keep(&place, &file)).await;
    if let Ok(Err(error)) = kept {
        tracing::warn!(%error, "the measurement can't be kept");
    }
    Ok(response)
}

async fn download(client: &Client, url: &str) -> Result<Vec<u8>, Error> {
    let offline = |error: reqwest::Error| {
        tracing::debug!(%error, "no measurement");
        Error::Offline
    };
    let mut answer = client.get(url).send().await.map_err(offline)?;
    match answer.status() {
        StatusCode::OK => {}
        StatusCode::NOT_FOUND | StatusCode::GONE => return Err(Error::NotFound),
        other => return Err(Error::Refused(other.as_u16())),
    }
    let mut file = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(offline)? {
        if file.len() + part.len() > MOST {
            return Err(Error::TooBig);
        }
        file.extend_from_slice(&part);
    }
    Ok(file)
}

/// Each part of a path as it goes in an address: only what is always plain stays.
fn encoded(path: &str) -> String {
    let mut address = String::new();
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                address.push(byte.into());
            }
            _ => address.push_str(&format!("%{byte:02X}")),
        }
    }
    address
}

/// Names of headphones have letters that not every disk takes, and a newer list may
/// have another measurement at the same path.
fn kept_name(entry: &Entry) -> String {
    let all = format!("{}/{}", commit(), entry.path());
    format!("{:x}.csv", Sha256::digest(all))
}

/// The copy in `place`, if there is one and it is good.
fn read_kept(place: &PathBuf) -> Option<Response> {
    let mut file = Vec::new();
    let most = MOST as u64 + 1;
    let kept = std::fs::File::open(place).ok()?;
    kept.take(most).read_to_end(&mut file).ok()?;
    (file.len() <= MOST)
        .then(|| Response::read(&file).ok())
        .flatten()
}

/// Whole or not at all, even if the app closes meanwhile.
fn keep(place: &Path, file: &[u8]) -> std::io::Result<()> {
    let folder = place.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)?;
    let mut unfinished = tempfile::NamedTempFile::new_in(folder)?;
    unfinished.write_all(file)?;
    unfinished.persist(place)?;
    Ok(())
}

#[cfg(test)]
mod tests;

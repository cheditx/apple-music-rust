//! The artist's own lettering. Keep the name as text until a transparent
//! picture is available, and whenever the artist hasn't supplied one.
use am_core::Artwork;
use reqwest::{Client, Url};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Wordmark {
    pub artwork: Artwork,
    pub color: Option<u32>,
}

impl Wordmark {
    pub(super) fn from_header(header: &Value) -> Option<Self> {
        let logo = header.get("artistLogo")?;
        let image = logo.get("dictionary").unwrap_or(logo);
        let width = u32::try_from(image.get("width")?.as_u64()?).ok()?;
        let height = u32::try_from(image.get("height")?.as_u64()?).ok()?;
        if width == 0 || height == 0 {
            return None;
        }
        let template = image.get("url")?.as_str()?;
        // Ask for a bounded, uncropped PNG. A square JPEG loses both the
        // proportions and the transparent area around the lettering.
        let (base, _) = template.rsplit_once('/')?;
        let url = Url::parse(base).ok()?;
        if url.scheme() != "https"
            || !url.host_str()?.ends_with(".mzstatic.com")
            || !url.path().starts_with("/image/thumb/")
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        let color = header
            .get("keyColor")
            .and_then(Value::as_str)
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok());
        Some(Self {
            artwork: Artwork {
                url_template: format!("{base}/660x288bb.png"),
                width: Some(width),
                height: Some(height),
            },
            color,
        })
    }

    /// Some catalog replies omit the logo that appears in the public artist
    /// header. Read just that header on demand, without account credentials.
    pub async fn on_page(client: &Client, url: &str, id: &str) -> Option<Self> {
        let mut address = Url::parse(url).ok()?;
        if address.scheme() != "https"
            || address.host_str()? != "music.apple.com"
            || !address.path().contains("/artist/")
            || id.is_empty()
            || !id.bytes().all(|n| n.is_ascii_digit())
            || address.path_segments()?.next_back()? != id
        {
            return None;
        }
        address.set_query(None);
        address.set_fragment(None);
        let mut response = client
            .get(address)
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        if response.url().host_str()? != "music.apple.com" {
            return None;
        }
        let mut header = Header::default();
        while let Some(chunk) = response.chunk().await.ok()? {
            if let Some(result) = header.read(&chunk, id) {
                return result;
            }
        }
        None
    }
}

#[derive(Default)]
struct Header {
    bytes: Vec<u8>,
    scanned: usize,
    found: bool,
}

fn after(bytes: &[u8], key: &[u8]) -> Option<usize> {
    bytes
        .windows(key.len())
        .position(|v| v == key)
        .map(|i| i + key.len())
}

impl Header {
    /// None asks for another chunk. A complete first item ends the lookup
    /// even if it has no logo. Never search the related artists below it.
    fn read(&mut self, bytes: &[u8], id: &str) -> Option<Option<Wordmark>> {
        const MARKER: &[u8] = br#""itemKind":"artistDetailHeader""#;
        const LIMIT: usize = 1024 * 1024;
        const HEADER: usize = 64 * 1024;
        let count = bytes.len().min(LIMIT - self.scanned);
        self.scanned += count;
        self.bytes.extend_from_slice(&bytes[..count]);
        if !self.found {
            if let Some(start) = after(&self.bytes, MARKER) {
                self.bytes.drain(..start);
                self.found = true;
            } else {
                let discard = self.bytes.len().saturating_sub(MARKER.len() - 1);
                self.bytes.drain(..discard);
            }
        }
        if self.found {
            if let Some(start) = after(&self.bytes, br#""items":["#) {
                let mut stream =
                    serde_json::Deserializer::from_slice(&self.bytes[start..]).into_iter::<Value>();
                match stream.next() {
                    Some(Ok(item)) if item.get("id").and_then(Value::as_str) == Some(id) => {
                        return Some(Wordmark::from_header(&item));
                    }
                    None => {}
                    Some(Err(error)) if error.is_eof() => {}
                    _ => return Some(None),
                }
            }
        }
        (self.scanned >= LIMIT || self.bytes.len() >= HEADER).then_some(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page() -> String {
        let artist = json!({
            "id":"42", "keyColor":"84a2cc",
            "artistLogo": {"dictionary": {
                "url":"https://is1-ssl.mzstatic.com/image/thumb/Features/v4/test.png/{w}x{h}{c}.{f}",
                "width": 1500, "height": 620
            }}
        });
        format!(r#"<main>…</main>{{"itemKind":"artistDetailHeader","items":[{artist}]}}"#)
    }

    #[test]
    fn lettered_header_can_straddle_a_chunk_boundary() {
        let data = page();
        for parts in [1, 7, 32, 1024] {
            let mut parser = Header::default();
            let mark = data
                .as_bytes()
                .chunks(parts)
                .find_map(|b| parser.read(b, "42"))
                .flatten()
                .unwrap();
            assert_eq!(mark.color, Some(0x84a2cc));
            assert_eq!(mark.artwork.width, Some(1500));
            assert!(mark.artwork.sized(256).ends_with("/660x288bb.png"));
        }
    }

    #[test]
    fn missing_logos_and_other_artists_leave_the_heading_alone() {
        let mut parser = Header::default();
        let unrelated = page();
        let doc =
            format!(r#"{{"itemKind":"artistDetailHeader","items":[{{"id":"42"}}]}}, {unrelated}"#);
        assert!(matches!(parser.read(doc.as_bytes(), "42"), Some(None)));
        assert!(matches!(
            Header::default().read(unrelated.as_bytes(), "1"),
            Some(None)
        ));
        assert!(matches!(
            Header::default().read(&vec![b' '; 1024 * 1024], "42"),
            Some(None)
        ));
    }

    #[test]
    fn the_logo_needs_dimensions_but_the_color_is_optional() {
        let data = page().replace("84a2cc", "unknown");
        let mark = Header::default()
            .read(data.as_bytes(), "42")
            .flatten()
            .unwrap();
        assert_eq!(mark.color, None);
        for invalid in [
            data.replace("1500", "0"),
            data.replace("mzstatic.com", "example.org"),
        ] {
            assert!(matches!(
                Header::default().read(invalid.as_bytes(), "42"),
                Some(None)
            ));
        }
    }
}

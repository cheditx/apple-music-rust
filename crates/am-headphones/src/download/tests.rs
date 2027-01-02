use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::*;
use crate::list::{entries, search};

/// A measurement, as AutoEq writes them.
fn good() -> Vec<u8> {
    let mut file = b"frequency,raw\n".to_vec();
    for step in 0..100 {
        let hertz = 20.0 * 1000f64.powf(f64::from(step) / 99.0);
        file.extend(format!("{hertz:.2},{}.5\n", step % 7).bytes());
    }
    file
}

/// Answers once with `status` and `body`, announced as `length` bytes long, and gives
/// back what it was asked. When the body is shorter the connection stays open.
async fn server(status: &str, body: Vec<u8>, length: usize) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("server");
    let site = format!("http://{}", listener.local_addr().expect("address"));
    let head = format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n");
    let asked = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("connection");
        let mut asked = Vec::new();
        while !asked.ends_with(b"\r\n\r\n") {
            asked.push(stream.read_u8().await.expect("request"));
        }
        let answer = [head.as_bytes(), &body].concat();
        // Whoever has had enough closes before the end.
        let _ = stream.write_all(&answer).await;
        let _ = stream.read_u8().await;
        String::from_utf8(asked).expect("text")
    });
    (site, asked)
}

fn local() -> Client {
    client().no_proxy().build().expect("client")
}

fn hd600() -> &'static Entry {
    search("sennheiser hd 600")[0]
}

fn files(folder: &Path) -> usize {
    std::fs::read_dir(folder).map_or(0, |files| files.count())
}

#[test]
fn every_part_of_the_path_is_encoded() {
    let path = "measurements/Ted's Hoard/Bang & Olufsen [H6] (100%, #2?)+.csv";
    assert_eq!(
        encoded(path),
        "measurements/Ted%27s%20Hoard/Bang%20%26%20Olufsen%20%5BH6%5D%20%28100%25%2C%20%232%3F%29%2B.csv"
    );
    assert_eq!(encoded("RØDE"), "R%C3%98DE");
    // Nothing in the list climbs out of its folder, and all of it is an address.
    for entry in entries() {
        let path = entry.path();
        assert!(!path.split('/').any(|part| part.is_empty() || part == ".."));
        let url = format!("{SITE}/{}", encoded(&path));
        assert_eq!(reqwest::Url::parse(&url).expect("address").as_str(), url);
    }
}

#[tokio::test]
async fn brackets_and_ampersands_arrive_as_they_are_and_nothing_else_is_sent() {
    let place = tempfile::tempdir().expect("folder");
    let entry = entries()
        .iter()
        .find(|entry| entry.name.contains('&') && entry.name.contains('('))
        .expect("name");
    let (site, asked) = server("200 OK", good(), good().len()).await;
    let response = get(&local(), &site, place.path(), entry).await;
    assert_eq!(response, Ok(Response::read(&good()).expect("good")));

    let asked = asked.await.expect("request").to_lowercase();
    let first = asked.lines().next().expect("line");
    assert!(!first.contains(['&', '(', ')']), "{first}");
    assert!(first.contains("%26") && first.contains("%28") && first.contains("%20"));
    for line in asked.lines().skip(1).filter(|line| !line.is_empty()) {
        let name = line.split(':').next().expect("header");
        assert!(
            ["accept", "accept-encoding", "host"].contains(&name),
            "{line}"
        );
    }
}

#[tokio::test]
async fn the_kept_copy_needs_no_network() {
    let place = tempfile::tempdir().expect("folder");
    let folder = place.path().join("new/headphones");
    let (site, asked) = server("200 OK", good(), good().len()).await;
    let first = get(&local(), &site, &folder, hd600()).await;
    asked.await.expect("request");
    assert!(first.is_ok());
    assert_eq!(files(&folder), 1);

    // The server is gone.
    assert_eq!(get(&local(), &site, &folder, hd600()).await, first);
    let other = search("oriveti od200")[0];
    let other = get(&local(), &site, &folder, other).await;
    assert_eq!(other, Err(Error::Offline));
}

#[tokio::test]
async fn a_damaged_copy_is_downloaded_again() {
    let place = tempfile::tempdir().expect("folder");
    let kept = place.path().join(kept_name(hd600()));
    for damaged in [&b"frequency,raw\n20,1\n"[..], &vec![b'1'; MOST + 1]] {
        std::fs::write(&kept, damaged).expect("copy");
        let (site, _asked) = server("200 OK", good(), good().len()).await;
        assert!(get(&local(), &site, place.path(), hd600()).await.is_ok());
        assert_eq!(std::fs::read(&kept).expect("copy"), good());
    }
}

#[tokio::test]
async fn bad_answers_have_their_own_error_and_are_not_kept() {
    let place = tempfile::tempdir().expect("folder");
    let page = b"<html><body>Sign in to this network</body></html>".to_vec();
    let mut long = good();
    long.resize(MOST + 1, b'\n');
    let mut longest = good();
    longest.resize(MOST, b'\n');
    let unreadable = Error::Unreadable(HeadphoneError::TooFew(0));
    for (status, body, wanted) in [
        ("404 Not Found", b"404: Not Found".to_vec(), Error::NotFound),
        ("429 Too Many Requests", good(), Error::Refused(429)),
        ("302 Found", good(), Error::Refused(302)),
        ("200 OK", page, unreadable),
        ("200 OK", Vec::new(), unreadable),
        ("200 OK", long, Error::TooBig),
    ] {
        let length = body.len();
        let (site, _asked) = server(status, body, length).await;
        let answer = get(&local(), &site, place.path(), hd600()).await;
        assert_eq!(answer, Err(wanted), "{status}");
        assert_eq!(files(place.path()), 0, "{status}");
    }
    let (site, _asked) = server("200 OK", longest, MOST).await;
    assert!(get(&local(), &site, place.path(), hd600()).await.is_ok());
}

#[tokio::test]
async fn a_download_that_stops_leaves_nothing() {
    let place = tempfile::tempdir().expect("folder");
    // All the lines a measurement needs, but not all that were announced.
    let (site, _asked) = server("200 OK", good(), good().len() + 100).await;
    let quick = client().no_proxy().timeout(Duration::from_millis(300));
    let quick = quick.build().expect("client");
    let answer = get(&quick, &site, place.path(), hd600()).await;
    assert_eq!(answer, Err(Error::Offline));
    assert_eq!(files(place.path()), 0);

    let (site, asked) = server("200 OK", good(), good().len() + 100).await;
    let folder = place.path().to_owned();
    let going = tokio::spawn(async move { get(&local(), &site, &folder, hd600()).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    going.abort();
    assert!(going.await.expect_err("stopped").is_cancelled());
    asked.await.expect("the connection is closed");
    assert_eq!(files(place.path()), 0);
}

#[tokio::test]
async fn a_folder_that_cannot_be_written_does_not_matter() {
    let place = tempfile::tempdir().expect("folder");
    let file = place.path().join("a file");
    std::fs::write(&file, b"not a folder").expect("file");
    let (site, _asked) = server("200 OK", good(), good().len()).await;
    assert!(get(&local(), &site, &file, hd600()).await.is_ok());
}

//! The choice between light and dark, with the covers of the moment.

use std::time::Duration;

use crate::glass::decode_artwork;
use crate::top_albums::TopAlbumsMessage;

use super::*;

/// The albums and their covers come from Apple, as in the app.
#[tokio::test]
#[ignore = "requires a GPU and the network; writes visual previews under target/ui-previews"]
async fn render_the_appearances_with_real_covers() {
    for (width, height, name) in [(1200, 800, "welcome"), (390, 600, "welcome-small")] {
        let mut stage = Stage::new(width, height, 1.5).await;
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let wanted = Message::TopAlbums(TopAlbumsMessage::Wanted);
        let first = stage.app.app.lock().update(wanted);
        first.spawn(sender.clone());
        let wait = Duration::from_secs(6);
        while let Ok(Some(message)) = tokio::time::timeout(wait, receiver.recv()).await {
            if let Message::ArtworkLoaded { url, bytes } = &message {
                let cover = decode_artwork(url.clone(), bytes).expect("a cover");
                stage.app.pending_artwork.lock().push(cover);
            }
            let next = stage.app.app.lock().update(message);
            next.spawn(sender.clone());
        }
        assert_eq!(stage.app.app.lock().top_albums.list.len(), 10);

        stage.step(&[]);
        stage.app.welcome.step = Step::Theme;
        stage.wait(1.0);
        stage.save(&format!("{name}-covers-light"));
        stage.click("Dark");
        stage.wait(0.8);
        stage.save(&format!("{name}-covers-dark"));
        stage.finish();
    }
}

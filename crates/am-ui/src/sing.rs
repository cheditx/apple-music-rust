//! Sing: turning the singer down. The engine does the work; here the network
//! that finds the voice is fetched the first time, and loaded.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::lang::tr;
use crate::{App, Message, Task};

/// Phones and TVs haven't the processor for it.
pub(crate) const SUPPORTED: bool = !cfg!(any(target_os = "android", target_os = "tvos"));

/// `Kim_Vocal_2`, an MDX-Net vocals model by Kimberley Jensen, 67 MB. Its use
/// is allowed in `LICENSE-THIRD-PARTY.md`.
const ADDRESS: &str = "https://huggingface.co/seanghay/uvr_models/resolve/main/Kim_Vocal_2.onnx";
const DIGEST: &str = "ce74ef3b6a6024ce44211a07be9cf8bc6d87728cc852a68ab34eb8e58cde9c8b";
const FILE: &str = "Kim_Vocal_2.onnx";
/// How loud the singer is when Sing is first turned on.
pub(crate) const FIRST_LEVEL: f32 = 0.5;

#[derive(Debug, Clone)]
pub enum Action {
    /// On or off.
    Turn(bool),
    /// How loud the singer is, from 0 to 1.
    Level(f32),
    Ready(Result<(), String>),
    /// The voice could not be looked for.
    Failed,
}

impl App {
    pub(crate) fn sing_action(&mut self, action: Action) -> Task<Message> {
        if !SUPPORTED {
            return Task::none();
        }
        let sing = self.services.engine.sing();
        match action {
            Action::Turn(on) => {
                sing.engage(on);
                if !on {
                    // The network and what it works with leave the memory: it
                    // takes a few milliseconds to load them again.
                    sing.set_separator(None);
                }
                if on && !sing.has_separator() && !self.sing_loading {
                    self.sing_loading = true;
                    let file = self.services.paths.data_dir.join("models").join(FILE);
                    let client = self.services.artwork_http.clone();
                    return Task::perform(prepare(file, client, sing), |result| {
                        Message::Sing(Action::Ready(result))
                    });
                }
            }
            Action::Level(level) => sing.set_level(level),
            Action::Ready(result) => {
                self.sing_loading = false;
                if let Err(error) = result {
                    tracing::warn!(%error, "Sing could not be prepared");
                    return self.sing_action(Action::Failed);
                }
            }
            Action::Failed => {
                sing.engage(false);
                let status = tr("The voice can't be lowered right now").to_string();
                self.status = Some(status.clone());
                self.notify(rust_glass::icon::Icon::Info, status);
            }
        }
        Task::none()
    }
}

impl App {
    /// Whether the song reaches the device as it is: not with the singer
    /// turned down, even if format and device are the same.
    pub(crate) fn is_bit_perfect(&self) -> bool {
        let lowered = SUPPORTED && {
            let sing = self.services.engine.sing();
            sing.is_engaged() && sing.level() < 1.0
        };
        self.path.is_bit_perfect() && !lowered
    }
}

fn is_whole(bytes: &[u8]) -> bool {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        == DIGEST
}

async fn download(file: &Path, client: reqwest::Client) -> Result<(), String> {
    let response = client
        .get(ADDRESS)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())?;
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if !is_whole(&bytes) {
        return Err("the file that came is not the model".into());
    }
    let folder = file.parent().ok_or("no folder")?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let part = file.with_extension("part");
    std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&part, file).map_err(|e| e.to_string())
}

/// Fetches the network if it isn't here, loads it and gives it to the engine.
async fn prepare(
    file: PathBuf,
    client: reqwest::Client,
    sing: Arc<am_audio::Sing>,
) -> Result<(), String> {
    let there = std::fs::read(&file).is_ok_and(|bytes| is_whole(&bytes));
    if !there {
        download(&file, client).await?;
    }
    let network = tokio::task::spawn_blocking(move || am_sing::Network::load(&file))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    // Turned off again while it was on its way.
    if sing.is_engaged() {
        sing.set_separator(Some(Arc::new(network)));
    }
    Ok(())
}

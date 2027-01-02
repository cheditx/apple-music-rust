//! Updates of a program in a folder only an administrator can write to: the
//! installer of the new version is downloaded, checked and started.
//!
//! Windows asks for the rights while the app is still open, so that saying no
//! leaves everything as it was. Once the installer has them it creates a mutex and
//! waits: then the app closes, and the installer opens the new one as the same user.

use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ACCESS_DENIED, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Threading::{
    OpenMutexW, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::{client, download, Asset, UpdateMessage};
use crate::lang::tr;

/// Created by `packaging/windows/installer.iss` once it runs as administrator.
const WAITING: &str = "AppleMusicRust.Setup";
/// What the installer is told: to show only its progress, and to open the app again.
const ARGUMENTS: &str = "/SILENT /NORESTART /UPDATE=1";
/// How long the question of Windows can stay without an answer.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
/// The start of the name of the folder a download waits in.
const FOLDER: &str = "apple-music-rust-update-";

/// Whether the installer put this program in a folder it can't write to.
pub(super) fn needed() -> bool {
    let Ok(program) = std::env::current_exe() else {
        return false;
    };
    program
        .parent()
        .is_some_and(|folder| crate::installed::for_everyone(folder) && !writable(folder))
}

fn writable(folder: &Path) -> bool {
    let probe = folder.join(format!("{:032x}.new", rand::random::<u128>()));
    std::fs::File::create_new(&probe).is_ok_and(|file| {
        drop(file);
        std::fs::remove_file(&probe).is_ok()
    })
}

/// Removes the installers of past updates.
pub(super) fn clean_up() {
    let entries = std::fs::read_dir(std::env::temp_dir());
    for entry in entries.into_iter().flatten().flatten() {
        if is_ours(&entry.file_name().to_string_lossy()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn is_ours(name: &str) -> bool {
    name.strip_prefix(FOLDER)
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Downloads the installer and starts it. `Ok` once it waits for the app to close.
pub(super) async fn install(
    asset: &Asset,
    cancel: Arc<AtomicBool>,
    progress: tokio::sync::mpsc::UnboundedSender<UpdateMessage>,
) -> Result<(), String> {
    let name = format!("{FOLDER}{:032x}", rand::random::<u128>());
    let folder = std::env::temp_dir().join(name);
    tokio::fs::create_dir(&folder)
        .await
        .map_err(|e| e.to_string())?;
    let file = folder.join("setup.exe");
    let mut result = download(&client()?, asset, &file, &cancel, &progress).await;
    if result.is_ok() {
        let (file, sha256) = (file.clone(), asset.sha256.clone());
        result = tokio::task::spawn_blocking(move || start(&file, &sha256, &cancel))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
    }
    if result.is_err() {
        let _ = tokio::fs::remove_dir_all(&folder).await;
    }
    result
}

fn start(file: &Path, sha256: &str, cancel: &AtomicBool) -> Result<(), String> {
    // From here on nobody can change the file that was checked: it is about to get
    // the rights of an administrator.
    let held = held(file, sha256)?;
    let setup = open(file)?;
    let began = Instant::now();
    loop {
        if waiting() {
            // Until this process ends.
            std::mem::forget(held);
            return Ok(());
        }
        // SAFETY: the handle is open.
        let state = unsafe { WaitForSingleObject(setup.as_raw_handle(), 200) };
        // It ends by itself when the question of Windows is answered with no.
        let over = state != WAIT_TIMEOUT || began.elapsed() > PATIENCE;
        if over || cancel.load(Ordering::Relaxed) {
            return Err(String::new());
        }
    }
}

/// Opens `file` so that others can only read it, and checks what is in it.
fn held(file: &Path, sha256: &str) -> Result<std::fs::File, String> {
    let mut held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(file)
        .map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        match held.read(&mut piece).map_err(|e| e.to_string())? {
            0 => break,
            count => hash.update(&piece[..count]),
        }
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if digest != sha256 {
        return Err(tr("the downloaded file is damaged").to_string());
    }
    Ok(held)
}

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Starts the installer as this user: it asks for more by itself, and so it still
/// knows who has to open the app afterwards.
fn open(file: &Path) -> Result<OwnedHandle, String> {
    let (file, arguments) = (wide(file.as_os_str()), wide(ARGUMENTS.as_ref()));
    // SAFETY: every field of the structure can be zero.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpFile = file.as_ptr();
    info.lpParameters = arguments.as_ptr();
    info.nShow = SW_SHOWNORMAL;
    // SAFETY: the strings end with a zero and live until the call returns.
    let started = unsafe { ShellExecuteExW(&mut info) } != 0;
    if !started || info.hProcess.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: the handle was just opened for us.
    Ok(unsafe { OwnedHandle::from_raw_handle(info.hProcess) })
}

/// Whether the installer has its rights and waits.
fn waiting() -> bool {
    let name = wide(WAITING.as_ref());
    // SAFETY: the name ends with a zero, and a handle that opens is closed.
    unsafe {
        let mutex = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if mutex.is_null() {
            // Of an administrator: there, but not for us.
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        CloseHandle(mutex);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installer_knows_the_same_names() {
        let script = include_str!("../../../../packaging/windows/installer.iss");
        assert!(script.contains(&format!("Waiting = '{WAITING}';")));
        assert!(script.contains("{param:UPDATE|0}"));
    }

    #[test]
    fn only_the_file_that_was_checked_is_started_and_nobody_changes_it() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("setup.exe");
        std::fs::write(&file, b"installer").unwrap();
        let digest = Sha256::digest(b"installer");
        let digest: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert!(held(&file, &"0".repeat(64)).is_err());
        let kept = held(&file, &digest).unwrap();
        assert!(std::fs::write(&file, b"other").is_err());
        assert!(std::fs::remove_file(&file).is_err());
        drop(kept);
        assert!(std::fs::write(&file, b"other").is_ok());
    }

    #[test]
    fn the_check_of_a_folder_leaves_nothing_in_it() {
        let folder = tempfile::tempdir().unwrap();
        assert!(writable(folder.path()));
        assert!(!writable(&folder.path().join("missing")));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn only_folders_of_updates_are_removed() {
        assert!(is_ours(&format!("{FOLDER}{:032x}", 7)));
        assert!(!is_ours(FOLDER));
        assert!(!is_ours("apple-music-rust-update-notes"));
    }
}

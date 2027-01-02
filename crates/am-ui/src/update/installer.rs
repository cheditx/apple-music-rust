//! Prepare the replacement on the destination volume. Only the helper outlives
//! the UI, and it waits for the old process to release its files before swapping.
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn target(program: &Path) -> Option<&Path> {
    if cfg!(windows) {
        return Some(program);
    }
    let app = program.ancestors().nth(3)?;
    (cfg!(target_os = "macos")
        && app.extension()? == "app"
        && program.ends_with("Contents/MacOS/apple-music-rust"))
    .then_some(app)
}

fn unpack(package: &Path, stage: &Path) -> io::Result<()> {
    let bundle = stage.join("Apple Music Rust.app");
    let extracted = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(package)
        .arg(stage)
        .status()?;
    if !extracted.success()
        || bundle.is_symlink()
        || !bundle.join("Contents/MacOS/apple-music-rust").is_file()
        || !Command::new("/usr/bin/codesign")
            .args([
                "--verify",
                "--deep",
                "--strict",
                "-R=identifier \"dev.apple-music-rust.AppleMusicRust\"",
            ])
            .arg(&bundle)
            .status()?
            .success()
    {
        return Err(io::Error::other("Invalid macOS app bundle"));
    }
    Ok(())
}

#[derive(Debug)]
pub struct Prepared {
    app: PathBuf,
    stage: tempfile::TempDir,
}

impl Prepared {
    pub(super) fn new(program: &Path, package: &Path) -> io::Result<Self> {
        let app = target(program).ok_or_else(|| io::Error::other("Unsupported installation"))?;
        let parent = app
            .parent()
            .ok_or_else(|| io::Error::other("Missing install folder"))?;
        let stage = tempfile::Builder::new()
            .prefix(".am-update-")
            .tempdir_in(parent)?;
        if cfg!(windows) {
            std::fs::copy(package, stage.path().join("update.exe"))?;
        } else {
            unpack(package, stage.path())?;
        }
        Ok(Self {
            app: app.to_owned(),
            stage,
        })
    }

    fn helper(&self, parent: u32) -> io::Result<Command> {
        let pid = parent.to_string();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let root = std::env::var_os("SystemRoot")
                .ok_or_else(|| io::Error::other("Missing SystemRoot"))?;
            let mut command = Command::new(
                PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
            );
            command
                .creation_flags(0x08000000)
                .env("AM_PROGRAM", &self.app)
                .env("AM_STAGE", self.stage.path())
                .env("AM_PARENT", pid)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    include_str!("install.ps1"),
                ]);
            Ok(command)
        }
        #[cfg(not(windows))]
        {
            let mut command = Command::new("/bin/sh");
            command
                .args(["-c", include_str!("install.sh"), "update", &pid])
                .arg(&self.app)
                .arg(self.stage.path());
            Ok(command)
        }
    }

    pub(super) fn launch(self) -> io::Result<()> {
        self.helper(std::process::id())?.spawn()?;
        // The helper now owns the directory, including any rollback copy.
        let _ = self.stage.keep();
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn bundle(path: &Path, script: &str) {
        let bin = path.join("Contents/MacOS");
        fs::create_dir_all(&bin).unwrap();
        let program = bin.join("apple-music-rust");
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn the_program_is_replaced_or_left_as_it_was() {
        for (replacement, expected) in [
            (None, "old"),
            (Some("exit 1"), "old"),
            (Some("echo new > result; exec /bin/sleep 5"), "new"),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let app = folder.path().join("Player's Music.app");
            let staging = tempfile::tempdir_in(folder.path()).unwrap();
            let stage = staging.path().to_owned();
            bundle(&app, "echo old > result");
            if let Some(script) = replacement {
                bundle(&stage.join("Apple Music Rust.app"), script);
            }
            let prepared = Prepared {
                app: app.clone(),
                stage: staging,
            };
            let status = prepared
                .helper(99999999)
                .unwrap()
                .current_dir(folder.path())
                .status()
                .unwrap();
            assert!(status.success());
            assert!(!stage.exists());
            assert_eq!(
                fs::read_to_string(folder.path().join("result"))
                    .unwrap()
                    .trim(),
                expected
            );
            let program = fs::read_to_string(app.join("Contents/MacOS/apple-music-rust")).unwrap();
            assert!(program.contains(expected));
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn the_program_is_replaced_or_left_as_it_was() {
    // Use disposable executables, never the running test binary or installed app.
    let original =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\hostname.exe");
    for succeeds in [false, true] {
        // Rollback starts the original asynchronously. Never overwrite an
        // executable that the other case may still be running.
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Player's Music.exe");
        let source = folder.path().join("fixture.rs");
        let package = folder.path().join("package.exe");
        std::fs::copy(&original, &app).unwrap();
        let seconds = if succeeds { 5 } else { 0 };
        std::fs::write(
            &source,
            format!(
                "fn main() {{ std::thread::sleep(std::time::Duration::from_secs({seconds})); }}"
            ),
        )
        .unwrap();
        assert!(Command::new("rustc")
            .arg(&source)
            .arg("-o")
            .arg(&package)
            .status()
            .unwrap()
            .success());
        let prepared = Prepared::new(&app, &package).unwrap();
        // A pinned shortcut can be lost even if its target is absent only
        // briefly. Watch both the forward swap and the rollback.
        let mut helper = prepared.helper(99999999).unwrap().spawn().unwrap();
        let mut missing = false;
        let status = loop {
            if let Some(status) = helper.try_wait().unwrap() {
                break status;
            }
            missing |= !app.try_exists().unwrap();
        };
        assert!(status.success());
        assert!(
            !missing,
            "the shortcut target disappeared during the update"
        );
        assert!(!prepared.stage.path().exists());
        // The helper exits before the relaunched process. Wait for Windows
        // to release its image lock so the temporary directory can be removed.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match std::fs::OpenOptions::new().write(true).open(&app) {
                Ok(_) => break,
                Err(e)
                    if matches!(e.raw_os_error(), Some(5 | 32))
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => panic!("test executable was not released: {e}"),
            }
        }
        assert_eq!(
            std::fs::read(&app).unwrap() == std::fs::read(&package).unwrap(),
            succeeds
        );
        if !succeeds {
            assert!(std::fs::read(&app).unwrap() == std::fs::read(&original).unwrap());
        }
    }
}

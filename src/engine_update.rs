//! Keeps the desktop yt-dlp current between app releases.
//!
//! Sites change weekly and an old yt-dlp simply stops working on them. The
//! bundled copy sits inside a signed, read-only app, so the update happens on
//! a copy in the app's data folder, by yt-dlp's own updater, which checks the
//! download against the release's published checksums.

use crate::{binary_manager, proc};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, Runtime};

/// Names the app version the copy was made under: a newer app may bundle a
/// newer yt-dlp than the copy, which must then not shadow it.
const MARKER: &str = "app-version";

fn folder<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("engine"))
}

fn usable_copy(folder: &Path, name: &std::ffi::OsStr, app_version: &str) -> Option<PathBuf> {
    let marker = std::fs::read_to_string(folder.join(MARKER)).ok()?;
    let copy = folder.join(name);
    (marker.trim() == app_version && copy.is_file()).then_some(copy)
}

/// The updated yt-dlp if there is one for this app version, else `bundled`.
pub fn preferred<R: Runtime>(app: &AppHandle<R>, bundled: PathBuf) -> PathBuf {
    let version = app.package_info().version.to_string();
    folder(app)
        .zip(bundled.file_name())
        .and_then(|(dir, name)| usable_copy(&dir, name, &version))
        .unwrap_or(bundled)
}

fn run(cmd: &mut Command) -> Result<String, String> {
    let out = proc::hide_console(cmd).output().map_err(|e| format!("Could not start yt-dlp: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    Err(crate::engine::concise_error(&String::from_utf8_lossy(&out.stderr)))
}

/// Updates yt-dlp and returns the version now in use. Blocking.
///
/// The work happens on a staged copy that must start and report a version
/// before it replaces the one in use, so a bad download changes nothing.
pub fn update<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    // The weekly refresh and the button in Settings share one staging folder.
    static RUNNING: Mutex<()> = Mutex::new(());
    let Ok(_running) = RUNNING.try_lock() else {
        return Err("An update is already running".into());
    };
    let paths = binary_manager::resolve_paths(app)?;
    binary_manager::ensure_executable(&paths)?;
    let dir = folder(app).ok_or("The app has no data folder")?;
    let name = paths.yt_dlp.file_name().ok_or("yt-dlp has no file name")?;
    let staging = dir.join("staging");
    let staged = staging.join(name);
    let io = |e: std::io::Error| format!("Could not prepare the update: {e}");

    std::fs::create_dir_all(&staging).map_err(io)?;
    std::fs::copy(&paths.yt_dlp, &staged).map_err(io)?;

    let mut updater = Command::new(&staged);
    binary_manager::augment_path_env(&mut updater, &paths.dir);
    run(updater.args(["--update-to", "stable"]))?;
    let version = run(Command::new(&staged).arg("--version"))?;

    std::fs::rename(&staged, dir.join(name)).map_err(|e| format!("Could not install the update: {e}"))?;
    std::fs::write(dir.join(MARKER), app.package_info().version.to_string()).map_err(io)?;
    if let Err(e) = std::fs::remove_dir_all(&staging) {
        eprintln!("engine update: could not clear {}: {e}", staging.display());
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_from_another_app_version_is_ignored() {
        let dir = std::env::temp_dir().join(format!("udl-engine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = std::ffi::OsStr::new("yt-dlp");
        assert_eq!(usable_copy(&dir, name, "4.1.0"), None);
        std::fs::write(dir.join("yt-dlp"), b"x").unwrap();
        std::fs::write(dir.join(MARKER), "4.1.0").unwrap();
        assert_eq!(usable_copy(&dir, name, "4.1.0"), Some(dir.join("yt-dlp")));
        assert_eq!(usable_copy(&dir, name, "4.2.0"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

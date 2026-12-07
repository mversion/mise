//! Android app updates from the Mise server.
//!
//! The build script's `-Publish` puts `latest.json` and `mise-<versionCode>.apk`
//! on the server. The page compares `latest.json` with the installed version
//! (from the Android plugin), and on "Update" this downloads the APK into the
//! cache folder, checks its sha256, and hands the path back for the plugin to
//! open Android's installer.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::sync::server_url;

/// Public builds take updates from the GitHub releases.
const GITHUB_RELEASES: &str = "https://github.com/mversion/mise/releases/latest/download";

/// Where a release file lives: the household server (`/app/<platform>/`), or
/// GitHub for public builds (`latest-<platform>.json` and the files it names).
pub fn release_url(app: &AppHandle, platform: &str, file: &str) -> String {
    let server = server_url(app);
    if !server.is_empty() {
        format!("{server}/app/{platform}/{file}")
    } else if file == "latest.json" {
        format!("{GITHUB_RELEASES}/latest-{platform}.json")
    } else {
        format!("{GITHUB_RELEASES}/{file}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Release {
    pub version_code: i64,
    pub version_name: String,
    pub file: String,
    pub sha256: String,
    pub size: u64,
    pub built: String,
}

fn client(timeout: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout))
        .user_agent("Mise")
        .build()
        .map_err(|e| e.to_string())
}

/// The newest published Android build, or None if nothing is published yet.
#[tauri::command]
pub async fn latest_release(app: AppHandle) -> Result<Option<Release>, String> {
    let url = release_url(&app, "android", "latest.json");
    let resp = client(15)?.get(url).send().await.map_err(|e| e.to_string())?;
    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("update check failed ({})", resp.status()));
    }
    resp.json::<Release>().await.map(Some).map_err(|e| e.to_string())
}

/// Download a release into the cache folder and verify it. Returns the file path.
#[tauri::command]
pub async fn download_release(app: AppHandle, release: Release) -> Result<String, String> {
    let ok_name = release.file.starts_with("mise-")
        && release.file.ends_with(".apk")
        && release.file.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if !ok_name || release.sha256.len() != 64 {
        return Err("The update's details look wrong; not downloading it.".into());
    }
    let url = release_url(&app, "android", &release.file);
    let resp = client(600)?.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("download failed ({})", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let got = hex::encode(Sha256::digest(&bytes));
    if !got.eq_ignore_ascii_case(&release.sha256) {
        return Err("The download didn't match its checksum; try again.".into());
    }
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Only ever keep the one being installed.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let path = dir.join(&release.file);
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------------------
// Windows updates: Tauri's updater plugin. `build-windows.ps1 -Publish` puts
// the signed NSIS installer and `latest.json` under `/app/windows/` on the
// server; the plugin checks the signature against the public key in
// tauri.conf.json before running the installer.

#[derive(Debug, Clone, Serialize)]
pub struct DesktopUpdate {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
}

#[cfg(desktop)]
async fn desktop_check(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let url: tauri::Url = release_url(app, "windows", "latest.json")
        .parse()
        .map_err(|e| format!("bad server address: {e}"))?;
    app.updater_builder()
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())
}

/// Is a newer Windows build published? None when up to date (or on Android).
#[tauri::command]
pub async fn desktop_update_check(app: AppHandle) -> Result<Option<DesktopUpdate>, String> {
    #[cfg(desktop)]
    {
        Ok(desktop_check(&app).await?.map(|u| DesktopUpdate {
            version: u.version.clone(),
            current: u.current_version.clone(),
            notes: u.body.clone(),
        }))
    }
    #[cfg(mobile)]
    {
        let _ = app;
        Ok(None)
    }
}

/// Download, verify and run the installer. On Windows the app closes while
/// the installer runs and the installer opens it again afterwards. Progress
/// goes out as `update-progress` events: { done, total }.
#[tauri::command]
pub async fn desktop_update_install(app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri::Emitter;
        let Some(update) = desktop_check(&app).await? else {
            return Err("Already up to date.".into());
        };
        let mut done: u64 = 0;
        let progress = app.clone();
        update
            .download_and_install(
                move |chunk, total| {
                    done += chunk as u64;
                    let _ = progress.emit("update-progress", serde_json::json!({ "done": done, "total": total }));
                },
                || {},
            )
            .await
            .map_err(|e| e.to_string())
    }
    #[cfg(mobile)]
    {
        let _ = app;
        Err("not on this platform".into())
    }
}

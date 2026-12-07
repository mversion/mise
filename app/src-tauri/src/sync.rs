//! Talks to the Mise server: sign-in, two-way recipe sync, photos.
//!
//! Every device keeps its own full copy (works offline). A sync sends the
//! local changes the server hasn't seen, takes back everything changed since
//! the last sync, and moves photos both ways. Newest edit wins.

use std::path::PathBuf;
use std::time::Duration;

use mise_core::{LoginResponse, ServerConfig, SyncRequest, SyncResponse, UserInfo};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::db::now_ms;

/// The household server this build syncs with, set at build time
/// (`MISE_SERVER`, by the build scripts). Public builds have none: they sync
/// over the home Wi-Fi only (see `lan.rs`).
pub const BUILD_SERVER: Option<&str> = option_env!("MISE_SERVER");

#[derive(Debug, Clone, Serialize, Default)]
pub struct SyncStatus {
    pub signed_in: bool,
    pub server: String,
    pub email: String,
    pub name: String,
    /// "idle", "syncing", "ok", "offline", "error", "signed_out"
    pub state: String,
    pub message: String,
    pub last_sync: i64,
    /// Recipes that came in during the last sync.
    pub pulled: usize,
    pub household: Vec<UserInfo>,
    /// This build can sign in to a server (household builds).
    pub server_build: bool,
}

pub struct Syncer {
    http: reqwest::Client,
    lock: tokio::sync::Mutex<()>,
    pub kick: tokio::sync::Notify,
    status: std::sync::Mutex<SyncStatus>,
}

impl Syncer {
    pub fn new() -> Syncer {
        Syncer {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .user_agent("Mise")
                .build()
                .expect("http client"),
            lock: tokio::sync::Mutex::new(()),
            kick: tokio::sync::Notify::new(),
            status: std::sync::Mutex::new(SyncStatus { state: "idle".into(), ..Default::default() }),
        }
    }
}

fn meta(app: &AppHandle, key: &str) -> String {
    app.state::<AppState>().db.meta(key).ok().flatten().unwrap_or_default()
}

fn set_meta(app: &AppHandle, key: &str, value: &str) {
    let _ = app.state::<AppState>().db.set_meta(key, value);
}

/// The server to sync with; empty in public builds.
pub fn server_url(app: &AppHandle) -> String {
    let Some(default) = BUILD_SERVER.filter(|s| !s.is_empty()) else { return String::new() };
    let s = meta(app, "server_url");
    if s.is_empty() { default.to_string() } else { s.trim_end_matches('/').to_string() }
}

pub fn status(app: &AppHandle) -> SyncStatus {
    let syncer = app.state::<Syncer>();
    let mut s = syncer.status.lock().unwrap().clone();
    s.signed_in = !meta(app, "token").is_empty();
    s.server = server_url(app);
    s.email = meta(app, "user_email");
    s.name = meta(app, "user_name");
    s.last_sync = meta(app, "last_sync").parse().unwrap_or(0);
    s.household = serde_json::from_str(&meta(app, "household")).unwrap_or_default();
    s.server_build = !s.server.is_empty();
    if !s.signed_in {
        s.state = "signed_out".into();
    }
    s
}

fn publish(app: &AppHandle, state: &str, message: &str, pulled: usize) {
    {
        let syncer = app.state::<Syncer>();
        let mut s = syncer.status.lock().unwrap();
        s.state = state.into();
        s.message = message.into();
        s.pulled = pulled;
    }
    let _ = app.emit("sync", status(app));
}

fn err_text(e: reqwest::Error) -> String {
    if e.is_connect() || e.is_timeout() { "Can't reach the server".into() } else { e.to_string() }
}

async fn api_error(resp: reqwest::Response) -> String {
    let code = resp.status();
    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    body["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("server said {code}"))
}

pub async fn server_config(app: &AppHandle) -> Result<ServerConfig, String> {
    if server_url(app).is_empty() {
        return Err("This build syncs over Wi-Fi only.".into());
    }
    let syncer = app.state::<Syncer>();
    let resp = syncer.http.get(format!("{}/api/config", server_url(app))).send().await.map_err(err_text)?;
    if !resp.status().is_success() {
        return Err(api_error(resp).await);
    }
    resp.json().await.map_err(|e| e.to_string())
}

async fn finish_login(app: &AppHandle, resp: reqwest::Response) -> Result<SyncStatus, String> {
    if !resp.status().is_success() {
        return Err(api_error(resp).await);
    }
    let login: LoginResponse = resp.json().await.map_err(|e| e.to_string())?;
    let previous = meta(app, "user_email");
    set_meta(app, "token", &login.token);
    set_meta(app, "user_email", &login.user.email);
    set_meta(app, "user_name", &login.user.name);
    if previous != login.user.email {
        // Different account (or first sign-in): fetch everything.
        set_meta(app, "last_seq", "0");
        if !previous.is_empty() {
            // Someone else's hearts: theirs come from the server.
            let _ = app.state::<AppState>().db.clear_favourites();
        }
    }
    app.state::<Syncer>().kick.notify_one();
    Ok(status(app))
}

pub async fn login_google(app: &AppHandle, id_token: String) -> Result<SyncStatus, String> {
    let syncer = app.state::<Syncer>();
    let resp = syncer
        .http
        .post(format!("{}/api/auth/google", server_url(app)))
        .json(&serde_json::json!({ "id_token": id_token }))
        .send()
        .await
        .map_err(err_text)?;
    finish_login(app, resp).await
}

pub async fn login_dev(app: &AppHandle, email: String) -> Result<SyncStatus, String> {
    let syncer = app.state::<Syncer>();
    let resp = syncer
        .http
        .post(format!("{}/api/auth/dev", server_url(app)))
        .json(&serde_json::json!({ "email": email }))
        .send()
        .await
        .map_err(err_text)?;
    finish_login(app, resp).await
}

pub async fn sign_out(app: &AppHandle) -> SyncStatus {
    let token = meta(app, "token");
    if !token.is_empty() {
        let syncer = app.state::<Syncer>();
        let _ = syncer.http.post(format!("{}/api/auth/logout", server_url(app))).bearer_auth(&token).send().await;
    }
    set_meta(app, "token", "");
    publish(app, "signed_out", "", 0);
    status(app)
}

/// One full sync. Safe to call any time; concurrent calls wait their turn.
pub async fn sync_now(app: &AppHandle) -> Result<SyncStatus, String> {
    let syncer = app.state::<Syncer>();
    let _guard = syncer.lock.lock().await;
    let token = meta(app, "token");
    if token.is_empty() || server_url(app).is_empty() {
        publish(app, "signed_out", "", 0);
        return Ok(status(app));
    }
    publish(app, "syncing", "", 0);
    match run(app, &token).await {
        Ok(pulled) => {
            set_meta(app, "last_sync", &now_ms().to_string());
            publish(app, "ok", "", pulled);
            Ok(status(app))
        }
        Err(SyncError::SignedOut(m)) => {
            set_meta(app, "token", "");
            publish(app, "signed_out", &m, 0);
            Err(m)
        }
        Err(SyncError::Offline(m)) => {
            publish(app, "offline", &m, 0);
            Err(m)
        }
        Err(SyncError::Other(m)) => {
            publish(app, "error", &m, 0);
            Err(m)
        }
    }
}

enum SyncError {
    SignedOut(String),
    Offline(String),
    Other(String),
}

impl From<reqwest::Error> for SyncError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() || e.is_timeout() { SyncError::Offline(err_text(e)) } else { SyncError::Other(e.to_string()) }
    }
}

impl From<rusqlite::Error> for SyncError {
    fn from(e: rusqlite::Error) -> Self {
        SyncError::Other(e.to_string())
    }
}

async fn check(resp: reqwest::Response) -> Result<reqwest::Response, SyncError> {
    match resp.status().as_u16() {
        200..=299 => Ok(resp),
        401 | 403 => Err(SyncError::SignedOut(api_error(resp).await)),
        _ => Err(SyncError::Other(api_error(resp).await)),
    }
}

async fn run(app: &AppHandle, token: &str) -> Result<usize, SyncError> {
    let state = app.state::<AppState>();
    let syncer = app.state::<Syncer>();
    let base = server_url(app);
    let since: i64 = meta(app, "last_seq").parse().unwrap_or(0);

    let changes = state.db.dirty_changes()?;
    let sent: Vec<(String, i64)> = changes.iter().map(|c| (c.id.clone(), c.updated_at)).collect();
    let favourites = state.db.dirty_favourites()?;
    let request = SyncRequest { since, changes, favourites: favourites.clone() };
    let resp = syncer.http.post(format!("{base}/api/sync")).bearer_auth(token).json(&request).send().await?;
    let resp: SyncResponse = check(resp).await?.json().await?;

    for (id, at) in &sent {
        state.db.mark_clean(id, *at)?;
    }
    let mut pulled = 0;
    for ch in &resp.changes {
        if state.db.apply_remote(ch)? {
            pulled += 1;
        }
    }
    set_meta(app, "last_seq", &resp.seq.to_string());
    pulled += state.db.apply_favourites(&favourites, &resp.favourites)?;

    // Who's in the household, for "added by" on recipes.
    if let Ok(r) = syncer.http.get(format!("{base}/api/household")).bearer_auth(token).send().await {
        if let Ok(users) = r.json::<Vec<UserInfo>>().await {
            set_meta(app, "household", &serde_json::to_string(&users).unwrap_or_default());
        }
    }

    sync_photos(app, token, &base, &state.media).await?;
    Ok(pulled)
}

async fn sync_photos(app: &AppHandle, token: &str, base: &str, media: &PathBuf) -> Result<(), SyncError> {
    let state = app.state::<AppState>();
    let syncer = app.state::<Syncer>();
    for name in state.db.photos()? {
        if name.contains(['/', '\\']) || name.starts_with('.') {
            continue;
        }
        let path = media.join(&name);
        let url = format!("{base}/api/media/{name}");
        if path.exists() {
            if state.db.media_uploaded(&name)? {
                continue;
            }
            let head = syncer.http.head(&url).bearer_auth(token).send().await?;
            if !head.status().is_success() {
                let bytes = tokio::fs::read(&path).await.map_err(|e| SyncError::Other(e.to_string()))?;
                check(syncer.http.put(&url).bearer_auth(token).body(bytes).send().await?).await?;
            }
            state.db.set_media_uploaded(&name)?;
        } else {
            let resp = syncer.http.get(&url).bearer_auth(token).send().await?;
            if resp.status().is_success() {
                let bytes = resp.bytes().await?;
                let tmp = media.join(format!(".{name}.part"));
                tokio::fs::write(&tmp, &bytes).await.map_err(|e| SyncError::Other(e.to_string()))?;
                tokio::fs::rename(&tmp, &path).await.map_err(|e| SyncError::Other(e.to_string()))?;
                state.db.set_media_uploaded(&name)?;
            }
        }
    }
    Ok(())
}

/// Background loop: sync shortly after local changes, and every 30 seconds.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        loop {
            if !meta(&app, "token").is_empty() {
                let _ = sync_now(&app).await;
            }
            let syncer = app.state::<Syncer>();
            tokio::select! {
                _ = syncer.kick.notified() => tokio::time::sleep(Duration::from_millis(1500)).await,
                _ = tokio::time::sleep(Duration::from_secs(30)) => {}
            }
        }
    });
}

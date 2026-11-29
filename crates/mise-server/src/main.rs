//! Mise sync server.
//!
//! Environment:
//!   MISE_DATA                  data folder (default ./data): mise.db and media/
//!   MISE_PORT                  default 8095
//!   MISE_ALLOWED_EMAILS        comma-separated Google accounts allowed in
//!   MISE_GOOGLE_WEB_CLIENT_ID  OAuth "Web application" client (Android sign-in audience)
//!   MISE_GOOGLE_DESKTOP_CLIENT_ID / MISE_GOOGLE_DESKTOP_CLIENT_SECRET  OAuth "Desktop app" client (Windows)
//!   MISE_DEV_LOGIN=1           allow /api/auth/dev (local testing only, never in production)

mod store;

use std::path::PathBuf;
use std::sync::Arc;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, FromRequestParts, Path, State},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use mise_core::{LoginResponse, ServerConfig, SyncRequest, SyncResponse, UserInfo};
use serde::Deserialize;
use store::Store;

struct App {
    store: Store,
    media: PathBuf,
    /// Published Android builds: latest.json plus mise-<versionCode>.apk files.
    releases: PathBuf,
    allowed: Vec<String>,
    config: ServerConfig,
    http: reqwest::Client,
}

type Shared = Arc<App>;

#[derive(Debug)]
struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        tracing::error!("database: {e}");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
    }
}

fn bad(code: StatusCode, msg: impl Into<String>) -> ApiError {
    ApiError(code, msg.into())
}

/// The signed-in user, from `Authorization: Bearer <token>`.
struct Authed {
    email: String,
    token: String,
}

impl FromRequestParts<Shared> for Authed {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| bad(StatusCode::UNAUTHORIZED, "sign in first"))?
            .to_string();
        let email = app.store.session_email(&token)?.ok_or_else(|| bad(StatusCode::UNAUTHORIZED, "session expired, sign in again"))?;
        if !app.allowed.contains(&email) {
            return Err(bad(StatusCode::FORBIDDEN, "this account isn't allowed in"));
        }
        Ok(Authed { email, token })
    }
}

async fn health() -> &'static str {
    "ok"
}

async fn config(State(app): State<Shared>) -> Json<ServerConfig> {
    Json(app.config.clone())
}

#[derive(Deserialize)]
struct GoogleLogin {
    id_token: String,
}

/// Claims from Google's tokeninfo endpoint (it checks the signature and expiry).
#[derive(Deserialize)]
struct TokenInfo {
    aud: String,
    iss: String,
    email: Option<String>,
    email_verified: Option<String>,
    name: Option<String>,
    picture: Option<String>,
}

async fn login_google(State(app): State<Shared>, Json(body): Json<GoogleLogin>) -> Result<Json<LoginResponse>, ApiError> {
    // A JWT is base64url parts joined by dots: safe to put in a URL as is.
    let t = body.id_token.trim();
    if t.is_empty() || t.len() > 4096 || !t.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err(bad(StatusCode::BAD_REQUEST, "that isn't a Google ID token"));
    }
    let resp = app
        .http
        .get(format!("https://oauth2.googleapis.com/tokeninfo?id_token={t}"))
        .send()
        .await
        .map_err(|e| bad(StatusCode::BAD_GATEWAY, format!("couldn't reach Google: {e}")))?;
    if !resp.status().is_success() {
        return Err(bad(StatusCode::UNAUTHORIZED, "Google didn't accept that sign-in"));
    }
    let info: TokenInfo = resp.json().await.map_err(|_| bad(StatusCode::UNAUTHORIZED, "unexpected answer from Google"))?;
    let audiences = [&app.config.google_web_client_id, &app.config.google_desktop_client_id];
    if !audiences.iter().any(|a| !a.is_empty() && **a == info.aud) {
        return Err(bad(StatusCode::UNAUTHORIZED, "sign-in was for a different app"));
    }
    if info.iss != "accounts.google.com" && info.iss != "https://accounts.google.com" {
        return Err(bad(StatusCode::UNAUTHORIZED, "not a Google sign-in"));
    }
    let email = info.email.unwrap_or_default().to_lowercase();
    if info.email_verified.as_deref() != Some("true") || email.is_empty() {
        return Err(bad(StatusCode::UNAUTHORIZED, "Google account email isn't verified"));
    }
    finish_login(&app, UserInfo { email, name: info.name.unwrap_or_default(), picture: info.picture.unwrap_or_default() })
}

#[derive(Deserialize)]
struct DevLogin {
    email: String,
}

async fn login_dev(State(app): State<Shared>, Json(body): Json<DevLogin>) -> Result<Json<LoginResponse>, ApiError> {
    if !app.config.dev_login {
        return Err(bad(StatusCode::NOT_FOUND, "not found"));
    }
    let email = body.email.trim().to_lowercase();
    finish_login(&app, UserInfo { name: email.split('@').next().unwrap_or("").to_string(), email, picture: String::new() })
}

fn finish_login(app: &App, user: UserInfo) -> Result<Json<LoginResponse>, ApiError> {
    if !app.allowed.contains(&user.email) {
        tracing::warn!("sign-in refused for an account not on the list");
        return Err(bad(StatusCode::FORBIDDEN, "this Google account isn't allowed in"));
    }
    app.store.upsert_user(&user)?;
    let token = app.store.new_session(&user.email)?;
    tracing::info!("signed in: {}", user.email);
    Ok(Json(LoginResponse { token, user }))
}

async fn me(State(app): State<Shared>, a: Authed) -> Result<Json<UserInfo>, ApiError> {
    let u = app.store.user(&a.email)?.unwrap_or(UserInfo { email: a.email, ..Default::default() });
    Ok(Json(u))
}

/// Everyone in the household who has signed in at least once.
async fn household(State(app): State<Shared>, _a: Authed) -> Result<Json<Vec<UserInfo>>, ApiError> {
    let users = app.store.users()?.into_iter().filter(|u| app.allowed.contains(&u.email)).collect();
    Ok(Json(users))
}

async fn logout(State(app): State<Shared>, a: Authed) -> Result<StatusCode, ApiError> {
    app.store.end_session(&a.token)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sync(State(app): State<Shared>, a: Authed, Json(req): Json<SyncRequest>) -> Result<Json<SyncResponse>, ApiError> {
    let pushed = req.changes.len();
    let (seq, changes) = app.store.sync(&a.email, req.since, req.changes)?;
    if pushed > 0 || !changes.is_empty() {
        tracing::info!("sync {}: {pushed} in, {} out, seq {seq}", a.email, changes.len());
    }
    let favourites = app.store.sync_favourites(&a.email, req.favourites)?;
    Ok(Json(SyncResponse { seq, changes, favourites }))
}

/// Photo names are generated by the apps: a uuid plus an image extension.
fn media_name_ok(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    (8..=64).contains(&stem.len())
        && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && ["jpg", "jpeg", "png", "webp", "gif", "avif"].contains(&ext)
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        _ => "image/jpeg",
    }
}

async fn media_put(State(app): State<Shared>, a: Authed, Path(name): Path<String>, body: Bytes) -> Result<StatusCode, ApiError> {
    if !media_name_ok(&name) {
        return Err(bad(StatusCode::BAD_REQUEST, "bad file name"));
    }
    if body.is_empty() {
        return Err(bad(StatusCode::BAD_REQUEST, "empty file"));
    }
    let path = app.media.join(&name);
    if !path.exists() {
        let tmp = app.media.join(format!(".{name}.part"));
        tokio::fs::write(&tmp, &body).await.map_err(|e| bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        tokio::fs::rename(&tmp, &path).await.map_err(|e| bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        app.store.add_media(&name, &a.email, body.len())?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn media_get(State(app): State<Shared>, _a: Authed, Path(name): Path<String>) -> Result<Response, ApiError> {
    if !media_name_ok(&name) {
        return Err(bad(StatusCode::BAD_REQUEST, "bad file name"));
    }
    match tokio::fs::read(app.media.join(&name)).await {
        Ok(bytes) => Ok(([(header::CONTENT_TYPE, content_type(&name)), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], bytes).into_response()),
        Err(_) => Err(bad(StatusCode::NOT_FOUND, "no such photo")),
    }
}

async fn media_head(State(app): State<Shared>, _a: Authed, Path(name): Path<String>) -> StatusCode {
    if media_name_ok(&name) && app.media.join(&name).exists() { StatusCode::OK } else { StatusCode::NOT_FOUND }
}

/// App updates for the phones (`android`) and the PC (`windows`). Public on
/// purpose: apps check before anyone signs in, and the files hold nothing
/// secret (APKs are checked against the sha256 in latest.json, Windows
/// installers against the updater signature).
async fn app_release(State(app): State<Shared>, Path((platform, file)): Path<(String, String)>) -> Result<Response, ApiError> {
    let release_file = |prefix: &str, suffix: &str, extra: char| {
        file.strip_prefix(prefix)
            .and_then(|f| f.strip_suffix(suffix))
            .is_some_and(|v| !v.is_empty() && !v.contains("..") && v.chars().all(|c| c.is_ascii_digit() || c == extra))
    };
    let mime = match (platform.as_str(), file.as_str()) {
        ("android" | "windows", "latest.json") => Some("application/json"),
        ("android", _) if release_file("mise-", ".apk", '0') => Some("application/vnd.android.package-archive"),
        ("windows", _) if release_file("mise-setup-", ".exe", '.') => Some("application/vnd.microsoft.portable-executable"),
        _ => None,
    };
    let Some(mime) = mime else {
        return Err(bad(StatusCode::NOT_FOUND, "not found"));
    };
    match tokio::fs::read(app.releases.join(&platform).join(&file)).await {
        Ok(bytes) => Ok(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, if file == "latest.json" { "no-cache" } else { "public, max-age=31536000, immutable" })], bytes).into_response()),
        Err(_) => Err(bad(StatusCode::NOT_FOUND, "no release published yet")),
    }
}

fn router(app: Shared) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/config", get(config))
        .route("/api/auth/google", post(login_google))
        .route("/api/auth/dev", post(login_dev))
        .route("/api/auth/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/household", get(household))
        .route("/api/sync", post(sync).layer(DefaultBodyLimit::max(32 * 1024 * 1024)))
        .route("/app/{platform}/{file}", get(app_release))
        .route("/api/media/{name}", get(media_get).put(media_put).head(media_head).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(app)
}

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_default().trim().to_string()
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=warn".into()))
        .init();

    let data = PathBuf::from(std::env::var("MISE_DATA").unwrap_or_else(|_| "data".into()));
    let media = data.join("media");
    std::fs::create_dir_all(&media).expect("create data folder");
    let store = Store::open(&data.join("mise.db")).expect("open database");
    let releases = data.join("app");
    for platform in ["android", "windows"] {
        std::fs::create_dir_all(releases.join(platform)).expect("create releases folder");
    }

    let allowed: Vec<String> = env("MISE_ALLOWED_EMAILS").split(',').map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect();
    let config = ServerConfig {
        google_web_client_id: env("MISE_GOOGLE_WEB_CLIENT_ID"),
        google_desktop_client_id: env("MISE_GOOGLE_DESKTOP_CLIENT_ID"),
        google_desktop_client_secret: env("MISE_GOOGLE_DESKTOP_CLIENT_SECRET"),
        dev_login: env("MISE_DEV_LOGIN") == "1",
    };
    if allowed.is_empty() {
        tracing::warn!("MISE_ALLOWED_EMAILS is empty: nobody can sign in");
    }
    if config.dev_login {
        tracing::warn!("MISE_DEV_LOGIN is on: anyone on the allow-list can sign in without Google");
    }
    tracing::info!("{} account(s) allowed", allowed.len());

    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build().expect("http client");
    let app = Arc::new(App { store, media, releases, allowed, config, http });
    let port: u16 = std::env::var("MISE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8095);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await.expect("bind port");
    tracing::info!("listening on :{port}");
    axum::serve(listener, router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_app(dev: bool) -> (Router, tempdir::Dir) {
        let dir = tempdir::Dir::new();
        let media = dir.0.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let app = Arc::new(App {
            store: Store::open(&dir.0.join("t.db")).unwrap(),
            releases: dir.0.join("app"),
            media,
            allowed: vec!["me@x.com".into(), "her@x.com".into()],
            config: ServerConfig { dev_login: dev, ..Default::default() },
            http: reqwest::Client::new(),
        });
        (router(app), dir)
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Dir {
                let p = std::env::temp_dir().join(format!("mise-test-{}", uuid::Uuid::new_v4().simple()));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    async fn call(app: &Router, method: &str, uri: &str, token: Option<&str>, body: Option<serde_json::Value>) -> (StatusCode, serde_json::Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        let req = match body {
            Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())).unwrap(),
            None => req.body(Body::empty()).unwrap(),
        };
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
    }

    #[tokio::test]
    async fn dev_login_sync_and_access() {
        let (app, _dir) = test_app(true);
        let (s, _) = call(&app, "GET", "/api/me", None, None).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);

        let (s, _) = call(&app, "POST", "/api/auth/dev", None, Some(serde_json::json!({"email": "stranger@x.com"}))).await;
        assert_eq!(s, StatusCode::FORBIDDEN);

        let (_, me) = call(&app, "POST", "/api/auth/dev", None, Some(serde_json::json!({"email": "Me@x.com"}))).await;
        let t1 = me["token"].as_str().unwrap().to_string();
        let (_, her) = call(&app, "POST", "/api/auth/dev", None, Some(serde_json::json!({"email": "her@x.com"}))).await;
        let t2 = her["token"].as_str().unwrap().to_string();

        let push = serde_json::json!({"since": 0, "changes": [{"id": "r1", "updated_at": 10, "doc": {"id": "r1", "title": "Focaccia"}}]});
        let (s, r) = call(&app, "POST", "/api/sync", Some(&t1), Some(push)).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(r["seq"], 1);

        let (_, r) = call(&app, "POST", "/api/sync", Some(&t2), Some(serde_json::json!({"since": 0}))).await;
        assert_eq!(r["changes"][0]["doc"]["title"], "Focaccia");
        assert_eq!(r["changes"][0]["doc"]["owner"], "me@x.com");
    }

    #[tokio::test]
    async fn dev_login_off_by_default() {
        let (app, _dir) = test_app(false);
        let (s, _) = call(&app, "POST", "/api/auth/dev", None, Some(serde_json::json!({"email": "me@x.com"}))).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn android_release_files() {
        let (app, dir) = test_app(false);
        let (s, _) = call(&app, "GET", "/app/android/latest.json", None, None).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        std::fs::create_dir_all(dir.0.join("app").join("android")).unwrap();
        std::fs::create_dir_all(dir.0.join("app").join("windows")).unwrap();
        std::fs::write(dir.0.join("app").join("android").join("latest.json"), r#"{"version_code":5}"#).unwrap();
        let (s, v) = call(&app, "GET", "/app/android/latest.json", None, None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["version_code"], 5);
        let (s, _) = call(&app, "GET", "/app/android/..%2Fmise.db", None, None).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (s, _) = call(&app, "GET", "/app/android/mise-x.apk", None, None).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        // Windows: installers by version, nothing else.
        let (s, _) = call(&app, "GET", "/app/windows/latest.json", None, None).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        std::fs::write(dir.0.join("app").join("windows").join("latest.json"), r#"{"version":"2026.1129.905"}"#).unwrap();
        let (s, v) = call(&app, "GET", "/app/windows/latest.json", None, None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["version"], "2026.1129.905");
        std::fs::write(dir.0.join("app").join("windows").join("mise-setup-2026.1129.905.exe"), b"MZ").unwrap();
        let (s, _) = call(&app, "GET", "/app/windows/mise-setup-2026.1129.905.exe", None, None).await;
        assert_eq!(s, StatusCode::OK);
        for bad_path in ["/app/windows/mise-setup-..exe", "/app/windows/mise-1.apk", "/app/linux/latest.json", "/app/windows/..%2F..%2Fmise.db"] {
            let (s, _) = call(&app, "GET", bad_path, None, None).await;
            assert_eq!(s, StatusCode::NOT_FOUND, "{bad_path}");
        }
    }

    #[test]
    fn media_names() {
        assert!(media_name_ok("0193a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b.jpg"));
        assert!(!media_name_ok("../etc/passwd"));
        assert!(!media_name_ok("x.jpg"));
        assert!(!media_name_ok("0193a1b2c3d4.exe"));
    }
}

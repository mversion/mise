mod db;
mod lan;
mod sync;
mod update;
mod web_import;

use std::path::PathBuf;

use db::{Db, SearchQuery, now_ms};
use mise_core::{Recipe, RecipeSummary, parse_recipe};
use tauri::{Manager, State};

pub struct AppState {
    pub db: Db,
    pub media: PathBuf,
}

/// Starter recipes get fixed ids so they merge across devices instead of doubling up.
const SEED_FOCACCIA: &str = "seed-garlic-focaccia";
const SEED_MARGARITA: &str = "seed-margarita";
/// Old timestamp, so any real edit on any device wins over an untouched starter.
const SEED_TIME: i64 = 1_767_225_600_000;

fn kick(app: &tauri::AppHandle) {
    app.state::<sync::Syncer>().kick.notify_one();
    app.state::<lan::Lan>().kick.notify_one();
}

type Res<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
fn list_recipes(state: State<AppState>, query: SearchQuery) -> Res<Vec<RecipeSummary>> {
    state.db.search(&query).map_err(err)
}

#[tauri::command]
fn get_recipe(state: State<AppState>, id: String) -> Res<Option<Recipe>> {
    // Ingredients are read again from their lines on the way out, so parser
    // fixes reach recipes saved before them.
    Ok(state.db.get(&id).map_err(err)?.map(|mut r| {
        r.reparse_ingredients();
        r
    }))
}

/// Structure pasted text into a draft (not saved).
#[tauri::command]
fn parse_pasted(text: String) -> Recipe {
    Recipe::from_parsed(parse_recipe(&text))
}

/// Save a new or edited recipe. Quantities, timers and temperatures are
/// re-read from the text, so the editor only ever sends words.
#[tauri::command]
fn save_recipe(app: tauri::AppHandle, state: State<AppState>, mut recipe: Recipe) -> Res<Recipe> {
    recipe.reanalyse();
    let now = now_ms();
    if recipe.id.is_empty() {
        recipe.id = uuid::Uuid::now_v7().to_string();
        recipe.created_at = now;
    }
    // Who added it: the server fills this in for signed-in households; on
    // Wi-Fi sync it's this device.
    if recipe.owner.is_empty() && sync::server_url(&app).is_empty() {
        recipe.owner = lan::owner_id(&app);
    }
    recipe.updated_at = now;
    state.db.save(&recipe).map_err(err)?;
    kick(&app);
    Ok(recipe)
}

#[tauri::command]
fn delete_recipe(app: tauri::AppHandle, state: State<AppState>, id: String) -> Res<()> {
    state.db.delete(&id).map_err(err)?;
    kick(&app);
    Ok(())
}

#[tauri::command]
fn set_favourite(app: tauri::AppHandle, state: State<AppState>, id: String, favourite: bool) -> Res<()> {
    // Only this person's list changes; the shared recipe is left alone.
    state.db.set_favourite(&id, favourite).map_err(err)?;
    kick(&app);
    Ok(())
}

#[tauri::command]
fn sync_status(app: tauri::AppHandle) -> sync::SyncStatus {
    sync::status(&app)
}

#[tauri::command]
async fn sync_now(app: tauri::AppHandle) -> Res<sync::SyncStatus> {
    sync::sync_now(&app).await
}

#[tauri::command]
async fn server_config(app: tauri::AppHandle) -> Res<mise_core::ServerConfig> {
    sync::server_config(&app).await
}

#[tauri::command]
fn set_server(app: tauri::AppHandle, state: State<AppState>, url: String) -> Res<sync::SyncStatus> {
    let url = url.trim().trim_end_matches('/').to_string();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("The server address starts with https://".into());
    }
    if url != sync::server_url(&app) {
        // Keep the sign-in: the same server is often reachable at two addresses
        // (home network and public). If the new one doesn't know the session,
        // the next sync signs out by itself. Re-fetch everything either way.
        state.db.set_meta("server_url", &url).map_err(err)?;
        state.db.set_meta("last_seq", "0").map_err(err)?;
        kick(&app);
    }
    Ok(sync::status(&app))
}

#[tauri::command]
async fn login_google(app: tauri::AppHandle, id_token: String) -> Res<sync::SyncStatus> {
    sync::login_google(&app, id_token).await
}

#[tauri::command]
async fn login_dev(app: tauri::AppHandle, email: String) -> Res<sync::SyncStatus> {
    sync::login_dev(&app, email).await
}

#[tauri::command]
async fn sign_out(app: tauri::AppHandle) -> sync::SyncStatus {
    sync::sign_out(&app).await
}

/// Copy a picked image into the app's media folder; returns its file name.
#[tauri::command]
fn import_photo(state: State<AppState>, path: String) -> Res<String> {
    let src = PathBuf::from(&path);
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_lowercase();
    if !["jpg", "jpeg", "png", "webp", "gif", "avif"].contains(&ext.as_str()) {
        return Err("That file isn't a picture Mise can show (jpg, png, webp, gif).".into());
    }
    let name = format!("{}.{ext}", uuid::Uuid::now_v7());
    std::fs::copy(&src, state.media.join(&name)).map_err(err)?;
    Ok(name)
}

/// Save a picture the page read itself (Android's picker gives content links,
/// not file paths). It comes base64-encoded: Android's WebView can't pass raw
/// bytes to the app, only JSON.
#[tauri::command]
fn import_photo_data(state: State<AppState>, ext: String, data: String) -> Res<String> {
    use base64::Engine;
    let ext = ext.trim().to_lowercase();
    let ext = if ext == "jpeg" { "jpg".to_string() } else { ext };
    if !["jpg", "png", "webp", "gif", "avif"].contains(&ext.as_str()) {
        return Err("That file isn't a picture Mise can show (jpg, png, webp, gif).".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| "The picture didn't come through intact.".to_string())?;
    if bytes.is_empty() || bytes.len() > 15 * 1024 * 1024 {
        return Err("Pictures can be up to 15 MB.".into());
    }
    let name = format!("{}.{ext}", uuid::Uuid::now_v7());
    std::fs::write(state.media.join(&name), bytes).map_err(err)?;
    Ok(name)
}

/// Serve recipe photos to the page at `photo://localhost/<name>`
/// (`https://photo.localhost/<name>` on Windows and Android).
///
/// Not Tauri's asset protocol: its folder check canonicalises paths, and on
/// Windows a packaged parent process can redirect AppData, so the photo's real
/// path no longer looks like it's inside the media folder and every request
/// gets 403. This only ever reads a plain file name from the media folder.
fn photo_response(media: &std::path::Path, uri_path: &str) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::{Response, StatusCode, header};
    let name = percent_decode(uri_path.trim_start_matches('/'));
    let ok_name = !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    let file = if ok_name { std::fs::read(media.join(&name)).ok() } else { None };
    match file {
        Some(bytes) => {
            let mime = match name.rsplit('.').next().unwrap_or("") {
                "png" => "image/png",
                "webp" => "image/webp",
                "gif" => "image/gif",
                "avif" => "image/avif",
                _ => "image/jpeg",
            };
            Response::builder()
                .header(header::CONTENT_TYPE, mime)
                .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(bytes)
                .unwrap()
        }
        None => Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap(),
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// Recipe files (.mise): one recipe, with its photo, to send to anyone.

#[derive(serde::Serialize, serde::Deserialize)]
struct RecipeFile {
    /// Always "recipe".
    mise: String,
    version: u32,
    recipe: Recipe,
    photo: Option<FilePhoto>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FilePhoto {
    name: String,
    data: String,
}

fn recipe_file(state: &AppState, id: &str) -> Res<(String, String)> {
    use base64::Engine;
    let mut r = state.db.get(id).map_err(err)?.ok_or("That recipe isn't here any more.")?;
    let photo = r.photo.as_ref().and_then(|name| {
        let bytes = std::fs::read(state.media.join(name)).ok()?;
        Some(FilePhoto { name: name.clone(), data: base64::engine::general_purpose::STANDARD.encode(bytes) })
    });
    r.owner = String::new();
    r.private = false;
    r.favourite = false;
    let file = RecipeFile { mise: "recipe".into(), version: 1, recipe: r.clone(), photo };
    let name: String = r.title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = if name.is_empty() { "Recipe".to_string() } else { name.chars().take(60).collect() };
    Ok((format!("{name}.mise"), serde_json::to_string(&file).map_err(err)?))
}

/// Desktop: write the recipe to a file the person picked.
#[tauri::command]
fn save_recipe_file(state: State<AppState>, id: String, path: String) -> Res<()> {
    let (_, json) = recipe_file(&state, &id)?;
    std::fs::write(path, json).map_err(err)
}

/// Android: write it to the cache folder, to hand to the share sheet.
#[tauri::command]
fn share_recipe_file(app: tauri::AppHandle, state: State<AppState>, id: String) -> Res<String> {
    let (name, json) = recipe_file(&state, &id)?;
    let dir = app.path().app_cache_dir().map_err(err)?.join("share");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(name);
    std::fs::write(&path, json).map_err(err)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Add the recipe in a .mise file as a new recipe here.
#[tauri::command]
fn open_recipe_file(app: tauri::AppHandle, state: State<AppState>, text: String) -> Res<Recipe> {
    use base64::Engine;
    let bad = || "That isn't a Mise recipe file.".to_string();
    let text = text.trim_start_matches(|c: char| c as u32 == 0xFEFF);
    let file: RecipeFile = serde_json::from_str(text).map_err(|_| bad())?;
    if file.mise != "recipe" {
        return Err(bad());
    }
    let mut r = file.recipe;
    r.photo = None;
    if let Some(p) = file.photo {
        let ext = p.name.rsplit('.').next().unwrap_or("").to_lowercase();
        let ext = if ext == "jpeg" { "jpg".to_string() } else { ext };
        let bytes = base64::engine::general_purpose::STANDARD.decode(p.data.trim()).unwrap_or_default();
        if ["jpg", "png", "webp", "gif", "avif"].contains(&ext.as_str()) && !bytes.is_empty() && bytes.len() <= 20 * 1024 * 1024 {
            let name = format!("{}.{ext}", uuid::Uuid::now_v7());
            if std::fs::write(state.media.join(&name), bytes).is_ok() {
                r.photo = Some(name);
            }
        }
    }
    let now = now_ms();
    r.reanalyse();
    r.id = uuid::Uuid::now_v7().to_string();
    r.created_at = now;
    r.updated_at = now;
    r.favourite = false;
    r.private = false;
    r.owner = if sync::server_url(&app).is_empty() { lan::owner_id(&app) } else { String::new() };
    state.db.save(&r).map_err(err)?;
    kick(&app);
    Ok(r)
}

#[tauri::command]
fn lan_status(app: tauri::AppHandle) -> lan::LanStatus {
    lan::status(&app)
}

#[tauri::command]
fn lan_invite(app: tauri::AppHandle, name: String) -> Res<lan::InviteView> {
    lan::invite(&app, &name)
}

#[tauri::command]
async fn lan_join(app: tauri::AppHandle, code: String, name: String) -> Res<lan::JoinResult> {
    lan::join(&app, &code, &name).await
}

#[tauri::command]
fn lan_set_name(app: tauri::AppHandle, name: String) -> Res<lan::LanStatus> {
    lan::set_name(&app, &name)
}

#[tauri::command]
fn lan_leave(app: tauri::AppHandle) -> lan::LanStatus {
    lan::leave(&app)
}

#[tauri::command]
fn lan_forget(app: tauri::AppHandle, id: String) -> lan::LanStatus {
    lan::forget(&app, &id)
}

#[tauri::command]
async fn lan_sync_now(app: tauri::AppHandle) -> lan::LanStatus {
    lan::sync_now(&app).await
}

#[tauri::command]
fn media_dir(state: State<AppState>) -> String {
    state.media.to_string_lossy().into_owned()
}

/// Native Android alarms (android-src/MiseAlarm.kt).
#[cfg(target_os = "android")]
mod alarm {
    use tauri::{
        Manager, Runtime,
        plugin::{Builder, PluginHandle, TauriPlugin},
    };

    pub struct Alarm<R: Runtime>(pub PluginHandle<R>);

    pub fn init<R: Runtime>() -> TauriPlugin<R> {
        Builder::new("alarm")
            .setup(|app, api| {
                let handle = api.register_android_plugin("com.mversion.mise", "AlarmPlugin")?;
                app.manage(Alarm(handle));
                Ok(())
            })
            .build()
    }
}

/// Forwards `cmd` (schedule, cancel, status, openFullScreenSettings) to the
/// Kotlin AlarmPlugin. Desktop has no native alarms; the app notifies itself.
#[tauri::command]
fn alarm(app: tauri::AppHandle, cmd: String, payload: serde_json::Value) -> Res<serde_json::Value> {
    #[cfg(target_os = "android")]
    {
        app.state::<alarm::Alarm<tauri::Wry>>().0.run_mobile_plugin::<serde_json::Value>(&cmd, payload).map_err(err)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, cmd, payload);
        Err("native alarms are Android-only".into())
    }
}

/// First run: start with two real recipes so the app isn't empty.
fn seed(db: &Db) -> rusqlite::Result<()> {
    if db.meta("seeded")?.is_some() || db.count()? > 0 {
        return db.fix_seed_ids(&[(SEED_FOCACCIA, "Garlic focaccia"), (SEED_MARGARITA, "Margarita")], SEED_TIME);
    }
    let mut focaccia = Recipe::from_parsed(parse_recipe(include_str!("../seed/focaccia.txt")));
    for c in &mut focaccia.components {
        if c.ingredients.iter().any(|i| i.item.to_lowercase().contains("butter")) {
            c.name = "Garlic butter".into();
        }
    }
    for s in &mut focaccia.steps {
        if s.section.as_deref().is_some_and(|x| x.starts_with("Ingredients")) {
            s.section = Some("Garlic butter".into());
        }
    }
    focaccia.tags = vec!["bread".into(), "baking".into(), "garlic".into()];
    focaccia.makes = "1 tray".into();
    focaccia.description = "A very wet tray bread, stretched and folded, finished with a confit garlic butter.".into();
    focaccia.source = "OneNote".into();

    let mut margarita = Recipe::from_parsed(parse_recipe(include_str!("../seed/margarita.txt")));
    margarita.tags = vec!["cocktail".into(), "tequila".into(), "shaken".into()];
    margarita.makes = "1 drink".into();
    margarita.source = "OneNote".into();

    for (id, mut r) in [(SEED_MARGARITA, margarita), (SEED_FOCACCIA, focaccia)] {
        r.reanalyse();
        r.id = id.to_string();
        r.created_at = SEED_TIME;
        r.updated_at = SEED_TIME;
        db.save(&r)?;
    }
    db.set_meta("seeded", "1")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_google_auth::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(alarm::init());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    // The store and sync state are set up in a plugin: Tauri initializes plugins
    // before it creates the window, but runs .setup() after. On Android the page
    // can call commands as soon as the window exists (on a Java thread), so state
    // set up in .setup() could be missing when the first command runs.
    let data = tauri::plugin::Builder::<tauri::Wry, ()>::new("mise-data")
        .setup(|app, _api| {
            // MISE_DATA_DIR: a second copy with its own data, for testing sync on one PC.
            let dir = match std::env::var_os("MISE_DATA_DIR") {
                Some(d) => PathBuf::from(d),
                None => app.path().app_data_dir()?,
            };
            let media = dir.join("media");
            std::fs::create_dir_all(&media)?;
            let db = Db::open(&dir.join("mise.db"))?;
            seed(&db)?;
            app.manage(AppState { db, media });
            app.manage(sync::Syncer::new());
            app.manage(lan::Lan::new());
            lan::device_id(app);
            sync::start(app.clone());
            lan::start_if_paired(app);
            Ok(())
        })
        .build();
    builder
        .plugin(data)
        .register_uri_scheme_protocol("photo", |ctx, request| {
            let media = ctx.app_handle().state::<AppState>().media.clone();
            photo_response(&media, request.uri().path())
        })
        .setup(|app| {
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_recipes,
            get_recipe,
            parse_pasted,
            save_recipe,
            delete_recipe,
            set_favourite,
            import_photo,
            import_photo_data,
            media_dir,
            alarm,
            sync_status,
            sync_now,
            server_config,
            set_server,
            login_google,
            login_dev,
            sign_out,
            save_recipe_file,
            share_recipe_file,
            open_recipe_file,
            lan_status,
            lan_invite,
            lan_join,
            lan_set_name,
            lan_leave,
            lan_forget,
            lan_sync_now,
            update::latest_release,
            update::download_release,
            update::desktop_update_check,
            update::desktop_update_install,
            web_import::import_url,
            web_import::open_import_browser
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

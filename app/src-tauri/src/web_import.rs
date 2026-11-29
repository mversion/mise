//! "Add from a link": fetch a recipe page, read its recipe data (see
//! `mise_core::web`) and download its photo into the media folder. The result
//! is a draft for the editor; nothing is saved until the person saves it.

use std::time::Duration;

use mise_core::{Recipe, recipe_from_html};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct Imported {
    pub recipe: Recipe,
    /// Plain-text version, shown next to the editor.
    pub text: String,
}

/// Some sites turn away anything that doesn't look like a browser.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const MAX_PAGE: usize = 10 * 1024 * 1024;
const MAX_PHOTO: usize = 15 * 1024 * 1024;

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())
}

/// "example.com/x" → "https://example.com/x"; anything that isn't a web link is refused.
fn normalise_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    let url = if url.starts_with("http://") || url.starts_with("https://") { url.to_string() } else { format!("https://{url}") };
    let parsed: tauri::Url = url.parse().map_err(|_| "That doesn't look like a web link.".to_string())?;
    if parsed.host_str().is_none_or(|h| !h.contains('.')) {
        return Err("That doesn't look like a web link.".into());
    }
    Ok(parsed.to_string())
}

#[tauri::command]
pub async fn import_url(app: AppHandle, url: String) -> Result<Imported, String> {
    let url = normalise_url(&url)?;
    let http = client()?;
    let resp = http
        .get(&url)
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8")
        .header(reqwest::header::ACCEPT_LANGUAGE, "en-AU,en;q=0.9")
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "The page took too long to open.".to_string() } else { format!("Couldn't open that page ({e}).") })?;
    if !resp.status().is_success() {
        return Err(format!(
            "The site said no ({}). Some sites block apps: open the page, copy the recipe and paste it instead.",
            resp.status().as_u16()
        ));
    }
    let page_url = resp.url().to_string();
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > MAX_PAGE {
        return Err("That page is too big to read.".into());
    }
    let html = String::from_utf8_lossy(&bytes);
    let Some(mut found) = recipe_from_html(&html, &page_url) else {
        return Err("No recipe found on that page. Open it, copy the recipe and paste it instead.".into());
    };
    if let Some(image) = found.image.take() {
        let media = app.state::<AppState>().media.clone();
        // A missing photo isn't worth failing the import over.
        if let Ok(name) = download_photo(&http, &image, &media).await {
            found.recipe.photo = Some(name);
        }
    }
    Ok(Imported { recipe: found.recipe, text: found.text })
}

async fn download_photo(http: &reqwest::Client, url: &str, media: &std::path::Path) -> Result<String, String> {
    let resp = http.get(url).header(reqwest::header::ACCEPT, "image/avif,image/webp,image/*;q=0.8").send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(resp.status().to_string());
    }
    let mime = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let from_url = url.split(['?', '#']).next().unwrap_or("").rsplit('.').next().unwrap_or("").to_lowercase();
    let ext = match (mime.as_str(), from_url.as_str()) {
        (m, _) if m.starts_with("image/jpeg") || m.starts_with("image/jpg") => "jpg",
        (m, _) if m.starts_with("image/png") => "png",
        (m, _) if m.starts_with("image/webp") => "webp",
        (m, _) if m.starts_with("image/gif") => "gif",
        (m, _) if m.starts_with("image/avif") => "avif",
        (_, "jpg" | "jpeg") => "jpg",
        (_, e @ ("png" | "webp" | "gif" | "avif")) => e,
        _ => return Err("not a picture".into()),
    };
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_PHOTO {
        return Err("photo too big".into());
    }
    let name = format!("{}.{ext}", uuid::Uuid::now_v7());
    std::fs::write(media.join(&name), &bytes).map_err(|e| e.to_string())?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::normalise_url;

    #[test]
    fn links() {
        assert_eq!(normalise_url(" www.example.com/r/1 ").unwrap(), "https://www.example.com/r/1");
        assert!(normalise_url("http://example.com").is_ok());
        assert!(normalise_url("hello").is_err());
        assert!(normalise_url("file:///c:/x").is_err());
    }
}

// ---------------------------------------------------------------------------
// Desktop: sites that turn the app away are opened in a Mise browser window
// instead, where the person browses as usual (and answers any "are you
// human" check themselves). A small script on each page looks for the
// recipe data; once it's there it hands it over by navigating to a made-up
// address, which the window catches and cancels. The window has no access
// to the app's commands.

#[cfg(desktop)]
const CLIP_HOST: &str = "mise-clip.invalid";

/// Runs on every page in the import window (top frame only).
#[cfg(desktop)]
const CLIP_SCRIPT: &str = r#"
(function () {
  if (window.top !== window || window.__miseClip) return;
  window.__miseClip = true;
  var sent = false, pill = null, started = Date.now();
  function say(text) {
    try {
      if (!pill) {
        var host = document.createElement('div');
        host.style.cssText = 'position:fixed;left:50%;bottom:18px;transform:translateX(-50%);z-index:2147483647;';
        var root = host.attachShadow({ mode: 'closed' });
        pill = document.createElement('div');
        pill.style.cssText = 'font:600 14px/1.35 system-ui,sans-serif;color:#fff;background:#1f2326;padding:10px 16px;border-radius:999px;box-shadow:0 6px 24px rgba(0,0,0,.25);max-width:80vw;text-align:center;';
        root.appendChild(pill);
        (document.body || document.documentElement).appendChild(host);
      }
      pill.textContent = text;
    } catch (e) {}
  }
  function scan() {
    if (sent) return;
    var blocks = [];
    var nodes = document.querySelectorAll('script[type="application/ld+json"]');
    for (var i = 0; i < nodes.length; i++) {
      var t = nodes[i].textContent || '';
      if (/"@type"\s*:\s*(\[[^\]]*)?"Recipe"/i.test(t)) blocks.push(t);
    }
    if (blocks.length) {
      sent = true;
      say('Mise found the recipe. Bringing it in…');
      var data = JSON.stringify({ url: location.href, blocks: blocks });
      location.href = 'https://__HOST__/?d=' + encodeURIComponent(data);
    } else if (document.readyState === 'complete' && Date.now() - started > 2500) {
      say('Mise: open the recipe itself. It comes in as soon as the page shows it.');
    }
  }
  document.addEventListener('DOMContentLoaded', scan);
  window.addEventListener('load', scan);
  setInterval(scan, 1200);
})();
"#;

#[cfg(desktop)]
#[derive(serde::Deserialize)]
struct Clip {
    url: String,
    blocks: Vec<String>,
}

/// Turn what the page handed over into a draft, with its photo.
#[cfg(desktop)]
async fn from_clip(app: &AppHandle, clip: Clip) -> Result<Imported, String> {
    let html: String = clip.blocks.iter().map(|b| format!("<script type=\"application/ld+json\">{b}</script>")).collect();
    let Some(mut found) = recipe_from_html(&html, &clip.url) else {
        return Err("That page's recipe data couldn't be read. Copy the recipe and paste it instead.".into());
    };
    if let Some(image) = found.image.take() {
        let media = app.state::<AppState>().media.clone();
        if let Ok(name) = download_photo(&client()?, &image, &media).await {
            found.recipe.photo = Some(name);
        }
    }
    Ok(Imported { recipe: found.recipe, text: found.text })
}

/// Open (or reuse) the import window at `url`; with `focus_only`, just bring
/// an open one forward without moving it off its page. The main window hears
/// `import-found` (an Imported), `import-failed` (a message) or
/// `import-closed` (closed without a recipe).
#[tauri::command]
pub async fn open_import_browser(app: AppHandle, url: String, focus_only: Option<bool>) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri::{Emitter, WebviewUrl, WebviewWindowBuilder};
        let url = normalise_url(&url)?;
        let parsed: tauri::Url = url.parse().map_err(|_| "That doesn't look like a web link.".to_string())?;
        if let Some(w) = app.get_webview_window("import") {
            if !focus_only.unwrap_or(false) {
                let _ = w.navigate(parsed);
            }
            let _ = w.unminimize();
            let _ = w.set_focus();
            return Ok(());
        }
        let handle = app.clone();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done_nav = done.clone();
        let window = WebviewWindowBuilder::new(&app, "import", WebviewUrl::External(parsed))
            .title("Mise · find the recipe")
            .inner_size(1100.0, 860.0)
            .min_inner_size(480.0, 480.0)
            .initialization_script(CLIP_SCRIPT.replace("__HOST__", CLIP_HOST))
            .on_navigation(move |nav| {
                if nav.host_str() != Some(CLIP_HOST) {
                    return true;
                }
                let data = nav.query_pairs().find(|(k, _)| k == "d").map(|(_, v)| v.into_owned()).unwrap_or_default();
                if done_nav.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    return false;
                }
                let app = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let result = match serde_json::from_str::<Clip>(&data) {
                        Ok(clip) => from_clip(&app, clip).await,
                        Err(_) => Err("The page's recipe data came through garbled. Copy the recipe and paste it instead.".into()),
                    };
                    match result {
                        Ok(imported) => {
                            let _ = app.emit_to("main", "import-found", &imported);
                        }
                        Err(message) => {
                            let _ = app.emit_to("main", "import-failed", &message);
                        }
                    }
                    if let Some(w) = app.get_webview_window("import") {
                        let _ = w.close();
                    }
                    if let Some(main) = app.get_webview_window("main") {
                        let _ = main.set_focus();
                    }
                });
                false
            })
            .build()
            .map_err(|e| e.to_string())?;
        let app2 = app.clone();
        window.on_window_event(move |e| {
            if let tauri::WindowEvent::Destroyed = e {
                if !done.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = app2.emit_to("main", "import-closed", ());
                }
            }
        });
        Ok(())
    }
    #[cfg(mobile)]
    {
        let _ = (app, url, focus_only);
        Err("Not on this device: open the page, copy the recipe and paste it instead.".into())
    }
}

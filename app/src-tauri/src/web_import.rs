//! "Add from a link": fetch a recipe page, read its recipe data (see
//! `mise_core::web`) and download its photo into the media folder. The result
//! is a draft for the editor; nothing is saved until the person saves it.

use std::time::Duration;

use mise_core::{Recipe, recipe_from_html};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::AppState;

#[derive(Debug, Serialize)]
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

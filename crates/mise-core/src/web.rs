//! Recipes from web pages. Nearly every recipe site embeds the recipe as
//! schema.org JSON-LD (`<script type="application/ld+json">`) for search
//! engines: title, ingredient lines, steps, yield, photo, sometimes a video.
//! This finds that block and turns it into a draft recipe; the app does the
//! fetching (and downloads the photo).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::model::Recipe;
use crate::parse::{Component, Ingredient, Link, ParsedRecipe, parse_ingredient, parse_step};

/// A recipe read from a page, before the photo is downloaded.
#[derive(Debug, Clone, Default)]
pub struct WebRecipe {
    pub recipe: Recipe,
    /// Absolute URL of the recipe's photo, if the page names one.
    pub image: Option<String>,
    /// A plain-text version, shown next to the editor while checking.
    pub text: String,
}

static RE_LD_JSON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)<script[^>]*type\s*=\s*["']?application/ld\+json["']?[^>]*>(.*?)</script>"#).unwrap());
static RE_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
static RE_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<\s*(br|/p|/li|/div|/h\d)\s*/?\s*>").unwrap());
static RE_SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").unwrap());
static RE_ENTITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&(#[0-9]+|#[xX][0-9a-fA-F]+|[a-zA-Z][a-zA-Z0-9]*);").unwrap());

/// Find the page's recipe and turn it into a draft. None if the page has no
/// recipe data (then pasting the text is the way).
pub fn recipe_from_html(html: &str, page_url: &str) -> Option<WebRecipe> {
    RE_LD_JSON
        .captures_iter(html)
        .filter_map(|c| parse_json(c.get(1)?.as_str()))
        .find_map(|v| find_recipe(&v).cloned())
        .map(|v| recipe_from_json(&v, page_url))
}

fn parse_json(s: &str) -> Option<Value> {
    let s = s.trim().trim_start_matches("<!--").trim_end_matches("-->").trim();
    serde_json::from_str(s).ok().or_else(|| {
        // Some sites leave raw newlines and tabs inside strings.
        let cleaned: String = s.chars().map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c }).collect();
        serde_json::from_str(&cleaned).ok()
    })
}

fn is_recipe(v: &Value) -> bool {
    match v.get("@type") {
        Some(Value::String(t)) => t.eq_ignore_ascii_case("Recipe"),
        Some(Value::Array(ts)) => ts.iter().any(|t| t.as_str().is_some_and(|t| t.eq_ignore_ascii_case("Recipe"))),
        _ => false,
    }
}

/// The first Recipe object anywhere in the data (top level, arrays, @graph,
/// or nested like `mainEntity`).
fn find_recipe(v: &Value) -> Option<&Value> {
    match v {
        Value::Object(map) => {
            if is_recipe(v) {
                return Some(v);
            }
            map.values().find_map(find_recipe)
        }
        Value::Array(items) => items.iter().find_map(find_recipe),
        _ => None,
    }
}

/// Text with tags removed, entities decoded (twice: some sites encode twice)
/// and spaces tidied, keeping line breaks.
pub fn clean_text(s: &str) -> String {
    let s = RE_BREAK.replace_all(s, "\n");
    let s = RE_TAG.replace_all(&s, "");
    let s = decode_entities(&decode_entities(&s));
    s.replace('\u{a0}', " ")
        .lines()
        .map(|l| RE_SPACES.replace_all(l.trim(), " ").to_string())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn decode_entities(s: &str) -> String {
    RE_ENTITY
        .replace_all(s, |c: &regex::Captures| {
            let e = &c[1];
            let ch = if let Some(hex) = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")) {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
            } else if let Some(dec) = e.strip_prefix('#') {
                dec.parse().ok().and_then(char::from_u32)
            } else {
                match e {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    "deg" => Some('°'),
                    "frac12" => Some('½'),
                    "frac14" => Some('¼'),
                    "frac34" => Some('¾'),
                    "ndash" => Some('–'),
                    "mdash" => Some('—'),
                    "lsquo" | "rsquo" => Some('\''),
                    "ldquo" | "rdquo" => Some('"'),
                    "hellip" => Some('…'),
                    "times" => Some('×'),
                    _ => None,
                }
            };
            ch.map(String::from).unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
}

/// Strings from a value that may be a string, a number, or a list of them.
fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Number(n)) => vec![n.to_string()],
        Some(Value::Array(items)) => items.iter().flat_map(|i| strings(Some(i))).collect(),
        _ => vec![],
    }
}

fn text_of(v: Option<&Value>) -> String {
    strings(v).first().map(|s| clean_text(s)).unwrap_or_default()
}

/// Make a link from the page absolute.
fn absolute(url: &str, page_url: &str) -> String {
    let url = url.trim();
    if url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }
    let scheme = if page_url.starts_with("http://") { "http:" } else { "https:" };
    if let Some(rest) = url.strip_prefix("//") {
        return format!("{scheme}//{rest}");
    }
    let origin_end = page_url.find("://").map(|i| i + 3).and_then(|s| page_url[s..].find('/').map(|j| s + j)).unwrap_or(page_url.len());
    if url.starts_with('/') {
        format!("{}{url}", &page_url[..origin_end])
    } else {
        let base = page_url.rfind('/').filter(|&i| i >= origin_end).map(|i| &page_url[..=i]).unwrap_or(page_url);
        format!("{}{}{url}", base, if base.ends_with('/') { "" } else { "/" })
    }
}

/// The recipe's photo: a URL, an ImageObject, or a list of either.
fn image_url(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Object(o) => o.get("url").or_else(|| o.get("contentUrl")).and_then(|u| image_url(Some(u))),
        Value::Array(items) => items.iter().find_map(|i| image_url(Some(i))),
        _ => None,
    }
}

fn video_url(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Object(o) => ["embedUrl", "contentUrl", "url"].iter().filter_map(|k| o.get(*k)?.as_str()).find(|u| is_youtube(u)).map(youtube_watch_url),
        Value::Array(items) => items.iter().find_map(|i| video_url(Some(i))),
        Value::String(s) if is_youtube(s) => Some(youtube_watch_url(s)),
        _ => None,
    }
}

fn is_youtube(url: &str) -> bool {
    url.contains("youtube.com/") || url.contains("youtu.be/") || url.contains("youtube-nocookie.com/")
}

/// Embed links (youtube.com/embed/ID) become ordinary watch links.
fn youtube_watch_url(url: &str) -> String {
    for marker in ["/embed/", "youtube-nocookie.com/embed/"] {
        if let Some(i) = url.find(marker) {
            let id: String = url[i + marker.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
            if !id.is_empty() {
                return format!("https://www.youtube.com/watch?v={id}");
            }
        }
    }
    url.to_string()
}

/// Steps from recipeInstructions: one string (maybe HTML), a list of
/// strings, HowToStep objects, or HowToSections holding steps.
fn instructions(v: Option<&Value>, out: &mut Vec<String>) {
    match v {
        Some(Value::String(s)) => out.extend(clean_text(s).lines().map(str::to_string)),
        Some(Value::Array(items)) => items.iter().for_each(|i| instructions(Some(i), out)),
        Some(Value::Object(o)) => {
            if let Some(list) = o.get("itemListElement") {
                instructions(Some(list), out);
            } else if let Some(t) = o.get("text").or_else(|| o.get("name")) {
                instructions(Some(t), out);
            }
        }
        _ => {}
    }
}

/// "4", 4, ["4", "4 slices"] → "4 serves" / "4 slices".
fn makes(v: Option<&Value>) -> String {
    let all = strings(v);
    let best = all.iter().find(|s| s.chars().any(char::is_alphabetic)).or(all.first()).map(|s| clean_text(s)).unwrap_or_default();
    match best.parse::<u32>() {
        Ok(1) => "1 serve".into(),
        Ok(n) => format!("{n} serves"),
        Err(_) => best,
    }
}

const DRINK_CATEGORIES: [&str; 5] = ["cocktail", "drink", "beverage", "mocktail", "smoothie"];

/// Turn a schema.org Recipe object into a draft.
pub fn recipe_from_json(v: &Value, page_url: &str) -> WebRecipe {
    let title = text_of(v.get("name"));
    let lines: Vec<String> = strings(v.get("recipeIngredient").or_else(|| v.get("ingredients")))
        .iter()
        .map(|s| clean_text(s).replace('\n', " ").replace("((", "(").replace("))", ")"))
        .filter(|s| !s.is_empty())
        .collect();
    let ingredients: Vec<Ingredient> = lines
        .iter()
        .map(|l| parse_ingredient(l, true).unwrap_or_else(|| Ingredient { raw: l.clone(), item: l.clone(), ..Default::default() }))
        .collect();
    let mut step_texts = Vec::new();
    instructions(v.get("recipeInstructions"), &mut step_texts);
    step_texts.retain(|s| !s.trim().is_empty());

    let parsed = ParsedRecipe {
        title: (!title.is_empty()).then(|| title.clone()),
        components: if ingredients.is_empty() { vec![] } else { vec![Component { name: "Ingredients".into(), named: false, ingredients }] },
        steps: step_texts.iter().map(|t| parse_step(t, None)).collect(),
        links: vec![Link { url: page_url.to_string(), title: Some("Original recipe".into()) }],
        ..Default::default()
    };
    let mut recipe = Recipe::from_parsed(parsed);
    recipe.description = text_of(v.get("description"));
    recipe.makes = makes(v.get("recipeYield"));
    recipe.source = page_url.to_string();
    if let Some(video) = video_url(v.get("video")) {
        recipe.video = Some(Link { url: video, title: None });
    }
    let mut tags: Vec<String> = strings(v.get("recipeCategory"))
        .into_iter()
        .chain(strings(v.get("recipeCuisine")))
        .flat_map(|s| clean_text(&s).split(',').map(|t| t.trim().to_lowercase()).collect::<Vec<_>>())
        .filter(|t| !t.is_empty() && t.len() <= 30)
        .collect();
    tags.dedup();
    // The site's own category beats guessing from units (a lasagne has
    // millilitres of milk too); without one, keep the guess.
    if !tags.is_empty() {
        let drink = tags.iter().any(|t| DRINK_CATEGORIES.iter().any(|d| t.contains(d)));
        recipe.kind = if drink { "drink" } else { "food" }.into();
    }
    recipe.tags = tags;

    let mut text = format!("{}\n", recipe.title);
    if !recipe.makes.is_empty() {
        text.push_str(&format!("Makes {}\n", recipe.makes));
    }
    text.push('\n');
    for l in &lines {
        text.push_str(l);
        text.push('\n');
    }
    text.push('\n');
    for (i, s) in step_texts.iter().enumerate() {
        text.push_str(&format!("{}. {s}\n", i + 1));
    }
    text.push_str(&format!("\n{page_url}\n"));

    WebRecipe { recipe, image: image_url(v.get("image")).map(|u| absolute(&u, page_url)), text }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head>
<script type="application/ld+json">{"@context":"https://schema.org","@type":"WebSite","name":"Food Site"}</script>
<script type='application/ld+json'>
{"@context":"https://schema.org","@graph":[
  {"@type":"Organization","name":"Food Site"},
  {"@type":["Recipe","NewsArticle"],
   "name":"Lemon Garlic Chicken &amp; Rice",
   "description":"<p>Weeknight &#8220;favourite&#8221;.</p>",
   "image":[{"@type":"ImageObject","url":"/img/chicken.jpg","width":1200}],
   "recipeYield":["4","4 servings"],
   "recipeCategory":"Dinner, Main course",
   "recipeCuisine":["Mediterranean"],
   "recipeIngredient":["2 tbsp olive oil","4 chicken thighs","1&frac12; cups rice","Salt and pepper"],
   "recipeInstructions":[
     {"@type":"HowToSection","name":"Chicken","itemListElement":[
       {"@type":"HowToStep","text":"Heat the oil and brown the chicken for 5 minutes."}]},
     {"@type":"HowToStep","text":"Bake at 200°C for 25-30 minutes."}],
   "video":{"@type":"VideoObject","embedUrl":"https://www.youtube.com/embed/abc123XYZ_-?rel=0"}}
]}
</script></head><body>…</body></html>"#;

    #[test]
    fn reads_a_recipe_page() {
        let w = recipe_from_html(PAGE, "https://food.example/recipes/lemon-chicken").unwrap();
        let r = &w.recipe;
        assert_eq!(r.title, "Lemon Garlic Chicken & Rice");
        assert_eq!(r.description, "Weeknight \u{201c}favourite\u{201d}.");
        assert_eq!(r.makes, "4 servings");
        assert_eq!(r.kind, "food");
        assert_eq!(r.tags, vec!["dinner", "main course", "mediterranean"]);
        assert_eq!(r.components.len(), 1);
        let ing = &r.components[0].ingredients;
        assert_eq!(ing.len(), 4);
        assert_eq!(ing[0].unit.as_deref(), Some("tbsp"));
        assert_eq!(ing[2].qty.as_ref().unwrap().min, 1.5);
        assert_eq!(ing[3].raw, "Salt and pepper");
        assert_eq!(r.steps.len(), 2);
        assert_eq!(r.steps[0].timers[0].min_seconds, 300);
        assert_eq!(r.steps[1].temperature.as_ref().unwrap().value, 200.0);
        assert_eq!(r.video.as_ref().unwrap().url, "https://www.youtube.com/watch?v=abc123XYZ_-");
        assert_eq!(r.source, "https://food.example/recipes/lemon-chicken");
        assert_eq!(r.links[0].url, "https://food.example/recipes/lemon-chicken");
        assert_eq!(w.image.as_deref(), Some("https://food.example/img/chicken.jpg"));
        assert!(w.text.contains("1. Heat the oil"));
    }

    #[test]
    fn drinks_and_plain_instructions() {
        let page = r#"<script type="application/ld+json">[{"@type":"Recipe","name":"Negroni","recipeCategory":"Cocktail",
            "recipeYield":1,"image":"https://x.example/n.jpg",
            "recipeIngredient":["30 ml gin","30 ml Campari","30 ml sweet vermouth"],
            "recipeInstructions":"Stir with ice.<br>Strain over a large cube.<br/>Garnish with orange peel."}]</script>"#;
        let w = recipe_from_html(page, "https://x.example/negroni").unwrap();
        assert_eq!(w.recipe.kind, "drink");
        assert_eq!(w.recipe.makes, "1 serve");
        assert_eq!(w.recipe.steps.len(), 3);
        assert_eq!(w.image.as_deref(), Some("https://x.example/n.jpg"));
    }

    #[test]
    fn category_beats_units() {
        let page = r#"<script type="application/ld+json">{"@type":"Recipe","name":"Lasagne","recipeCategory":["Dinner"],
            "recipeIngredient":["500 ml milk","2 tbsp olive oil","50 ml red wine","4 chicken thighs ((250g each))"],
            "recipeInstructions":["Stir the sauce."]}</script>"#;
        let r = recipe_from_html(page, "https://x.example/l").unwrap().recipe;
        assert_eq!(r.kind, "food");
        assert_eq!(r.components[0].ingredients[3].raw, "4 chicken thighs (250g each)");
    }

    #[test]
    fn no_recipe_data() {
        assert!(recipe_from_html("<html><body>Just a blog</body></html>", "https://x.example/").is_none());
        assert!(recipe_from_html(r#"<script type="application/ld+json">{"@type":"Article"}</script>"#, "https://x.example/").is_none());
    }

    #[test]
    fn relative_links() {
        assert_eq!(absolute("//cdn.x/a.jpg", "https://x.example/r/1"), "https://cdn.x/a.jpg");
        assert_eq!(absolute("/a.jpg", "https://x.example/r/1"), "https://x.example/a.jpg");
        assert_eq!(absolute("a.jpg", "https://x.example/r/1"), "https://x.example/r/a.jpg");
    }
}

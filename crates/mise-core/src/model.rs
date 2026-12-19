//! The stored recipe. Text is the source of truth: each ingredient keeps the
//! line it came from (`raw`) and each step its sentence (`text`); quantities,
//! timers, temperatures and repeats are re-derived from them on every save, so
//! editing the words is all anyone ever has to do.

use serde::{Deserialize, Serialize};

use crate::parse::{self, Ingredient, Link, ParsedRecipe, Repeat, Temperature, Timer};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Recipe {
    pub id: String,
    pub title: String,
    /// "food" or "drink"
    pub kind: String,
    pub description: String,
    pub tags: Vec<String>,
    /// What one batch makes: "1 tray", "2 serves".
    pub makes: String,
    /// File name in the app's media folder.
    pub photo: Option<String>,
    pub video: Option<Link>,
    pub links: Vec<Link>,
    pub equipment: Vec<String>,
    pub prep: Vec<String>,
    pub components: Vec<RecipeComponent>,
    pub steps: Vec<RecipeStep>,
    pub notes: String,
    /// Where it came from: "Paste", "Manual", a URL…
    pub source: String,
    /// The signed-in person's heart, filled in locally from their own
    /// favourites list. The copy stored with the shared recipe is not used.
    pub favourite: bool,
    /// Email of whoever added it. Empty until first synced.
    pub owner: String,
    /// Private recipes are only visible to their owner; everything else is
    /// shared with the household.
    pub private: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// One recipe crossing the wire in a sync, either way.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SyncChange {
    pub id: String,
    pub updated_at: i64,
    pub deleted: bool,
    /// The whole recipe (also sent for deletions, so the server can keep a revision).
    pub doc: Option<Recipe>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SyncRequest {
    /// Highest server sequence number this device has seen.
    pub since: i64,
    pub changes: Vec<SyncChange>,
    /// This person's favourite changes the server hasn't had yet.
    pub favourites: Vec<FavouriteChange>,
}

/// One person's heart on one recipe. Favourites are per person, kept apart
/// from the shared recipe; newest change wins.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct FavouriteChange {
    pub recipe_id: String,
    pub favourite: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SyncResponse {
    pub seq: i64,
    pub changes: Vec<SyncChange>,
    /// All of the signed-in person's favourites (hearts and un-hearts).
    pub favourites: Vec<FavouriteChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UserInfo {
    pub email: String,
    pub name: String,
    pub picture: String,
}

/// Public server settings the apps need before signing in.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ServerConfig {
    /// OAuth "Web application" client: the audience Android asks for.
    pub google_web_client_id: String,
    /// OAuth "Desktop app" client for Windows. Google treats a desktop
    /// client's secret as non-confidential, so it's fine to hand out.
    pub google_desktop_client_id: String,
    pub google_desktop_client_secret: String,
    pub dev_login: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LoginResponse {
    pub token: String,
    pub user: UserInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RecipeComponent {
    pub name: String,
    pub ingredients: Vec<Ingredient>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RecipeStep {
    pub text: String,
    /// Component name this step belongs to, if any.
    pub section: Option<String>,
    pub timers: Vec<Timer>,
    pub temperature: Option<Temperature>,
    pub repeat: Option<Repeat>,
    /// Runs alongside other steps (e.g. garlic roasting while the dough rests).
    pub parallel: bool,
}

/// Short summary for the library grid and search results.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RecipeSummary {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub photo: Option<String>,
    pub total_seconds: u32,
    pub favourite: bool,
    pub owner: String,
    pub private: bool,
    pub updated_at: i64,
}

const DRINK_UNITS: &[&str] = &["ml", "cl", "oz", "dash", "barspoon", "shot", "part"];
const DRINK_WORDS: &[&str] = &["shake", "stir", "strain", "garnish", "coupe", "highball", "rocks", "muddle"];

fn is_youtube(url: &str) -> bool {
    url.contains("youtube.com/") || url.contains("youtu.be/")
}

impl Recipe {
    /// Turn the parser's output into a recipe ready for the review screen.
    pub fn from_parsed(p: ParsedRecipe) -> Recipe {
        let mut links = p.links;
        let video = links.iter().position(|l| is_youtube(&l.url)).map(|i| links.remove(i));
        let single = p.components.len() == 1;
        let components: Vec<RecipeComponent> = p
            .components
            .into_iter()
            .map(|c| RecipeComponent {
                // One unnamed list is just "Ingredients"; several need real names.
                name: if single && !c.named { "Ingredients".into() } else { c.name },
                ingredients: c.ingredients,
            })
            .collect();
        let steps: Vec<RecipeStep> = p
            .steps
            .into_iter()
            .map(|s| RecipeStep {
                text: s.text,
                section: s.section,
                timers: s.timers,
                temperature: s.temperature,
                repeat: s.repeat,
                parallel: false,
            })
            .collect();
        let mut r = Recipe {
            title: p.title.unwrap_or_else(|| "Untitled recipe".into()),
            kind: "food".into(),
            video,
            links,
            equipment: p.equipment,
            prep: p.prep,
            components,
            steps,
            source: "Paste".into(),
            ..Default::default()
        };
        r.kind = r.guess_kind().into();
        r.mark_parallel();
        r
    }

    fn guess_kind(&self) -> &'static str {
        let units = self
            .components
            .iter()
            .flat_map(|c| &c.ingredients)
            .filter(|i| i.unit.as_deref().is_some_and(|u| DRINK_UNITS.iter().any(|d| u.starts_with(d))))
            .count();
        let words = self
            .steps
            .iter()
            .filter(|s| {
                let t = s.text.to_lowercase();
                DRINK_WORDS.iter().any(|w| t.contains(w))
            })
            .count();
        if units >= 2 || (units >= 1 && words >= 1) { "drink" } else { "food" }
    }

    /// A long-timer step from one component that sits between steps of
    /// another component (which then carries on) runs alongside it, like the
    /// garlic roasting while the dough rests.
    fn mark_parallel(&mut self) {
        let sections: Vec<Option<String>> = self.steps.iter().map(|s| s.section.clone()).collect();
        for i in 0..self.steps.len() {
            let Some(me) = &sections[i] else { continue };
            let Some(prev) = sections[..i].iter().rev().flatten().find(|s| *s != me) else { continue };
            let resumes = sections[i + 1..].iter().flatten().any(|s| s == prev);
            if resumes && self.steps[i].timers.iter().any(|t| t.min_seconds >= 600) {
                self.steps[i].parallel = true;
            }
        }
    }

    /// Read every ingredient line again with the current parser, so recipes
    /// saved by an older version show quantities it has since learned to read.
    /// Changes nothing that syncs: only what's derived from `raw`.
    pub fn reparse_ingredients(&mut self) {
        for c in &mut self.components {
            for i in &mut c.ingredients {
                let line = if i.raw.trim().is_empty() { i.item.clone() } else { i.raw.clone() };
                if let Some(p) = parse::parse_ingredient(&line, true) {
                    *i = p;
                }
            }
        }
    }

    /// Re-derive quantities, timers, temperatures and repeats from the text.
    pub fn reanalyse(&mut self) {
        for c in &mut self.components {
            c.name = c.name.trim().to_string();
            c.ingredients = c
                .ingredients
                .iter()
                .map(|i| {
                    let line = if i.raw.trim().is_empty() { i.item.clone() } else { i.raw.clone() };
                    parse::parse_ingredient(&line, true).unwrap_or_else(|| Ingredient {
                        raw: line.trim().to_string(),
                        item: line.trim().to_string(),
                        ..Default::default()
                    })
                })
                .filter(|i| !i.raw.is_empty())
                .collect();
        }
        self.components.retain(|c| !c.name.is_empty() || !c.ingredients.is_empty());
        self.steps = self
            .steps
            .iter()
            .filter(|s| !s.text.trim().is_empty())
            .map(|s| {
                let a = parse::parse_step(&s.text, s.section.clone().filter(|x| !x.is_empty()));
                RecipeStep {
                    text: a.text,
                    section: a.section,
                    timers: a.timers,
                    temperature: a.temperature,
                    repeat: a.repeat,
                    parallel: s.parallel,
                }
            })
            .collect();
        self.title = self.title.trim().to_string();
        if self.title.is_empty() {
            self.title = "Untitled recipe".into();
        }
        if self.kind != "drink" {
            self.kind = "food".into();
        }
        self.tags = self.tags.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
        self.tags.dedup();
        self.equipment.retain(|e| !e.trim().is_empty());
        self.prep.retain(|e| !e.trim().is_empty());
    }

    /// Rough total time: every step's longest timer, counting repeats, with
    /// steps marked parallel overlapping the rest.
    pub fn total_seconds(&self) -> u32 {
        self.steps
            .iter()
            .filter(|s| !s.parallel)
            .map(|s| {
                let t = s.timers.iter().map(|t| t.max_seconds.unwrap_or(t.min_seconds)).max().unwrap_or(0);
                let times = s.repeat.as_ref().map(|r| r.max.unwrap_or(r.min)).unwrap_or(1).max(1);
                t * times
            })
            .sum()
    }

    /// Ingredient item names, for search.
    pub fn ingredient_text(&self) -> String {
        self.components
            .iter()
            .flat_map(|c| &c.ingredients)
            .map(|i| i.item.as_str())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn summary(&self) -> RecipeSummary {
        RecipeSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            kind: self.kind.clone(),
            tags: self.tags.clone(),
            photo: self.photo.clone(),
            total_seconds: self.total_seconds(),
            favourite: self.favourite,
            owner: self.owner.clone(),
            private: self.private,
            updated_at: self.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_recipe;

    const MARGARITA: &str = "Margarita\n\n50 ml tequila\n25ml Cointreau\n25 ml fresh lime juice\nSalt, for garnish\nIce\n\nShake hard with ice for 15 seconds and strain into a chilled coupe";

    #[test]
    fn margarita_is_a_drink() {
        let r = Recipe::from_parsed(parse_recipe(MARGARITA));
        assert_eq!(r.kind, "drink");
        assert_eq!(r.title, "Margarita");
    }

    #[test]
    fn reanalyse_rebuilds_from_text() {
        let mut r = Recipe::from_parsed(parse_recipe(MARGARITA));
        r.components[0].ingredients[0].raw = "60 ml tequila".into();
        r.steps[0].text = "Stir for 30 seconds".into();
        r.reanalyse();
        let q = r.components[0].ingredients[0].qty.clone().unwrap();
        assert_eq!(q.min, 60.0);
        assert_eq!(r.steps[0].timers[0].min_seconds, 30);
    }
}

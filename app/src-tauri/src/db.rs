//! Local recipe store: SQLite with an FTS5 index for instant search.
//!
//! Each recipe is kept whole as a JSON document (`doc`), with the columns
//! search and sorting need copied out next to it. The server and sync come in
//! a later phase; `updated_at` and `deleted` are already here for them.

use std::path::Path;
use std::sync::Mutex;

use mise_core::{Recipe, RecipeSummary, SyncChange};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

pub struct Db(Mutex<Connection>);

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SearchQuery {
    /// Free text: matches titles, ingredients, tags and steps, as you type.
    pub text: String,
    /// Ingredients the recipe must use.
    pub with: Vec<String>,
    /// Ingredients it must not use.
    pub without: Vec<String>,
    /// "food", "drink", or empty for both.
    pub kind: String,
    pub favourites: bool,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS recipes (
  id TEXT PRIMARY KEY,
  doc TEXT NOT NULL,
  title TEXT NOT NULL,
  kind TEXT NOT NULL,
  favourite INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL,
  deleted INTEGER NOT NULL DEFAULT 0
);
CREATE VIRTUAL TABLE IF NOT EXISTS recipe_fts USING fts5(
  id UNINDEXED, title, ingredients, tags, body,
  tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS media_sync (name TEXT PRIMARY KEY, uploaded INTEGER NOT NULL DEFAULT 0);
";

/// Quote a user's word for FTS5 and make it a prefix match ("garl" finds garlic).
fn term(word: &str) -> Option<String> {
    let w: String = word.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '\'').collect();
    if w.is_empty() { None } else { Some(format!("\"{}\"*", w.replace('"', ""))) }
}

fn ingredient_terms(words: &[String]) -> Vec<String> {
    words
        .iter()
        .filter_map(|w| {
            let parts: Vec<String> = w.split_whitespace().filter_map(term).collect();
            if parts.is_empty() { None } else { Some(format!("ingredients : ({})", parts.join(" AND "))) }
        })
        .collect()
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Db> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(SCHEMA)?;
        // v2: `dirty` marks local changes the server hasn't had yet.
        let has_dirty: bool = conn.query_row("SELECT count(*) FROM pragma_table_info('recipes') WHERE name = 'dirty'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has_dirty {
            conn.execute_batch("ALTER TABLE recipes ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1")?;
        }
        Ok(Db(Mutex::new(conn)))
    }

    pub fn meta(&self, key: &str) -> rusqlite::Result<Option<String>> {
        let c = self.0.lock().unwrap();
        c.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [key, value])?;
        Ok(())
    }

    /// Save a local edit (to be sent to the server).
    pub fn save(&self, r: &Recipe) -> rusqlite::Result<()> {
        self.write(r, true)
    }

    fn write(&self, r: &Recipe, dirty: bool) -> rusqlite::Result<()> {
        let doc = serde_json::to_string(r).expect("recipe serialises");
        let body = r.steps.iter().map(|s| s.text.as_str()).chain([r.description.as_str(), r.notes.as_str()]).collect::<Vec<_>>().join("\n");
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO recipes (id, doc, title, kind, favourite, updated_at, deleted, dirty) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)
             ON CONFLICT(id) DO UPDATE SET doc = excluded.doc, title = excluded.title, kind = excluded.kind,
               favourite = excluded.favourite, updated_at = excluded.updated_at, deleted = 0, dirty = excluded.dirty",
            params![r.id, doc, r.title, r.kind, r.favourite, r.updated_at, dirty],
        )?;
        tx.execute("DELETE FROM recipe_fts WHERE id = ?1", [&r.id])?;
        tx.execute(
            "INSERT INTO recipe_fts (id, title, ingredients, tags, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![r.id, r.title, r.ingredient_text(), r.tags.join(" "), body],
        )?;
        tx.commit()
    }

    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Recipe>> {
        let c = self.0.lock().unwrap();
        let doc: Option<String> =
            c.query_row("SELECT doc FROM recipes WHERE id = ?1 AND deleted = 0", [id], |r| r.get(0)).optional()?;
        Ok(doc.and_then(|d| serde_json::from_str(&d).ok()))
    }

    pub fn delete(&self, id: &str) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute("UPDATE recipes SET deleted = 1, dirty = 1, updated_at = ?2 WHERE id = ?1", params![id, now_ms()])?;
        c.execute("DELETE FROM recipe_fts WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Local changes the server hasn't seen yet.
    pub fn dirty_changes(&self) -> rusqlite::Result<Vec<SyncChange>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT id, doc, updated_at, deleted FROM recipes WHERE dirty = 1")?;
        let rows = stmt.query_map([], |r| {
            let doc: String = r.get(1)?;
            Ok(SyncChange { id: r.get(0)?, updated_at: r.get(2)?, deleted: r.get(3)?, doc: serde_json::from_str(&doc).ok() })
        })?;
        rows.collect()
    }

    /// The server has this version; unless it was edited again meanwhile, it's clean.
    pub fn mark_clean(&self, id: &str, updated_at: i64) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute("UPDATE recipes SET dirty = 0 WHERE id = ?1 AND updated_at = ?2", params![id, updated_at])?;
        Ok(())
    }

    /// Take a change from the server. A newer unsent local edit wins and is
    /// pushed on the next sync. Returns true if anything changed here.
    pub fn apply_remote(&self, ch: &SyncChange) -> rusqlite::Result<bool> {
        let local: Option<(i64, bool, bool, String)> = {
            let c = self.0.lock().unwrap();
            c.query_row("SELECT updated_at, dirty, deleted, doc FROM recipes WHERE id = ?1", [&ch.id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?
        };
        if let Some((updated_at, dirty, deleted, doc)) = &local {
            if *dirty && *updated_at > ch.updated_at {
                return Ok(false);
            }
            // Our own change coming back unchanged: nothing to do. (The server
            // may have filled in the owner, so compare the whole recipe.)
            let same_doc = match &ch.doc {
                Some(remote) => serde_json::from_str::<serde_json::Value>(doc).ok() == serde_json::to_value(remote).ok(),
                None => true,
            };
            if !dirty && *updated_at == ch.updated_at && *deleted == ch.deleted && same_doc {
                return Ok(false);
            }
        }
        match (&ch.doc, ch.deleted) {
            (Some(doc), false) => {
                let mut r = doc.clone();
                r.id = ch.id.clone();
                r.updated_at = ch.updated_at;
                self.write(&r, false)?;
            }
            _ => {
                if local.is_none() {
                    return Ok(false);
                }
                let c = self.0.lock().unwrap();
                c.execute("UPDATE recipes SET deleted = 1, dirty = 0, updated_at = ?2 WHERE id = ?1", params![ch.id, ch.updated_at])?;
                c.execute("DELETE FROM recipe_fts WHERE id = ?1", [&ch.id])?;
            }
        }
        Ok(true)
    }

    /// Photo file names used by live recipes.
    pub fn photos(&self) -> rusqlite::Result<Vec<String>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT json_extract(doc, '$.photo') FROM recipes WHERE deleted = 0 AND json_extract(doc, '$.photo') IS NOT NULL")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect()
    }

    pub fn media_uploaded(&self, name: &str) -> rusqlite::Result<bool> {
        let c = self.0.lock().unwrap();
        Ok(c.query_row("SELECT uploaded FROM media_sync WHERE name = ?1", [name], |r| r.get::<_, bool>(0)).optional()?.unwrap_or(false))
    }

    pub fn set_media_uploaded(&self, name: &str) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute("INSERT INTO media_sync (name, uploaded) VALUES (?1, 1) ON CONFLICT(name) DO UPDATE SET uploaded = 1", [name])?;
        Ok(())
    }

    /// Give untouched starter recipes fixed ids, so the same starter on two
    /// devices is one recipe on the server, not two.
    pub fn fix_seed_ids(&self, seeds: &[(&str, &str)], at: i64) -> rusqlite::Result<()> {
        for (fixed, title) in seeds {
            let found: Option<(String, String)> = {
                let c = self.0.lock().unwrap();
                c.query_row(
                    "SELECT id, doc FROM recipes WHERE title = ?1 AND id != ?2 AND deleted = 0
                     AND json_extract(doc, '$.source') = 'OneNote' AND json_extract(doc, '$.created_at') = updated_at",
                    params![title, fixed],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
            };
            if let Some((old, doc)) = found {
                if let Ok(mut r) = serde_json::from_str::<Recipe>(&doc) {
                    r.id = fixed.to_string();
                    r.created_at = at;
                    r.updated_at = at;
                    {
                        let c = self.0.lock().unwrap();
                        c.execute("DELETE FROM recipes WHERE id = ?1", [&old])?;
                        c.execute("DELETE FROM recipe_fts WHERE id = ?1", [&old])?;
                    }
                    self.write(&r, true)?;
                }
            }
        }
        Ok(())
    }

    pub fn count(&self) -> rusqlite::Result<i64> {
        let c = self.0.lock().unwrap();
        c.query_row("SELECT count(*) FROM recipes WHERE deleted = 0", [], |r| r.get(0))
    }

    pub fn search(&self, q: &SearchQuery) -> rusqlite::Result<Vec<RecipeSummary>> {
        let mut positive: Vec<String> = q.text.split_whitespace().filter_map(term).collect();
        positive.extend(ingredient_terms(&q.with));
        let negative = ingredient_terms(&q.without);

        let mut sql = String::from("SELECT r.doc FROM recipes r");
        let mut args: Vec<String> = Vec::new();
        if !positive.is_empty() {
            sql.push_str(" JOIN recipe_fts ON recipe_fts.id = r.id AND recipe_fts MATCH ?");
            args.push(positive.join(" AND "));
        }
        sql.push_str(" WHERE r.deleted = 0");
        if !q.kind.is_empty() {
            sql.push_str(" AND r.kind = ?");
            args.push(q.kind.clone());
        }
        if q.favourites {
            sql.push_str(" AND r.favourite = 1");
        }
        if !negative.is_empty() {
            sql.push_str(" AND r.id NOT IN (SELECT id FROM recipe_fts WHERE recipe_fts MATCH ?)");
            args.push(negative.join(" OR "));
        }
        // Title hits first when searching, newest first otherwise.
        sql.push_str(if positive.is_empty() {
            " ORDER BY r.updated_at DESC"
        } else {
            " ORDER BY bm25(recipe_fts, 0.0, 10.0, 4.0, 3.0, 1.0), r.updated_at DESC"
        });

        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for doc in rows {
            if let Ok(r) = serde_json::from_str::<Recipe>(&doc?) {
                out.push(r.summary());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mise_core::parse_recipe;

    fn db_with(texts: &[&str]) -> Db {
        let db = Db::open(Path::new(":memory:")).unwrap();
        for (i, t) in texts.iter().enumerate() {
            let mut r = Recipe::from_parsed(parse_recipe(t));
            r.id = format!("r{i}");
            r.updated_at = i as i64;
            db.save(&r).unwrap();
        }
        db
    }

    #[test]
    fn sync_bookkeeping() {
        let db = db_with(&["Pancakes\n\n2 eggs\n200 ml milk\n\nWhisk"]);
        let mut sent = db.dirty_changes().unwrap();
        assert_eq!(sent.len(), 1);
        let ch = sent.pop().unwrap();
        db.mark_clean(&ch.id, ch.updated_at).unwrap();
        assert!(db.dirty_changes().unwrap().is_empty());

        // Our change comes back with the owner filled in: take it.
        let mut back = ch.clone();
        back.doc.as_mut().unwrap().owner = "me@x".into();
        assert!(db.apply_remote(&back).unwrap());
        assert_eq!(db.get(&ch.id).unwrap().unwrap().owner, "me@x");
        // Exactly the same again: nothing to do.
        assert!(!db.apply_remote(&back).unwrap());

        // A newer local edit beats an older remote one.
        let mut mine = db.get(&ch.id).unwrap().unwrap();
        mine.title = "Mine".into();
        mine.updated_at = 1000;
        db.save(&mine).unwrap();
        let mut theirs = back.clone();
        theirs.updated_at = 500;
        theirs.doc.as_mut().unwrap().title = "Theirs".into();
        assert!(!db.apply_remote(&theirs).unwrap());
        assert_eq!(db.get(&ch.id).unwrap().unwrap().title, "Mine");

        // A remote deletion removes it here.
        let gone = mise_core::SyncChange { id: ch.id.clone(), updated_at: 2000, deleted: true, doc: None };
        db.mark_clean(&ch.id, 1000).unwrap();
        assert!(db.apply_remote(&gone).unwrap());
        assert!(db.get(&ch.id).unwrap().is_none());
    }

    #[test]
    fn search_by_text_and_ingredients() {
        let db = db_with(&[
            "Garlic bread\n\n1 bulb garlic\n100 g butter\n1 baguette\n\nBake for 10 minutes",
            "Chili garlic noodles\n\n200 g noodles\n3 cloves garlic\n1 tsp chili flakes\n\nBoil 5 minutes",
            "Margarita\n\n50 ml tequila\n25 ml lime juice\n\nShake with ice",
        ]);
        let titles = |q: SearchQuery| db.search(&q).unwrap().into_iter().map(|s| s.title).collect::<Vec<_>>();

        assert_eq!(titles(SearchQuery { text: "garl".into(), ..Default::default() }).len(), 2);
        assert_eq!(
            titles(SearchQuery { with: vec!["garlic".into()], without: vec!["chili".into()], ..Default::default() }),
            vec!["Garlic bread"]
        );
        assert_eq!(titles(SearchQuery { kind: "drink".into(), ..Default::default() }), vec!["Margarita"]);
        assert_eq!(titles(SearchQuery::default()).len(), 3);
    }
}

//! Local recipe store: SQLite with an FTS5 index for instant search.
//!
//! Each recipe is kept whole as a JSON document (`doc`), with the columns
//! search and sorting need copied out next to it. The server and sync come in
//! a later phase; `updated_at` and `deleted` are already here for them.

use std::path::Path;
use std::sync::Mutex;

use mise_core::{FavouriteChange, Recipe, RecipeSummary, SyncChange};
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
CREATE TABLE IF NOT EXISTS favs (
  recipe_id TEXT PRIMARY KEY,
  fav INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  dirty INTEGER NOT NULL DEFAULT 1
);
";

/// Is this recipe one of the signed-in person's favourites? (SQL, for `r`.)
const IS_FAV: &str = "EXISTS (SELECT 1 FROM favs f WHERE f.recipe_id = r.id AND f.fav = 1)";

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
        // v3: favourites moved from the shared recipe to a per-person list.
        // Hearts already here become this person's, to be sent on next sync.
        let migrated: bool = conn.query_row("SELECT count(*) FROM meta WHERE key = 'favs_v1'", [], |r| r.get::<_, i64>(0))? > 0;
        if !migrated {
            conn.execute(
                "INSERT OR IGNORE INTO favs (recipe_id, fav, updated_at, dirty)
                 SELECT id, 1, ?1, 1 FROM recipes WHERE deleted = 0 AND (favourite = 1 OR json_extract(doc, '$.favourite') = 1)",
                [now_ms()],
            )?;
            conn.execute("INSERT INTO meta (key, value) VALUES ('favs_v1', '1')", [])?;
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
        let row: Option<(String, bool)> = c
            .query_row(&format!("SELECT r.doc, {IS_FAV} FROM recipes r WHERE r.id = ?1 AND r.deleted = 0"), [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        Ok(row.and_then(|(d, fav)| {
            let mut r: Recipe = serde_json::from_str(&d).ok()?;
            r.favourite = fav;
            Some(r)
        }))
    }

    /// Heart or un-heart a recipe for the signed-in person.
    pub fn set_favourite(&self, id: &str, favourite: bool) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute(
            "INSERT INTO favs (recipe_id, fav, updated_at, dirty) VALUES (?1, ?2, ?3, 1)
             ON CONFLICT(recipe_id) DO UPDATE SET fav = excluded.fav, updated_at = excluded.updated_at, dirty = 1",
            params![id, favourite, now_ms()],
        )?;
        Ok(())
    }

    /// Favourite changes the server hasn't had yet.
    pub fn dirty_favourites(&self) -> rusqlite::Result<Vec<FavouriteChange>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT recipe_id, fav, updated_at FROM favs WHERE dirty = 1")?;
        let rows = stmt.query_map([], |r| Ok(FavouriteChange { recipe_id: r.get(0)?, favourite: r.get(1)?, updated_at: r.get(2)? }))?;
        rows.collect()
    }

    /// The server's list of this person's favourites. Sent changes become
    /// clean; a newer local change not yet sent is kept. Returns how many changed.
    pub fn apply_favourites(&self, sent: &[FavouriteChange], remote: &[FavouriteChange]) -> rusqlite::Result<usize> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        for f in sent {
            tx.execute("UPDATE favs SET dirty = 0 WHERE recipe_id = ?1 AND updated_at = ?2", params![f.recipe_id, f.updated_at])?;
        }
        let mut changed = 0;
        for f in remote {
            let local: Option<(bool, i64, bool)> = tx
                .query_row("SELECT fav, updated_at, dirty FROM favs WHERE recipe_id = ?1", [&f.recipe_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?;
            let take = match local {
                None => true,
                Some((fav, at, dirty)) => (!dirty || f.updated_at > at) && (fav != f.favourite || at != f.updated_at || dirty),
            };
            if take {
                tx.execute(
                    "INSERT INTO favs (recipe_id, fav, updated_at, dirty) VALUES (?1, ?2, ?3, 0)
                     ON CONFLICT(recipe_id) DO UPDATE SET fav = excluded.fav, updated_at = excluded.updated_at, dirty = 0",
                    params![f.recipe_id, f.favourite, f.updated_at],
                )?;
                if local.map(|l| l.0) != Some(f.favourite) {
                    changed += 1;
                }
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Another person signed in on this device: their favourites come from the server.
    pub fn clear_favourites(&self) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute("DELETE FROM favs", [])?;
        Ok(())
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

    /// Every shared (not private) recipe here, with its version, for
    /// another device on the Wi-Fi to compare with. Deletions included.
    pub fn peer_manifest(&self) -> rusqlite::Result<Vec<(String, i64, bool)>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT id, updated_at, deleted FROM recipes WHERE COALESCE(json_extract(doc, '$.private'), 0) = 0")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect()
    }

    /// These recipes, whole, for another device (private ones never go).
    pub fn peer_changes(&self, ids: &[String]) -> rusqlite::Result<Vec<SyncChange>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT doc, updated_at, deleted FROM recipes WHERE id = ?1 AND COALESCE(json_extract(doc, '$.private'), 0) = 0")?;
        let mut out = Vec::new();
        for id in ids {
            let row: Option<(String, i64, bool)> = stmt.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            if let Some((doc, updated_at, deleted)) = row {
                let doc = if deleted { None } else { serde_json::from_str::<Recipe>(&doc).ok() };
                out.push(SyncChange { id: id.clone(), updated_at, deleted, doc });
            }
        }
        Ok(out)
    }

    /// Take a recipe from another device on the Wi-Fi: only if it's new here
    /// or newer than ours, and never over a recipe that's private here.
    /// Marked dirty, so a build that also syncs with a server passes it on.
    pub fn apply_peer(&self, ch: &SyncChange) -> rusqlite::Result<bool> {
        if ch.id.is_empty() || ch.id.len() > 64 {
            return Ok(false);
        }
        let local: Option<(i64, bool)> = {
            let c = self.0.lock().unwrap();
            c.query_row(
                "SELECT updated_at, COALESCE(json_extract(doc, '$.private'), 0) FROM recipes WHERE id = ?1",
                [&ch.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        };
        if let Some((at, private)) = local {
            if private || ch.updated_at <= at {
                return Ok(false);
            }
        }
        match (&ch.doc, ch.deleted) {
            (Some(doc), false) => {
                if doc.private {
                    return Ok(false);
                }
                let mut r = doc.clone();
                r.id = ch.id.clone();
                r.updated_at = ch.updated_at;
                r.favourite = false;
                self.write(&r, true)?;
            }
            _ => {
                if local.is_none() {
                    return Ok(false);
                }
                let c = self.0.lock().unwrap();
                c.execute("UPDATE recipes SET deleted = 1, dirty = 1, updated_at = ?2 WHERE id = ?1", params![ch.id, ch.updated_at])?;
                c.execute("DELETE FROM recipe_fts WHERE id = ?1", [&ch.id])?;
            }
        }
        Ok(true)
    }

    /// Photo file names used by live shared recipes (what other devices may ask for).
    pub fn shared_photos(&self) -> rusqlite::Result<Vec<String>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT json_extract(doc, '$.photo') FROM recipes WHERE deleted = 0 AND json_extract(doc, '$.photo') IS NOT NULL
             AND COALESCE(json_extract(doc, '$.private'), 0) = 0",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect()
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

        let mut sql = format!("SELECT r.doc, {IS_FAV} FROM recipes r");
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
            sql.push_str(&format!(" AND {IS_FAV}"));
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
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (doc, fav) = row?;
            if let Ok(mut r) = serde_json::from_str::<Recipe>(&doc) {
                r.favourite = fav;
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
    fn peers_swap_newest_and_keep_private() {
        let a = db_with(&["Pancakes

2 eggs

Whisk", "Secret sauce

1 tbsp miso

Stir"]);
        let mut secret = a.get("r1").unwrap().unwrap();
        secret.private = true;
        a.save(&secret).unwrap();
        // Only the shared recipe is offered.
        let m = a.peer_manifest().unwrap();
        assert_eq!(m.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), vec!["r0"]);
        assert!(a.peer_changes(&["r1".into()]).unwrap().is_empty());

        let b = Db::open(Path::new(":memory:")).unwrap();
        let sent = a.peer_changes(&["r0".into()]).unwrap();
        assert!(b.apply_peer(&sent[0]).unwrap());
        assert_eq!(b.get("r0").unwrap().unwrap().title, "Pancakes");
        // The same version again, or an older one: nothing happens.
        assert!(!b.apply_peer(&sent[0]).unwrap());
        let mut older = sent[0].clone();
        older.updated_at -= 1;
        older.doc.as_mut().unwrap().title = "Old".into();
        assert!(!b.apply_peer(&older).unwrap());
        // A newer edit and then a deletion travel.
        let mut newer = sent[0].clone();
        newer.updated_at += 10;
        newer.doc.as_mut().unwrap().title = "Fluffy pancakes".into();
        assert!(b.apply_peer(&newer).unwrap());
        assert_eq!(b.get("r0").unwrap().unwrap().title, "Fluffy pancakes");
        let gone = SyncChange { id: "r0".into(), updated_at: newer.updated_at + 1, deleted: true, doc: None };
        assert!(b.apply_peer(&gone).unwrap());
        assert!(b.get("r0").unwrap().is_none());
        assert_eq!(b.peer_manifest().unwrap(), vec![("r0".to_string(), newer.updated_at + 1, true)]);
        // Never over a recipe that's private here.
        let mut over = a.peer_changes(&["r0".into()]).unwrap().remove(0);
        over.id = "r1".into();
        over.updated_at = i64::MAX / 2;
        assert!(!a.apply_peer(&over).unwrap());
        assert_eq!(a.get("r1").unwrap().unwrap().title, "Secret sauce");
    }

    #[test]
    fn favourites_are_local_to_the_person() {
        let db = db_with(&["Pancakes\n\n2 eggs\n\nWhisk", "Margarita\n\n50 ml tequila\n25 ml lime juice\n\nShake"]);
        let favs = |db: &Db| db.search(&SearchQuery { favourites: true, ..Default::default() }).unwrap().into_iter().map(|s| s.title).collect::<Vec<_>>();
        assert!(favs(&db).is_empty());
        db.set_favourite("r0", true).unwrap();
        assert_eq!(favs(&db), vec!["Pancakes"]);
        assert!(db.get("r0").unwrap().unwrap().favourite);
        // A heart stored in the shared recipe (someone else's, or old) doesn't count.
        let mut m = db.get("r1").unwrap().unwrap();
        m.favourite = true;
        db.save(&m).unwrap();
        assert_eq!(favs(&db), vec!["Pancakes"]);

        // Sync: the sent change is clean; the server's list fills in the rest.
        let sent = db.dirty_favourites().unwrap();
        assert_eq!(sent.len(), 1);
        let remote = vec![sent[0].clone(), FavouriteChange { recipe_id: "r1".into(), favourite: true, updated_at: 1 }];
        assert_eq!(db.apply_favourites(&sent, &remote).unwrap(), 1);
        assert!(db.dirty_favourites().unwrap().is_empty());
        assert_eq!(favs(&db).len(), 2);
        // An unsent local un-heart beats an older server heart.
        db.set_favourite("r1", false).unwrap();
        db.apply_favourites(&[], &remote).unwrap();
        assert_eq!(favs(&db), vec!["Pancakes"]);
    }

    #[test]
    fn old_hearts_move_to_the_person_once() {
        let dir = std::env::temp_dir().join(format!("mise-favs-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        {
            let db = Db::open(&path).unwrap();
            let mut r = Recipe::from_parsed(parse_recipe("Pancakes\n\n2 eggs\n\nWhisk"));
            r.id = "r0".into();
            r.favourite = true;
            db.save(&r).unwrap();
            // Pretend this database predates the per-person list.
            let c = db.0.lock().unwrap();
            c.execute("DELETE FROM favs", []).unwrap();
            c.execute("DELETE FROM meta WHERE key = 'favs_v1'", []).unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert!(db.get("r0").unwrap().unwrap().favourite);
        assert_eq!(db.dirty_favourites().unwrap().len(), 1);
        db.set_favourite("r0", false).unwrap();
        drop(db);
        // Opening again doesn't bring it back.
        assert!(!Db::open(&path).unwrap().get("r0").unwrap().unwrap().favourite);
        let _ = std::fs::remove_dir_all(&dir);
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

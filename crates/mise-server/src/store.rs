//! Server storage: users, sessions, recipes (with a sequence number per
//! change, for sync) and revisions (every overwritten version is kept).

use std::path::Path;
use std::sync::Mutex;

use mise_core::{FavouriteChange, Recipe, SyncChange, UserInfo};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

pub struct Store(Mutex<Connection>);

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY,
  email TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL DEFAULT '',
  picture TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
  token_hash TEXT PRIMARY KEY,
  email TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  last_seen INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS recipes (
  id TEXT PRIMARY KEY,
  owner TEXT NOT NULL,
  private INTEGER NOT NULL DEFAULT 0,
  doc TEXT,
  updated_at INTEGER NOT NULL,
  deleted INTEGER NOT NULL DEFAULT 0,
  seq INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS recipes_seq ON recipes (seq);
CREATE TABLE IF NOT EXISTS revisions (
  id TEXT NOT NULL,
  seq INTEGER NOT NULL,
  doc TEXT,
  updated_at INTEGER NOT NULL,
  saved_by TEXT NOT NULL,
  saved_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS favourites (
  email TEXT NOT NULL,
  recipe_id TEXT NOT NULL,
  favourite INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (email, recipe_id)
);
CREATE TABLE IF NOT EXISTS media (
  name TEXT PRIMARY KEY,
  owner TEXT NOT NULL,
  size INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
";

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Sessions last 180 days from last use.
const SESSION_MS: i64 = 180 * 24 * 3600 * 1000;

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Store> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store(Mutex::new(conn)))
    }

    pub fn upsert_user(&self, u: &UserInfo) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute(
            "INSERT INTO users (email, name, picture, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(email) DO UPDATE SET name = excluded.name, picture = excluded.picture",
            params![u.email, u.name, u.picture, now_ms()],
        )?;
        Ok(())
    }

    pub fn user(&self, email: &str) -> rusqlite::Result<Option<UserInfo>> {
        let c = self.0.lock().unwrap();
        c.query_row("SELECT email, name, picture FROM users WHERE email = ?1", [email], |r| {
            Ok(UserInfo { email: r.get(0)?, name: r.get(1)?, picture: r.get(2)? })
        })
        .optional()
    }

    pub fn users(&self) -> rusqlite::Result<Vec<UserInfo>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT email, name, picture FROM users ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok(UserInfo { email: r.get(0)?, name: r.get(1)?, picture: r.get(2)? }))?;
        rows.collect()
    }

    /// Create a session and return its token (only the hash is stored).
    pub fn new_session(&self, email: &str) -> rusqlite::Result<String> {
        let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let now = now_ms();
        let c = self.0.lock().unwrap();
        c.execute(
            "INSERT INTO sessions (token_hash, email, created_at, last_seen) VALUES (?1, ?2, ?3, ?3)",
            params![hash_token(&token), email, now],
        )?;
        Ok(token)
    }

    /// The signed-in email for a bearer token, if the session is valid.
    pub fn session_email(&self, token: &str) -> rusqlite::Result<Option<String>> {
        let now = now_ms();
        let h = hash_token(token);
        let c = self.0.lock().unwrap();
        let email: Option<String> = c
            .query_row("SELECT email FROM sessions WHERE token_hash = ?1 AND last_seen > ?2", params![h, now - SESSION_MS], |r| r.get(0))
            .optional()?;
        if email.is_some() {
            c.execute("UPDATE sessions SET last_seen = ?2 WHERE token_hash = ?1", params![h, now])?;
        }
        Ok(email)
    }

    pub fn end_session(&self, token: &str) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute("DELETE FROM sessions WHERE token_hash = ?1", [hash_token(token)])?;
        Ok(())
    }

    /// Apply one device's changes (newest edit wins) and return everything
    /// this user may see that changed after `since`, plus the new high-water mark.
    /// Take one person's favourite changes (newest wins per recipe) and
    /// return their whole list.
    pub fn sync_favourites(&self, email: &str, changes: Vec<FavouriteChange>) -> rusqlite::Result<Vec<FavouriteChange>> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        for f in changes {
            if f.recipe_id.is_empty() || f.recipe_id.len() > 64 {
                continue;
            }
            tx.execute(
                "INSERT INTO favourites (email, recipe_id, favourite, updated_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(email, recipe_id) DO UPDATE SET favourite = excluded.favourite, updated_at = excluded.updated_at
                 WHERE excluded.updated_at > favourites.updated_at",
                params![email, f.recipe_id, f.favourite, f.updated_at],
            )?;
        }
        let out = {
            let mut stmt = tx.prepare("SELECT recipe_id, favourite, updated_at FROM favourites WHERE email = ?1")?;
            let rows = stmt.query_map([email], |r| Ok(FavouriteChange { recipe_id: r.get(0)?, favourite: r.get(1)?, updated_at: r.get(2)? }))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        tx.commit()?;
        Ok(out)
    }

    pub fn sync(&self, email: &str, since: i64, changes: Vec<SyncChange>) -> rusqlite::Result<(i64, Vec<SyncChange>)> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let mut seq: i64 = tx.query_row("SELECT COALESCE(MAX(seq), 0) FROM recipes", [], |r| r.get(0))?;
        let now = now_ms();
        // Rejected changes: send the server's copy back even if it's older than `since`.
        let mut force_back: Vec<String> = Vec::new();

        for ch in changes {
            if ch.id.is_empty() || ch.id.len() > 64 {
                continue;
            }
            let existing: Option<(String, bool, i64, Option<String>)> = tx
                .query_row("SELECT owner, private, updated_at, doc FROM recipes WHERE id = ?1", [&ch.id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .optional()?;

            let owner = match &existing {
                Some((owner, private, ..)) if *private && owner != email => continue, // someone else's private recipe
                Some((owner, ..)) => owner.clone(),
                // New recipe: keep the owner it names only if that's a known household member.
                None => ch
                    .doc
                    .as_ref()
                    .map(|d| d.owner.clone())
                    .filter(|o| {
                        !o.is_empty()
                            && tx.query_row("SELECT 1 FROM users WHERE email = ?1", [o], |_| Ok(())).optional().ok().flatten().is_some()
                    })
                    .unwrap_or_else(|| email.to_string()),
            };
            if let Some((_, _, updated_at, _)) = &existing {
                if ch.updated_at <= *updated_at {
                    force_back.push(ch.id.clone());
                    continue;
                }
            }

            let mut doc = ch.doc.clone();
            let private = if let Some(d) = doc.as_mut() {
                d.owner = owner.clone();
                d.id = ch.id.clone();
                d.updated_at = ch.updated_at;
                // Only the owner decides whether it's private.
                if owner != email {
                    d.private = existing.as_ref().map(|e| e.1).unwrap_or(false);
                }
                d.private
            } else {
                existing.as_ref().map(|e| e.1).unwrap_or(false)
            };
            let doc_json = doc.as_ref().map(|d| serde_json::to_string(d).expect("recipe serialises"));

            if let Some((_, _, old_updated, old_doc)) = &existing {
                tx.execute(
                    "INSERT INTO revisions (id, seq, doc, updated_at, saved_by, saved_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![ch.id, seq, old_doc, old_updated, email, now],
                )?;
            }
            seq += 1;
            tx.execute(
                "INSERT INTO recipes (id, owner, private, doc, updated_at, deleted, seq) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET private = excluded.private, doc = COALESCE(excluded.doc, recipes.doc),
                   updated_at = excluded.updated_at, deleted = excluded.deleted, seq = excluded.seq",
                params![ch.id, owner, private, doc_json, ch.updated_at, ch.deleted, seq],
            )?;
        }

        let mut out = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT id, doc, updated_at, deleted, private, owner FROM recipes
                 WHERE (seq > ?1 OR id IN (SELECT value FROM json_each(?3)))
                 ORDER BY seq",
            )?;
            let ids = serde_json::to_string(&force_back).unwrap();
            let rows = stmt.query_map(params![since, email, ids], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?;
            for row in rows {
                let (id, doc, updated_at, deleted, private, owner) = row?;
                let hidden = private && owner != email;
                out.push(SyncChange {
                    id,
                    updated_at,
                    // A recipe someone made private disappears from the others' devices.
                    deleted: deleted || hidden,
                    doc: if hidden { None } else { doc.and_then(|d| serde_json::from_str::<Recipe>(&d).ok()) },
                });
            }
        }
        tx.commit()?;
        Ok((seq, out))
    }

    pub fn add_media(&self, name: &str, owner: &str, size: usize) -> rusqlite::Result<()> {
        let c = self.0.lock().unwrap();
        c.execute(
            "INSERT OR IGNORE INTO media (name, owner, size, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![name, owner, size as i64, now_ms()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(id: &str, title: &str, at: i64) -> SyncChange {
        SyncChange {
            id: id.into(),
            updated_at: at,
            deleted: false,
            doc: Some(Recipe { id: id.into(), title: title.into(), updated_at: at, ..Default::default() }),
        }
    }

    #[test]
    fn newest_edit_wins_and_both_see_it() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        let (seq, _) = s.sync("me@x", 0, vec![recipe("a", "Focaccia", 100)]).unwrap();
        assert_eq!(seq, 1);

        // She sees it, and her newer edit wins.
        let (_, got) = s.sync("her@x", 0, vec![]).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].doc.as_ref().unwrap().owner, "me@x");
        let (seq2, _) = s.sync("her@x", 1, vec![recipe("a", "Focaccia v2", 200)]).unwrap();
        assert_eq!(seq2, 2);

        // My stale edit loses, and I get her version back.
        let (_, back) = s.sync("me@x", 2, vec![recipe("a", "Old", 150)]).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].doc.as_ref().unwrap().title, "Focaccia v2");
        assert_eq!(back[0].doc.as_ref().unwrap().owner, "me@x");
    }

    #[test]
    fn favourites_are_per_person() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        let fav = |id: &str, on: bool, at: i64| FavouriteChange { recipe_id: id.into(), favourite: on, updated_at: at };
        assert_eq!(s.sync_favourites("me@x", vec![fav("a", true, 10), fav("b", true, 10)]).unwrap().len(), 2);
        // Hers are her own.
        assert_eq!(s.sync_favourites("her@x", vec![fav("a", true, 5)]).unwrap(), vec![fav("a", true, 5)]);
        // Newest wins; an older change from another device is ignored.
        s.sync_favourites("me@x", vec![fav("a", false, 20)]).unwrap();
        let mine = s.sync_favourites("me@x", vec![fav("a", true, 15)]).unwrap();
        assert!(mine.contains(&fav("a", false, 20)));
        assert_eq!(s.sync_favourites("her@x", vec![]).unwrap(), vec![fav("a", true, 5)]);
    }

    #[test]
    fn private_recipes_stay_private() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        let mut c = recipe("p", "Secret", 100);
        c.doc.as_mut().unwrap().private = true;
        s.sync("me@x", 0, vec![c]).unwrap();
        let (_, got) = s.sync("her@x", 0, vec![]).unwrap();
        assert!(got[0].deleted && got[0].doc.is_none());
        // and she can't overwrite it
        s.sync("her@x", 0, vec![recipe("p", "Hacked", 999)]).unwrap();
        let (_, mine) = s.sync("me@x", 0, vec![]).unwrap();
        assert_eq!(mine[0].doc.as_ref().unwrap().title, "Secret");
    }

    #[test]
    fn sessions() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        let t = s.new_session("me@x").unwrap();
        assert_eq!(s.session_email(&t).unwrap().as_deref(), Some("me@x"));
        assert_eq!(s.session_email("nope").unwrap(), None);
        s.end_session(&t).unwrap();
        assert_eq!(s.session_email(&t).unwrap(), None);
    }
}

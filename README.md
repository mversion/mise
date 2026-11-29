# Mise

A household recipe app for food and cocktails: Windows desktop and Android, synced through a small self-hosted server.

- Paste a recipe (OneNote formatting is fine) and it's structured into components, ingredients, equipment and steps; quantities, timers and temperatures are read from the text.
- Fast search, including by ingredient. Batch scaling, photos, YouTube videos.
- Cook mode: a before-you-start checklist, one step at a time, and timers that ring as real alarms on Android (over the lock screen).
- Google sign-in for an allow-listed household; recipes sync between devices, newest edit wins, private recipes stay private.
- Both apps update themselves from the server.

## Layout

| Folder | What |
|---|---|
| `app/` | The app: Tauri 2 + SvelteKit 5, Rust store (SQLite + FTS5) and sync. Build notes in [app/README.md](app/README.md). |
| `crates/mise-core/` | Shared recipe model and the paste parser. |
| `crates/mise-server/` | Sync server: Axum + SQLite, Google ID-token sign-in, photo store, app update files. |
| `deploy/` | Server setup, Google OAuth clients, redeploy script. See [deploy/README.md](deploy/README.md). |
| `spike/` | The phase 0 spike (paste, lock-screen alarm, YouTube) kept for reference. |

[PLAN.md](PLAN.md) has the design and the roadmap.

Signing keys (Android release key, Windows updater key) are kept out of the repo, in the user profile, with backups on the NAS.

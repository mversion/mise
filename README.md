# Mise

A household recipe app for food and cocktails, for Windows and Android. Page and downloads: **[mversion.com/apps/mise](https://mversion.com/apps/mise/)**

- Paste a recipe (OneNote formatting is fine) or a link to a recipe site, and it's structured into components, ingredients, equipment and steps; quantities, timers and temperatures are read from the text.
- Fast search, including by ingredient. Batch scaling, photos, YouTube videos.
- Cook mode: a before-you-start checklist, one step at a time, and timers that ring as real alarms on Android (over the lock screen).
- **Sync over Wi-Fi:** pair your phones and PCs once with a QR code and they swap recipes directly over your home network, encrypted. No account, no server, nothing in the cloud. Newest edit wins, private recipes stay on their device.
- Send one recipe to anyone as a `.mise` file.
- Updates itself.

## Getting it

Download the newest Windows installer or Android APK from [the Mise page](https://mversion.com/apps/mise/) or [Releases](https://github.com/mversion/mise/releases), then open **Sync** in the app to pair your devices.

Devices sync whenever they're on the same Wi-Fi with Mise open. A PC left on with Mise running keeps everyone in step.

## Two builds

| Build | Sync | Updates from |
|---|---|---|
| Public (`-Public`) | Over Wi-Fi between paired devices | GitHub releases |
| Household | Through a self-hosted server with Google sign-in for an allow-listed household (`crates/mise-server`), set with `MISE_SERVER` at build time | That server |

## Layout

| Folder | What |
|---|---|
| `app/` | The app: Tauri 2 + SvelteKit 5, Rust store (SQLite + FTS5), Wi-Fi sync (`src-tauri/src/lan.rs`) and server sync. Build notes in [app/README.md](app/README.md). |
| `crates/mise-core/` | Shared recipe model, the paste parser and the recipe-site reader. |
| `crates/mise-server/` | Optional sync server: Axum + SQLite, Google ID-token sign-in, photo store, app update files. |
| `deploy/` | Server setup, Google OAuth clients, redeploy script. See [deploy/README.md](deploy/README.md). |
| `site/mise/` | The app's page on mversion.com/apps/mise: static HTML, reads the latest release from the GitHub API for its download links. |
| `spike/` | The phase 0 spike (paste, lock-screen alarm, YouTube) kept for reference. |

[PLAN.md](PLAN.md) has the design and the roadmap.

Signing keys (Android release key, Windows updater key) are kept out of the repo.

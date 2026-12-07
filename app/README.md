# Mise app

Tauri 2 + SvelteKit. Rust side in `src-tauri/` (SQLite + FTS5 store in `db.rs`, commands in `lib.rs`), shared model and parser in `../crates/mise-core`.

Data lives in `%APPDATA%\com.mversion.mise\` (`mise.db`, `media\`). First run seeds the focaccia and margarita.

## Build (Windows)

The installer people use, with in-app updates:

```powershell
powershell -File scripts/build-windows.ps1 -Install                 # build, install here
powershell -File scripts/build-windows.ps1 -Publish -Notes "What changed"
```

It builds a signed NSIS installer (`dist-windows/Mise-setup.exe`, installs per user, no admin) with a version taken from the UTC build time, `year.MMDD.HHmm`. `-Publish` uploads `mise-setup-<version>.exe` + `latest.json` to the server (`/app/windows/`, newest 5 kept, copy on the NAS in `Backups/mise-releases/windows`). Running copies check every 6 hours and on Settings → Check for updates, show an Update banner, and Tauri's updater verifies the signature, closes Mise, runs the installer and reopens it.

The updater key is in `%USERPROFILE%/.tauri/mise-updater` (backup on the NAS in `Backups/mise-updater-key`); its public half is `plugins.updater.pubkey` in `tauri.conf.json`. Lose the key and installed copies can't take updates any more (reinstall by hand with a new key).

Quick dev build without the installer (P: is a network share, so build output goes to a local folder):

```powershell
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\mise-build\target-app"
npx tauri build --debug --no-bundle
```

A build made like this has no server built in: it syncs over Wi-Fi only, like the public build. The build scripts set `MISE_SERVER=https://recipes.mversion.com` for household builds; `-Public` leaves it out.

### Public builds and GitHub releases

```powershell
powershell -File scripts/build-windows.ps1 -Public
powershell -File scripts/build-android.ps1 -Release -Public
powershell -File scripts/publish-github.ps1 -Notes "What changed"
```

The public build has no server: it syncs over Wi-Fi (`src-tauri/src/lan.rs`) and takes updates from `https://github.com/mversion/mise/releases/latest/download/latest-<platform>.json`. The scripts put the release files in `dist-windows/public` and `dist-android/public`; `publish-github.ps1` uploads both platforms as one release. Same signing keys as the household builds.

### Wi-Fi sync

Paired devices share a household key (in the QR code / pairing code). Each listens on TCP 47821 (or the next free port) and UDP 47820; they find each other by broadcast and by the address they were last reached at, then swap: manifests (id, updated time) both ways, newer recipes both ways, then missing photos. Every frame is encrypted with the household key (XChaCha20-Poly1305). Private recipes and favourites never leave the device. Android 17 asks for the "Nearby devices" (local network) permission when pairing; Windows may ask to allow Mise on private networks.

To try it on one PC, run a second copy with its own data: set `MISE_DATA_DIR` (a folder outside AppData) and `WEBVIEW2_USER_DATA_FOLDER` before starting `mise.exe`.

`npx tauri dev` for live reload. Keep `@tauri-apps/api` on the same minor version as the `tauri` crate (2.12 now), or the CLI refuses to build.

## Screens

- `/` library: search as you type (titles, ingredients, tags, steps), with/without ingredient filters, food/drinks
- `/recipe?id=` recipe: batches ×1–4 scale quantities, timer chips, video, photo
- `/cook?id=` cook mode: before-you-start checklist, one step at a time, rounds for repeated steps, timers
- `/add` a recipe link (reads the schema.org recipe data most sites publish, downloads the photo) or paste → Structure it → `/edit?draft=1` to check and save
- `/edit?id=` editor: words only; quantities, timers and temperatures are re-read on save
- `/settings` sync: Wi-Fi pairing (QR code or pairing code), and Google sign-in in household builds
- Recipe files: the recipe page's share button saves (Windows) or shares (Android) a `.mise` file with the recipe and its photo; Add recipe → Open a recipe file adds it as a new recipe

## Build (Android)

```powershell
powershell -File scripts/build-android.ps1 -Install
```

Mirrors the project to `%LOCALAPPDATA%\mise-build` (P: can't be used by the Android tooling), adds the native alarm plugin (`src-tauri/android-src/MiseAlarm.kt`) and its manifest entries, builds `dist-android\mise-debug.apk` and, with `-Install`, installs it on the first phone `adb devices` lists. Use `-Release` for the APK people install (`dist-android/mise.apk`, ~12 MB): it's signed with the release key in `%USERPROFILE%/.android/mise-release` (backup on the NAS in `Backups/mise-release-key`). Debug builds use this PC's debug key. Both keys' SHA-1s are registered for Google sign-in. Updates must be signed with the same key as the installed app.

Publish a release to the phones with `-Release -Publish`: it uploads `mise-<code>.apk` + `latest.json` to the server (`/app/android/`, newest 5 kept, copy on the NAS in `Backups/mise-releases`). The app shows an Update banner when the server has a higher version code (minutes since 2026-01-01, set per build; the version name is the same `year.MMDD.HHmm` as on Windows). Server changes deploy with `python deploy/redeploy-server.py`.

HTTP uses reqwest 0.12 with rustls and bundled roots on both platforms (no OpenSSL, nothing to set up on Android).

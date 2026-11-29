# Recipe app plan (working name: **Mise**)

*Mise*, as in *mise en place*: get your tools and ingredients ready before you start. That's the feature you asked for first.

Draft 1, 2026-11-29.

---

## 1. What you asked for

| Need | How the plan covers it |
|---|---|
| Desktop app + Android app | One Tauri 2 codebase builds both (Rust core, web UI) |
| Shared database on mversion.com | Rust API at `recipes.mversion.com`, run in Docker on CT 102 behind the existing Cloudflare Tunnel |
| You and your wife, each with your own recipes | Household model: every recipe has an owner and is either private or shared with the household |
| Login with Google | Google sign-in. The server accepts only the email addresses you allow |
| Images, video links, inline YouTube playback | Images stored on the server and cached on each device. YouTube plays inside the recipe and can jump to a timestamp from a step |
| Tools/supplies list before you start | A "Before you start" checklist on each recipe: equipment plus prep such as "butter at room temperature" |
| Separate ingredient lists (dough, garlic butter) | Recipes are split into components, and each component has its own ingredients |
| Track where you are | Cook mode with checklists and progress per batch, synced so you can start on the PC and carry on with the phone |
| Timers (rest 30, fold, rest 30…) | Timers attached to steps, repeating steps ("fold ×4, 30 min apart"), several timers running at once |
| Fast search, including by ingredient | Local SQLite FTS5 full-text search on each device (instant, works offline) plus ingredient filters |
| Edit on either device | Offline-first sync: edit anywhere, changes merge through the server |
| Paste formatted text | A rich-text paste box (OneNote HTML works) and a "Structure it" step that turns the paste into components, ingredients and timers |
| Food and cocktails | One recipe model with a `drink` type that adds cocktail fields and a "My Bar" inventory |

---

## 2. What popular apps do (research)

**Commercial recipe managers**
- **Paprika**: the long-standing benchmark. Excellent URL import, a one-time purchase, but each platform is bought separately and there's no photo OCR. Its cook mode and grocery list set the bar to copy.
- **Mela** (Apple only): known for its design. Imports plain-text recipes and supports Cooklang syntax.
- **Crouton** (Apple only): a strong cooking mode, including Apple Watch support. Its step-by-step view with timers is the closest thing to what you described.
- **ReciMe**: mobile-first, social-style, with strong "smart import" from Instagram/TikTok/URLs. No OCR, and the free tier is limited.

**Self-hosted options (what you would otherwise install)**
- **Mealie**: the usual pick for households. Polished, good URL import, meal planning, runs on SQLite. Weakness: no built-in recipe scaling.
- **Tandoor**: the most features (nutrition, strong search) but heavy. Needs PostgreSQL.
- **KitchenOwl**: lightweight, native mobile apps, built around shared shopping lists. Its recipe editor is thin.

**Cocktail apps**
- **Jigger, noflair, BarBack, Barkeepr**: all built around a **bar inventory → "what can I make now"** match. noflair adds bottles by barcode scan. BarBack suggests substitutes. Bevnap has batch, syrup and slushy calculators.

**What none of them do well (where your app can be better)**
1. **Multi-component recipes with parallel timelines.** Your focaccia runs the garlic confit (1 h at 180 °C) *in parallel* with the dough's rest/fold cycles. No mainstream app shows that as a timeline.
2. **Batch tracking.** Your OneNote table "Dough 1 / Dough 2 × Fold 1-4" is something no app above models.
3. **A household where each person owns recipes** but you share one library. Most apps are either single-user or one shared bucket.
4. **Messy OneNote paste → structured recipe.** URL import is common, but pasted free text is badly handled everywhere.

*Should you just self-host Mealie?* It's worth 30 minutes to try it, because it covers maybe 50% of this list on day one. It has no real cook mode with parallel timers, no batch tracking, no desktop app and no offline Android app. If those matter (and your list suggests they do), build it.

---

## 3. Architecture

```
 ┌──────────── Windows PC ────────────┐      ┌──────────── Android ────────────┐
 │ Tauri 2 app                        │      │ Tauri 2 app (same code)          │
 │  UI: SvelteKit (or React)          │      │  + Google Credential Manager     │
 │  Rust core: SQLite + FTS5,         │      │  + exact-alarm timers, wake lock │
 │  sync engine, image cache          │      │  + "Share to Mise" target        │
 └──────────────┬─────────────────────┘      └───────────────┬──────────────────┘
                │ HTTPS (JSON + images)                       │
                └──────────────┬──────────────────────────────┘
                     Cloudflare (recipes.mversion.com)
                               │ tunnel (cloudflared, already running)
               ┌───────────────▼─────────────────────┐
               │ CT 102 Docker: mise-server (Rust)    │
               │  Axum + SQLite (WAL) + media folder  │
               │  /auth /sync /media /import          │
               └───────────────┬─────────────────────┘
                               │ nightly backup
                        QNAP \\192.168.68.9\Backups
```

### Why this stack
- **Rust is in the right places.** The Rust server is tiny (around 10-20 MB of RAM) and fast. But the *speed you'll feel* comes from **local-first**: every device keeps a full SQLite copy, so search and browsing never wait on the network. That's what makes it feel instant, more than the server language does.
- **One codebase for desktop and Android.** Tauri 2 targets Windows and Android (and iOS if your wife has an iPhone, which needs a Mac to build). A shared Rust crate (`mise-core`) holds the models, validation, ingredient parser and sync logic, and both the app and the server use it.
- **Why not host on the cPanel side of mversion.com:** shared cPanel hosting can't reliably run a long-lived Rust process. You already route `calibre.mversion.com` through the Cloudflare Tunnel to CT 102, so `recipes.mversion.com` follows the same pattern: one new DNS/tunnel route and one Portainer stack.
- **SQLite on the server** (not Postgres): two users, one file, easy backups. Switching later is straightforward if it's ever needed.

### Alternatives considered
| Option | Verdict |
|---|---|
| Native Kotlin/Compose app + separate desktop app | Best Android feel, but twice the work |
| Flutter | One codebase, but no Rust and a weaker desktop experience |
| PWA only | Least work, but unreliable timers/alarms on Android and no proper desktop app |
| **Tauri 2** | **Recommended.** Rust throughout and one UI. Android support is real but has rough edges, so prove the risky parts first (see §7) |

---

## 4. Data model

Your focaccia, modelled:

```yaml
recipe:
  title: Garlic Butter Focaccia
  kind: food                      # food | drink
  owner: you                      # visibility: household | private
  yield: 1 large tray
  tags: [bread, baking, garlic]
  media:
    - youtube: <url>              # "This Garlic Butter Focaccia Will Change…"
    - image: hero.webp
  before_you_start:               # the tools/supplies checklist
    equipment: [large mixing bowl, large baking tray, tin foil, small oven dish, blender]
    prep: ["Butter (100 g) out of the fridge to room temperature"]
  components:
    - name: Dough
      ingredients:
        - {qty: 500, unit: g,    item: water}
        - {qty: 2,   unit: tsp,  item: yeast}
        - {qty: 1,   unit: tbsp, item: honey}
        - {qty: 1,   unit: tsp,  item: salt}
        - {qty: 3,   unit: tbsp, item: extra virgin olive oil}
        - {qty: 550, unit: g,    item: flour}
    - name: Garlic confit
      ingredients:
        - {qty: 2, unit: bulb, item: garlic, note: "20-25 cloves"}
        - {item: olive oil, note: "to cover"}
    - name: Garlic butter
      ingredients:
        - {qty: 100, unit: g, item: butter, note: room temperature}
        - {item: garlic confit cloves, from: Garlic confit}   # link to a component
        - {qty: 1,   unit: tsp, item: garlic powder}
        - {item: salt, note: to taste}
        - {qty: 0.33, unit: tsp, item: black pepper}
        - {qty: 1,   unit: tsp, item: chili flakes}
        - {qty: 2,   unit: tbsp, item: parsley, note: chopped}
        - {item: garlic-infused oil, from: Garlic confit}
  steps:
    - {component: Dough, text: "Mix wet ingredients, add flour, mix"}
    - {component: Dough, text: "Cover and rest", timer: 30m}
    - {component: Garlic confit, text: "Cover cloves with oil, foil, bake at 180 °C",
       timer: 60m, parallel: true, oven: 180C}
    - {component: Dough, text: "Stretch and fold, then rest",
       repeat: 4, timer_each: 30m, track_per_batch: true}
    - {component: Garlic butter, text: "Blend butter, sieved cloves, spices, parsley, oil until creamy"}
    - {text: "Pour dough into well-oiled tray, spread, cover", timer: 60m}
    - {text: "Drizzle oil, dimple, spread garlic butter, dimple again"}
    - {text: "Preheat oven", oven: 230C, preheat: true}
    - {text: "Bake", timer: 18-20m}
    - {text: "Brush with more garlic butter"}
```

**Tables (server and device):** `users`, `households`, `recipes` (structured content as a JSON doc plus searchable columns), `ingredients` (normalised names and synonyms), `recipe_ingredients` (for ingredient search), `media`, `cook_sessions`, `cook_log`, `ratings` (per user), `favourites` (per user), `bar_inventory`, `shopping_items`, `revisions`.

**Ingredient normalisation:** "garlic", "garlic cloves" and "2 bulbs of garlic" all link to `garlic`. Include synonyms (coriander/cilantro, capsicum/bell pepper, icing sugar/powdered sugar) so ingredient search actually works. Keep metric by default and allow conversion to cups/oz per user.

---

## 5. Features

### 5.1 Cook mode (the core)
- **Mise en place screen first:** check off equipment, prep and every ingredient (grouped by component) before step 1.
- **Batches:** "Making ×2" either doubles quantities *or* tracks Dough 1 and Dough 2 separately, which is your OneNote fold table built in.
- **Timers:**
  - Start from a step. Several named timers run at once ("Dough 2 · Fold 3/4 · 12:40 left").
  - Repeating steps auto-arm the next timer when you tick a fold.
  - Android: exact alarms plus a notification that survives a locked screen. Desktop: system notification and sound.
  - Screen stays awake in cook mode.
- **Timeline planner:** "Ready by 19:00?" works backwards to "start the dough at 15:05, garlic in the oven at 15:35". Parallel components are shown as lanes.
- **Synced session:** start on the PC, carry on with the phone. Your wife can see that you're on Fold 3.
- **Video hooks:** a step can link to a video timestamp ("Watch the fold at 4:32").
- **Cook log:** when you finish, record the date, batches, rating, a photo and notes ("20 min was perfect"). It shows on the recipe as history.

### 5.2 Search
- Instant local FTS5 search across titles, ingredients, tags and notes, with prefix matching as you type.
- Ingredient filter chips: `garlic` + `butter` − `chili`.
- "What can I make with…": rank recipes by how many of the chosen ingredients they use (and, for drinks, by My Bar).
- Filters: food/drink, mine/hers/all, tag, total time, favourites, "not cooked in 6 months".

### 5.3 Adding recipes
1. **Paste formatted text.** A rich-text editor (TipTap/ProseMirror) keeps OneNote formatting. **Structure it** then finds sections, ingredient lines (qty/unit/item), durations ("rest 30 minutes" → 30 m timer), oven temperatures and repeats ("4 to 5 times"). Always show a review screen before saving.
2. **Import from URL:** most recipe sites publish schema.org `Recipe` JSON-LD, which the server fetches and parses.
3. **YouTube link:** pull the title and thumbnail (oEmbed). Drafting a recipe from the video's transcript goes through the Claude Code import (item 6).
4. **Bulk OneNote import:** the Microsoft Graph API can read your OneNote recipe pages as HTML and run them all through "Structure it" in one go.
5. **Android share target:** share from Chrome/YouTube/Instagram → "Save to Mise".
6. **Claude Code import (no API cost):** the server has `POST /api/import`, which accepts recipes in the structured format from §4 and drops them into a review queue in the app. A Claude Code session on your subscription reads OneNote pages, photos, transcripts or messy text, structures them, and posts them there. You approve or fix each one in the app. Claude Code authenticates with a personal access token you create in the app's settings (Google sign-in is interactive, so scripts can't use it).

### 5.4 Cocktails
- Extra fields: glass, ice, method (shake/stir/build/blend), garnish, dilution.
- **My Bar:** tick the bottles, syrups and juices you have. Show "Ready to make" and "Missing one ingredient". Suggest substitutes (Cointreau ↔ triple sec).
- **Party batching:** scale to N serves with water added for dilution, for a pre-batched bottle.
- ml/oz toggle.

### 5.5 Sharing between you two
- A household of two. Each recipe has an owner. Shared is the default, private is optional.
- Either of you can edit shared recipes (it's a family cookbook), with revision history so nothing is lost. Or keep edit rights with the owner and let the other use **Copy to my recipes**. Your choice (see §8).
- Ratings, favourites and cook logs are per person ("She ★★★★★, you ★★★").

### 5.6 Extras (later)
- Shopping list from selected recipes, quantities merged, shared between both phones.
- **Home Assistant hook:** when a timer ends, announce it on a speaker, flash WLED-Hallway and push a notification. One webhook call from the server.
- Baker's percentages for bread (your focaccia is 91% hydration). Scale by any ingredient ("I only have 400 g flour").
- Export to Markdown/Cooklang/PDF, so your recipes never get locked in.
- Meal planner (low priority).

---

## 6. Sync, auth, media

**Sync (offline-first, keep it simple for 2 users):**
- Every record has a UUIDv7 id, `updated_at` (hybrid logical clock), `updated_by` and a `deleted` tombstone.
- The device writes locally first and queues changes in an outbox. `POST /sync` pushes the outbox and pulls everything since the last server cursor.
- Conflicts: last write wins per record. The losing version goes to `revisions`, so you can restore it. With two people, real conflicts will be rare. CRDTs (Automerge/Yjs) would be overkill.
- Cook sessions sync on every tick, so the other device updates within a second or two. Use a WebSocket/SSE "poke" to trigger an immediate pull.

**Google login:**
- Scopes `openid email profile` only. No Google app verification review is needed, and OAuth "testing" mode is fine for two users.
- Desktop: system browser + PKCE + loopback redirect. Android: Credential Manager (`tauri-plugin-google-auth`).
- The server verifies Google's ID token, checks the email against an allowlist (your two addresses) and issues its own refresh/access tokens. The app stays logged in.

**Images and video:**
- Upload once. The server stores them by content hash and makes WebP thumbnails. Devices cache them lazily and keep favourites for offline use.
- YouTube: known risk. Embeds inside webviews often fail with **Error 153** because the webview sends no `Referer` header. Fix: iframe a tiny embed page served from `https://recipes.mversion.com/embed/<id>` (a real https origin with a proper referrer policy), and add a fallback "Open in YouTube" button.

**Backups:** a nightly SQLite `.backup` plus the media folder copied to the QNAP Backups share, with 30 days kept.

---

## 7. Phased roadmap

**Status (2026-11-29):** Phase 0 spike passed on the Pixel 9 Pro XL (paste, lock-screen alarm, app swiped away, YouTube). Google sign-in not tested yet. The real app is started in `app/` as a local-only Windows build: library with FTS5 search and ingredient filters, recipe page with batch scaling, cook mode (checklist, rounds, timers), paste → structure → edit. Server (`crates/mise-server`, Axum + SQLite) is deployed on CT 102 port 8095 as Portainer stack `mise`, and the app syncs with it (tested end to end against a local copy with two test accounts). Google sign-in is set up (project mise-516204, see `deploy/google-clients.md`) and works from Windows. Public at https://recipes.mversion.com (tunnel MHOME); the Windows app syncs through it. Android build of `app/` installs and runs on the Pixel (phone layout with bottom tabs). Google sign-in works on Windows and both phones; photos and sync both ways; Android updates itself from the server (`/app/android/`). Windows has a signed NSIS installer (`app/scripts/build-windows.ps1`) that updates itself the same way (`/app/windows/`, Tauri updater). Code is on GitHub (mversion/mise, private). See `app/README.md` and `deploy/README.md`.

| Phase | Scope | Done when |
|---|---|---|
| **0. Spike (de-risk)** | Tauri Android "hello" that does: Google sign-in, plays a YouTube embed, fires an exact-alarm timer notification with the screen locked, accepts a OneNote paste | All 4 work on your phone. If any fails badly, reconsider native Android |
| **1. MVP** | Server (auth, sync, media) on CT 102 + tunnel. Recipe editor with components, equipment, steps and timers. Images and YouTube. Local search. Household sharing. Windows installer and Android APK | You and your wife both log in, add recipes on either device, and see them on the other |
| **2. Cook mode** | Mise-en-place checklist, timers, repeats, batches, synced session, wake lock, cook log | You bake the focaccia from the app without opening OneNote |
| **3. Import** | Paste → Structure it, URL JSON-LD import, Android share target, `/api/import` + review queue + personal access tokens, then the bulk OneNote migration from a Claude Code session | Your OneNote recipes are migrated |
| **4. Cocktails** | Drink fields, My Bar, "what can I make", batching | |
| **5. Extras** | Shopping list, timeline planner, HA hook, exports | |

Distribution: Windows `.msi` from GitHub Releases with Tauri's built-in updater. Android: sideloaded APK (two users, so no Play Store needed), signed with one key whose SHA-1 is registered in Google Cloud for sign-in.

Repo layout:
```
recipe-app/
  crates/mise-core/     shared models, ingredient parser, sync logic
  crates/mise-server/   Axum API, Dockerfile
  app/                  Tauri 2 app (src-tauri + SvelteKit UI)
  deploy/               Portainer stack, cloudflared route notes
```

---

## 8. Decisions

Decided 2026-11-29:
1. **Phones:** both Android. One APK for both of you, no iOS build needed.
2. **Editing shared recipes:** either of you can edit anything shared. Revision history keeps every old version.
3. **Mealie:** skipped. We build our own.

Still open:
4. **Hosting:** homelab CT 102 behind the Cloudflare Tunnel (recommended), or a small VPS if you want it independent of the house.
5. **UI framework:** SvelteKit (lighter, my pick) or React (bigger ecosystem).
6. **AI import: subscription only (decided).** No Claude API key and no per-use cost. The app's own rule-based parser handles everyday pastes. The bulk OneNote migration, cookbook photos, YouTube transcripts and messy pastes are done from a Claude Code session, which posts structured recipes to the server's import API. If an in-app AI button is wanted later, it can be added as a separate pay-per-use step (about $0.003-0.09 per recipe, depending on the model).

---

## Sources
- [Best Recipe Management Software in 2026: 9 Apps Tested (Cooklang blog, which has its own product)](https://cooklang.org/blog/48-best-recipe-management-software/)
- [Mealie vs Paprika vs KitchenOwl vs Cooklang (2026)](https://cooklang.org/blog/09-cooklang-vs-paprika-vs-mealie/)
- [Tandoor vs Mealie vs KitchenOwl](https://cooklang.org/blog/42-tandoor-vs-mealie-vs-kitchenowl/)
- [Best Self-Hosted Recipe Managers in 2026 (selfhosting.sh)](https://selfhosting-sh.pages.dev/best/recipes/)
- [The 12 Best Cooking and Recipe Apps for 2026](https://savedelete.com/article/rocking-cooking-recipe-apps/)
- [Jigger](https://apps.apple.com/app/id6759573682) · [noflair](https://apps.apple.com/us/app/noflair/id1550567225) · [BarBack](https://play.google.com/store/apps/details?id=jlink.barback) · [Barkeepr](https://apps.apple.com/app/id6757448732)
- [Tauri 2.0 stable release](https://v2.tauri.app/de/blog/tauri-20/) · [Tauri CI/CD + Android lessons](https://dev.to/dev_michael/my-first-tauri-cicd-pipeline-lessons-from-building-vaultnote-with-sveltekit-17mp)
- [tauri-plugin-google-auth](https://docs.rs/crate/tauri-plugin-google-auth/0.5.1) · [tauri-plugin-notifications](https://github.com/Choochmeque/tauri-plugin-notifications) · [tauri-plugin-schedule-task](https://docs.rs/crate/tauri-plugin-schedule-task/latest/source/Usage.md)
- [YouTube embed Error 153 (Simon Willison)](https://simonwillison.net/2025/Dec/1/youtube-embed-153-error/) · [Error 153 in Android WebView (iframely)](https://iframely.com/help/501993-you-tube-error-153-in-android-web-view)

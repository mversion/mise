# Deploying the Mise server

Runs as the Portainer stack **mise** (id 13, environment 2) on CT 102: container `mise`, port 8095, data in `/mnt/docker-volumes/mise` (`mise.db` and `media/`).

## Update the server

From `recipe-app/`, copy the source to CT 102 and rebuild the image (about a minute once the Rust image is cached):

```bash
tar --force-local --exclude=target -czf mise-src.tgz crates/mise-core crates/mise-server
scp -i ~/.ssh/id_ed25519_proxmox mise-src.tgz root@192.168.68.11:/tmp/
ssh -i ~/.ssh/id_ed25519_proxmox root@192.168.68.11 'pct push 102 /tmp/mise-src.tgz /root/mise-src.tgz && pct exec 102 -- bash -c "rm -rf /root/mise-build && mkdir /root/mise-build && tar --no-same-owner -xzf /root/mise-src.tgz -C /root/mise-build && cd /root/mise-build && docker build -f crates/mise-server/Dockerfile -t mise-server:latest ."'
```

Then redeploy the stack in Portainer (Stacks → mise → Update the stack) so the container picks up the new image.

## Settings (stack environment variables)

| Variable | What |
|---|---|
| `MISE_ALLOWED_EMAILS` | Google accounts allowed in, comma-separated |
| `MISE_GOOGLE_WEB_CLIENT_ID` | OAuth "Web application" client ID (Android asks Google for a token for this audience) |
| `MISE_GOOGLE_DESKTOP_CLIENT_ID` | OAuth "Desktop app" client ID (Windows) |
| `MISE_GOOGLE_DESKTOP_CLIENT_SECRET` | that desktop client's secret (Google treats desktop secrets as non-confidential; the server hands it to the Windows app) |
| `MISE_DEV_LOGIN` | keep `0`. `1` allows sign-in without Google, for local testing only |

## Google sign-in setup (one-off)

In [Google Cloud Console](https://console.cloud.google.com/), project **Mise**:

1. **OAuth consent screen**: External, app name "Mise". Leave it in **Testing**, add both Gmail accounts as **test users**. Scopes `openid`, `email`, `profile` only.
2. **Credentials → Create credentials → OAuth client ID**, three times:
   - **Desktop app**, name "Mise Windows" → client ID and secret go in `MISE_GOOGLE_DESKTOP_CLIENT_ID` / `_SECRET`.
   - **Web application**, name "Mise web" (no redirect URIs needed) → client ID goes in `MISE_GOOGLE_WEB_CLIENT_ID`.
   - **Android**, name "Mise Android", package `com.mversion.mise`, SHA-1 of the signing key (debug key on this PC: `F4:51:0A:C8:A1:F9:F2:DA:B8:AF:6E:4C:08:13:97:46:51:D1:9A:6B`). Nothing to copy from this one.
3. Put the values in the stack's environment variables in Portainer and update the stack.

## Public address

Cloudflare Tunnel public hostname `recipes.mversion.com` → `http://192.168.68.4:8095` (added in the Cloudflare Zero Trust dashboard; routes can't be set with the DNS token).

## Backups

Everything is in `/mnt/docker-volumes/mise`. Copying `mise.db` while the server runs is safe enough for a home backup (SQLite WAL), or use `sqlite3 mise.db ".backup /path/backup.db"`.

## App updates

The server also hands out app updates, without sign-in: `/app/android/` (`latest.json` + `mise-<code>.apk`) and `/app/windows/` (`latest.json` + `mise-setup-<version>.exe`), from `/mnt/docker-volumes/mise/app/`. The build scripts publish there (`app/scripts/build-android.ps1 -Release -Publish`, `app/scripts/build-windows.ps1 -Publish`). Signing keys, never in the repo: Android `%USERPROFILE%\.android\mise-release`, Windows updater `%USERPROFILE%\.tauri\mise-updater`; both backed up under `\192.168.68.9\Backups`.

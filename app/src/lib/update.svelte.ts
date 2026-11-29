// App updates from the Mise server, on both platforms.
// Android: compare the installed build with the server's latest.json, then
// download, verify and hand the APK to Android's installer.
// Windows: Tauri's updater plugin (signed NSIS installer); the app closes
// while the installer runs and reopens afterwards.

import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { listen } from '@tauri-apps/api/event';
import { isAndroid } from './timers.svelte';

type Release = { version_code: number; version_name: string; file: string; sha256: string; size: number; built: string };
type AppInfo = { versionCode: number; versionName: string; canInstall: boolean };
type DesktopUpdate = { version: string; current: string; notes: string | null };

const native = <T>(cmd: string, payload: Record<string, unknown> = {}) => invoke<T>('alarm', { cmd, payload });

class Updates {
  installed = $state<AppInfo | null>(null);
  latest = $state<Release | null>(null);
  desktop = $state<DesktopUpdate | null>(null);
  /** Windows: the version running now. */
  version = $state('');
  /** Set once a check has come back. */
  checked = $state(false);
  state = $state<'idle' | 'checking' | 'downloading' | 'installing' | 'needs-permission' | 'error'>('idle');
  message = $state('');
  progress = $state(0);
  dismissed = $state(false);

  get available() {
    if (!isAndroid) return !!this.desktop;
    return !!this.latest && !!this.installed && this.latest.version_code > this.installed.versionCode;
  }

  /** "Version …" line for settings. */
  get installedLabel() {
    if (isAndroid) return this.installed ? `${this.installed.versionName} (build ${this.installed.versionCode})` : '…';
    return this.version || '…';
  }

  /** Detail under "New version of Mise". */
  get detail() {
    if (this.state === 'downloading') return this.progress ? `Downloading… ${Math.round(this.progress * 100)}%` : 'Downloading…';
    if (this.state === 'installing') return isAndroid ? "Opening Android's installer…" : 'Installing; Mise will reopen in a moment.';
    if (this.state === 'needs-permission') return 'Allow "Install unknown apps" for Mise, then come back and tap Update.';
    if (this.state === 'error') return this.message;
    if (!isAndroid) return this.desktop ? `Version ${this.desktop.version}${this.desktop.notes ? ` · ${this.desktop.notes}` : ''}` : '';
    const l = this.latest;
    return `${l?.built ? `Built ${l.built}` : ''}${l?.size ? ` · ${fmtSize(l.size)}` : ''}`;
  }

  constructor() {
    setTimeout(() => this.check(true), 4000);
    setInterval(() => this.check(true), 6 * 3600 * 1000);
    if (isAndroid) {
      // Back from Android's settings or installer: re-read what's installed.
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible') this.check(true);
      });
    } else {
      getVersion().then((v) => (this.version = v)).catch(() => {});
      listen<{ done: number; total: number | null }>('update-progress', (e) => {
        if (e.payload.total) this.progress = e.payload.done / e.payload.total;
        if (e.payload.total && e.payload.done >= e.payload.total) this.state = 'installing';
      }).catch(() => {});
    }
  }

  async check(quiet = false) {
    if (this.state === 'downloading' || this.state === 'installing') return;
    if (!quiet) this.state = 'checking';
    try {
      if (isAndroid) {
        this.installed = await native<AppInfo>('appInfo');
        this.latest = await invoke<Release | null>('latest_release');
      } else {
        this.desktop = await invoke<DesktopUpdate | null>('desktop_update_check');
      }
      this.checked = true;
      if (this.state === 'checking' || this.state === 'needs-permission' || this.state === 'error') this.state = 'idle';
    } catch (e) {
      if (!quiet) {
        this.state = 'error';
        this.message = typeof e === 'string' ? e : String(e);
      }
    }
  }

  async install() {
    this.message = '';
    this.progress = 0;
    try {
      if (!isAndroid) {
        this.state = 'downloading';
        // Windows closes the app to run the installer, which reopens it.
        await invoke('desktop_update_install');
        this.state = 'installing';
        return;
      }
      if (!this.latest) return;
      this.installed = await native<AppInfo>('appInfo');
      if (!this.installed.canInstall) {
        this.state = 'needs-permission';
        await native('openInstallSettings');
        return;
      }
      this.state = 'downloading';
      const path = await invoke<string>('download_release', { release: this.latest });
      this.state = 'installing';
      await native('installApk', { path });
      // Android's installer takes over; when it's done the app restarts.
    } catch (e) {
      this.state = 'error';
      this.message = typeof e === 'string' ? e : String(e);
    }
  }
}

export const updates = new Updates();

export function fmtSize(bytes: number) {
  return bytes > 1e6 ? `${(bytes / 1e6).toFixed(1)} MB` : `${Math.round(bytes / 1e3)} KB`;
}

// Sign-in and sync state, mirrored from the Rust side (src-tauri/src/sync.rs).

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { signIn } from '@choochmeque/tauri-plugin-google-auth-api';
import { isAndroid } from './timers.svelte';

export type UserInfo = { email: string; name: string; picture: string };

export type SyncStatus = {
  signed_in: boolean;
  server: string;
  email: string;
  name: string;
  state: 'idle' | 'syncing' | 'ok' | 'offline' | 'error' | 'signed_out';
  message: string;
  last_sync: number;
  pulled: number;
  household: UserInfo[];
};

export type ServerConfig = {
  google_web_client_id: string;
  google_desktop_client_id: string;
  google_desktop_client_secret: string;
  dev_login: boolean;
};

class SyncStore {
  status = $state<SyncStatus | null>(null);
  /** Bumps whenever a sync brought in changes, so screens can reload. */
  version = $state(0);

  constructor() {
    invoke<SyncStatus>('sync_status').then((s) => (this.status = s));
    listen<SyncStatus>('sync', (e) => {
      this.status = e.payload;
      if (e.payload.state === 'ok' && e.payload.pulled > 0) this.version++;
    });
  }

  /** "You", or the household member's first name, for a recipe's owner. */
  ownerName(email: string | null | undefined): string {
    if (!email) return '';
    if (email === this.status?.email) return 'You';
    const u = this.status?.household.find((h) => h.email === email);
    return (u?.name || email).split(/[ @]/)[0];
  }

  async config() {
    return invoke<ServerConfig>('server_config');
  }

  async setServer(url: string) {
    this.status = await invoke<SyncStatus>('set_server', { url });
  }

  async signInWithGoogle() {
    const cfg = await this.config();
    const clientId = isAndroid ? cfg.google_web_client_id : cfg.google_desktop_client_id;
    if (!clientId) throw new Error("The server doesn't have Google sign-in set up yet.");
    const r = await signIn({
      clientId,
      clientSecret: isAndroid ? undefined : cfg.google_desktop_client_secret,
      scopes: ['openid', 'email', 'profile'],
    });
    if (!r.idToken) throw new Error('Google sign-in returned no ID token.');
    this.status = await invoke<SyncStatus>('login_google', { idToken: r.idToken });
  }

  async devLogin(email: string) {
    this.status = await invoke<SyncStatus>('login_dev', { email });
  }

  async signOut() {
    this.status = await invoke<SyncStatus>('sign_out');
  }

  async syncNow() {
    try {
      this.status = await invoke<SyncStatus>('sync_now');
    } catch {
      this.status = await invoke<SyncStatus>('sync_status');
    }
  }
}

export const sync = new SyncStore();

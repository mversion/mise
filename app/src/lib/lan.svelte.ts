// Sync over the home Wi-Fi, mirrored from the Rust side (src-tauri/src/lan.rs).

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { isAndroid } from './timers.svelte';
import { sync } from './sync.svelte';

export type LanPeer = { id: string; name: string; last_sync: number; online: boolean };

export type LanStatus = {
  paired: boolean;
  me: string;
  name: string;
  peers: LanPeer[];
  syncing: boolean;
  last_sync: number;
  pulled: number;
  error: string;
};

export type Invite = { code: string; svg: string; addresses: string[] };
export type JoinResult = { name: string; reached: boolean; pulled: number };

const native = <T>(cmd: string, payload: Record<string, unknown> = {}) => invoke<T>('alarm', { cmd, payload });

/** Android: the "devices on your local network" permission, and the Wi-Fi
 *  multicast lock that lets the phone hear the other devices' broadcasts. */
async function androidNetwork(on: boolean) {
  if (!isAndroid) return;
  if (on) {
    const r = await native<{ granted: boolean }>('localNetwork');
    if (!r.granted) throw new Error('Mise needs the "Nearby devices" permission to find your other devices on the Wi-Fi.');
  }
  await native('multicast', { on }).catch(() => {});
}

class LanStore {
  status = $state<LanStatus | null>(null);

  constructor() {
    invoke<LanStatus>('lan_status').then((s) => {
      this.status = s;
      if (s.paired) androidNetwork(true).catch(() => {});
    });
    listen<LanStatus>('lan', (e) => {
      this.status = e.payload;
      if (e.payload.pulled > 0) sync.version++;
    });
    // Back in front: look for the others straight away.
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible' && this.status?.paired) this.syncNow();
    });
  }

  get online() {
    return this.status?.peers.filter((p) => p.online) ?? [];
  }

  async invite(name: string) {
    await androidNetwork(true);
    const inv = await invoke<Invite>('lan_invite', { name });
    this.status = await invoke<LanStatus>('lan_status');
    return inv;
  }

  async join(code: string, name: string) {
    await androidNetwork(true);
    const r = await invoke<JoinResult>('lan_join', { code, name });
    this.status = await invoke<LanStatus>('lan_status');
    if (r.pulled > 0) sync.version++;
    return r;
  }

  async rename(name: string) {
    this.status = await invoke<LanStatus>('lan_set_name', { name });
  }

  async forget(id: string) {
    this.status = await invoke<LanStatus>('lan_forget', { id });
  }

  async leave() {
    this.status = await invoke<LanStatus>('lan_leave');
    await androidNetwork(false);
  }

  async syncNow() {
    this.status = await invoke<LanStatus>('lan_sync_now');
  }
}

export const lan = new LanStore();

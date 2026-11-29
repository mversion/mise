// Cooking timers. On Android each timer is also handed to the OS as a real
// alarm (native AlarmPlugin, src-tauri/android-src/MiseAlarm.kt): it rings on
// the alarm stream until stopped, over the lock screen, with the app closed.
// On desktop the app itself raises the notification.

import { invoke } from '@tauri-apps/api/core';
import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification';

export type AlarmStatus = { exactAlarms: boolean; fullScreen: boolean; notifications: boolean };

function nativeAlarm<T = unknown>(cmd: string, payload: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>('alarm', { cmd, payload });
}

export type RunningTimer = {
  id: number;
  label: string;
  durationS: number;
  startedAt: number;
  endsAt: number;
  fired: boolean;
};

export const isAndroid = /Android/i.test(navigator.userAgent);
const KEY = 'mise-spike-timers';

export function fmtDuration(totalS: number): string {
  const s = Math.max(0, Math.round(totalS));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (h) return `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
  return `${m}:${String(sec).padStart(2, '0')}`;
}

export function fmtShort(totalS: number): string {
  if (totalS % 3600 === 0) return `${totalS / 3600} h`;
  if (totalS >= 3600) return `${Math.floor(totalS / 3600)} h ${Math.round((totalS % 3600) / 60)} min`;
  if (totalS % 60 === 0) return `${totalS / 60} min`;
  return `${totalS} s`;
}

function load(): RunningTimer[] {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '[]');
  } catch {
    return [];
  }
}

class TimerStore {
  list = $state<RunningTimer[]>(load());
  now = $state(Date.now());
  log = $state<string[]>([]);
  permission = $state<'unknown' | 'granted' | 'denied'>('unknown');
  wakeLock = $state<'off' | 'on' | 'unsupported' | 'error'>('off');
  alarm = $state<AlarmStatus | null>(null);
  #audio: AudioContext | null = null;
  #sentinel: WakeLockSentinel | null = null;

  constructor() {
    setInterval(() => {
      this.now = Date.now();
      this.#check();
    }, 250);
    if (isAndroid) {
      setTimeout(() => this.refreshAlarmStatus(), 500);
      // re-check after coming back from the system settings screen
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible') this.refreshAlarmStatus();
      });
    }
  }

  note(msg: string) {
    const t = new Date().toLocaleTimeString();
    this.log = [`${t}  ${msg}`, ...this.log].slice(0, 30);
  }

  #save() {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.list));
    } catch {
      /* storage unavailable: timers still work for this session */
    }
  }

  async ensurePermission(): Promise<boolean> {
    try {
      let ok = await isPermissionGranted();
      if (!ok) ok = (await requestPermission()) === 'granted';
      this.permission = ok ? 'granted' : 'denied';
      if (isAndroid) await this.refreshAlarmStatus();
      return ok;
    } catch (e) {
      this.note(`permission/channel error: ${e}`);
      return false;
    }
  }

  async start(label: string, seconds: number) {
    this.#unlockAudio();
    const id = Math.floor(Math.random() * 2_000_000_000) + 1;
    const startedAt = Date.now();
    const t: RunningTimer = { id, label, durationS: seconds, startedAt, endsAt: startedAt + seconds * 1000, fired: false };
    this.list = [...this.list, t];
    this.#save();

    const ok = await this.ensurePermission();
    if (isAndroid && ok) {
      try {
        await nativeAlarm('schedule', { id, at: t.endsAt, title: label, body: `${fmtShort(seconds)} timer finished` });
        this.note(`scheduled OS alarm #${id} for ${new Date(t.endsAt).toLocaleTimeString()}`);
      } catch (e) {
        this.note(`schedule failed: ${e}`);
      }
    } else {
      this.note(`started "${label}" (${fmtShort(seconds)}), app will notify`);
    }
  }

  async stop(id: number) {
    if (isAndroid) {
      try {
        await nativeAlarm('cancel', { id });
      } catch (e) {
        this.note(`cancel failed: ${e}`);
      }
    }
    this.list = this.list.filter((t) => t.id !== id);
    this.#save();
  }

  async refreshAlarmStatus() {
    try {
      this.alarm = await nativeAlarm<AlarmStatus>('status');
    } catch (e) {
      this.note(`alarm status error: ${e}`);
    }
  }

  async openFullScreenSettings() {
    try {
      await nativeAlarm('openFullScreenSettings');
    } catch (e) {
      this.note(`settings error: ${e}`);
    }
  }

  #check() {
    let changed = false;
    for (const t of this.list) {
      if (!t.fired && this.now >= t.endsAt) {
        t.fired = true;
        changed = true;
        const lateS = Math.round((this.now - t.endsAt) / 1000);
        this.note(`"${t.label}" finished${lateS > 2 ? ` (app noticed ${lateS}s late)` : ''}`);
        this.#beep();
        navigator.vibrate?.([300, 150, 300, 150, 300]);
        if (!isAndroid && this.permission !== 'denied') {
          sendNotification({ title: `⏰ ${t.label}`, body: `${fmtShort(t.durationS)} timer finished` });
        }
      }
    }
    if (changed) {
      this.list = [...this.list];
      this.#save();
    }
  }

  #unlockAudio() {
    if (!this.#audio) this.#audio = new AudioContext();
    if (this.#audio.state === 'suspended') this.#audio.resume();
  }

  #beep() {
    const ctx = this.#audio;
    if (!ctx) return;
    for (let i = 0; i < 3; i++) {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.frequency.value = 880;
      g.gain.value = 0.25;
      o.connect(g).connect(ctx.destination);
      const at = ctx.currentTime + i * 0.35;
      o.start(at);
      o.stop(at + 0.2);
    }
  }

  async toggleWakeLock() {
    if (!('wakeLock' in navigator)) {
      this.wakeLock = 'unsupported';
      return;
    }
    try {
      if (this.#sentinel) {
        await this.#sentinel.release();
        this.#sentinel = null;
        this.wakeLock = 'off';
      } else {
        this.#sentinel = await navigator.wakeLock.request('screen');
        this.#sentinel.addEventListener('release', () => {
          this.#sentinel = null;
          this.wakeLock = 'off';
        });
        this.wakeLock = 'on';
      }
    } catch (e) {
      this.wakeLock = 'error';
      this.note(`wake lock error: ${e}`);
    }
  }
}

export const timers = new TimerStore();

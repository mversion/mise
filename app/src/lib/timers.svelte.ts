// Cooking timers, shared by every screen.
// Android: each timer is also a real alarm (native AlarmPlugin) that rings
// over the lock screen with the app closed. Desktop: the app beeps and raises
// a Windows notification itself, so it must stay open (minimised is fine).

import { invoke } from '@tauri-apps/api/core';
import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification';
import { fmtShort } from './format';

export type RunningTimer = {
  id: number;
  label: string;
  recipeId: string | null;
  recipeTitle: string;
  durationS: number;
  endsAt: number;
  fired: boolean;
};

export const isAndroid = /Android/i.test(navigator.userAgent);
const KEY = 'mise-timers';

function load(): RunningTimer[] {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '[]');
  } catch {
    return [];
  }
}

export type AlarmStatus = { exactAlarms: boolean; fullScreen: boolean; notifications: boolean };

class Timers {
  list = $state<RunningTimer[]>(load());
  /** Android: what the alarms are allowed to do (null until checked). */
  alarm = $state<AlarmStatus | null>(null);
  now = $state(Date.now());
  #audio: AudioContext | null = null;
  #asked = false;

  constructor() {
    setInterval(() => {
      this.now = Date.now();
      this.#check();
    }, 250);
    if (isAndroid) {
      setTimeout(() => this.refreshAlarm(), 1500);
      // Back from Android's settings: see whether the switch was turned on.
      // The WebView doesn't always report coming back, so while something
      // still needs allowing, also re-check every few seconds.
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible') this.refreshAlarm();
      });
      window.addEventListener('focus', () => this.refreshAlarm());
      setInterval(() => {
        if (this.alarmNeedsSetup) this.refreshAlarm();
      }, 3000);
    }
  }

  /** Alarms ring either way, but only show the alarm screen with this on. */
  get alarmNeedsSetup() {
    return isAndroid && !!this.alarm && (!this.alarm.fullScreen || !this.alarm.notifications);
  }

  async refreshAlarm() {
    try {
      this.alarm = await invoke<AlarmStatus>('alarm', { cmd: 'status', payload: {} });
    } catch {
      /* not on Android */
    }
  }

  async fixAlarm() {
    if (this.alarm && !this.alarm.notifications) {
      await this.#permission();
      await this.refreshAlarm();
      if (!this.alarm?.fullScreen) await invoke('alarm', { cmd: 'openFullScreenSettings', payload: {} });
      return;
    }
    await invoke('alarm', { cmd: 'openFullScreenSettings', payload: {} });
  }

  get running() {
    return this.list.filter((t) => !t.fired);
  }

  left(t: RunningTimer) {
    return Math.max(0, (t.endsAt - this.now) / 1000);
  }

  #save() {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.list));
    } catch {
      /* storage unavailable: timers still run for this session */
    }
  }

  async #permission(): Promise<boolean> {
    try {
      if (await isPermissionGranted()) return true;
      if (this.#asked) return false;
      this.#asked = true;
      return (await requestPermission()) === 'granted';
    } catch {
      return false;
    }
  }

  async start(label: string, seconds: number, recipeId: string | null = null, recipeTitle = '') {
    this.#unlockAudio();
    const id = Math.floor(Math.random() * 2_000_000_000) + 1;
    const t: RunningTimer = { id, label, recipeId, recipeTitle, durationS: seconds, endsAt: Date.now() + seconds * 1000, fired: false };
    this.list = [...this.list, t];
    this.#save();
    const ok = await this.#permission();
    if (isAndroid && ok) {
      try {
        await invoke('alarm', {
          cmd: 'schedule',
          payload: { id, at: t.endsAt, title: label, body: recipeTitle ? `${recipeTitle} · ${fmtShort(seconds)}` : fmtShort(seconds) },
        });
      } catch (e) {
        console.warn('alarm schedule failed', e);
      }
    }
    return t;
  }

  /** Add (or take away) time from a running timer. */
  async adjust(id: number, deltaS: number) {
    const t = this.list.find((x) => x.id === id);
    if (!t) return;
    const left = this.left(t) + deltaS;
    await this.stop(id);
    if (left > 0) await this.start(t.label, Math.round(left), t.recipeId, t.recipeTitle);
  }

  async stop(id: number) {
    if (isAndroid) {
      try {
        await invoke('alarm', { cmd: 'cancel', payload: { id } });
      } catch {
        /* already gone */
      }
    }
    this.list = this.list.filter((t) => t.id !== id);
    this.#save();
  }

  clearFired() {
    this.list = this.list.filter((t) => !t.fired);
    this.#save();
  }

  #check() {
    let changed = false;
    for (const t of this.list) {
      if (!t.fired && this.now >= t.endsAt) {
        t.fired = true;
        changed = true;
        this.#beep();
        if (!isAndroid) {
          sendNotification({ title: `⏰ ${t.label}`, body: t.recipeTitle ? `${t.recipeTitle} · ${fmtShort(t.durationS)} is up` : `${fmtShort(t.durationS)} is up` });
        }
      }
    }
    if (changed) {
      this.list = [...this.list];
      this.#save();
    }
  }

  #unlockAudio() {
    try {
      this.#audio ??= new AudioContext();
      if (this.#audio.state === 'suspended') this.#audio.resume();
    } catch {
      /* no audio */
    }
  }

  #beep() {
    const ctx = this.#audio;
    if (!ctx) return;
    for (let i = 0; i < 6; i++) {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.frequency.value = i % 2 ? 660 : 880;
      g.gain.value = 0.2;
      o.connect(g).connect(ctx.destination);
      const at = ctx.currentTime + i * 0.3;
      o.start(at);
      o.stop(at + 0.18);
    }
  }
}

export const timers = new Timers();

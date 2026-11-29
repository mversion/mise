<script lang="ts">
  import { timers, fmtDuration, isAndroid } from './timers.svelte';

  const presets: [string, number][] = [
    ['10 s', 10],
    ['1 min', 60],
    ['2 min', 120],
    ['5 min', 300],
    ['30 min', 1800],
  ];
</script>

<section>
  <p class="muted">
    {#if isAndroid}
      Each timer is also set as a real Android alarm: it rings until you press Stop, over the lock screen. Test: start
      a 1 or 2 minute timer, lock the phone, and check it rings on time. Then try again after swiping the app away.
    {:else}
      On Windows the app raises the notification itself, so it needs to keep running (minimised is fine).
    {/if}
  </p>

  <div class="row">
    {#each presets as [label, s]}
      <button onclick={() => timers.start(`Test ${label}`, s)}>{label}</button>
    {/each}
  </div>

  {#each timers.list as t (t.id)}
    {@const left = (t.endsAt - timers.now) / 1000}
    <div class="card timer-card" class:done={t.fired}>
      <div>
        <div class="label">{t.label}</div>
        <div class="big">{t.fired ? 'Done' : fmtDuration(left)}</div>
        <div class="bar"><div style="width: {Math.min(100, (1 - left / t.durationS) * 100)}%"></div></div>
      </div>
      <button onclick={() => timers.stop(t.id)}>{t.fired ? 'Clear' : 'Cancel'}</button>
    </div>
  {:else}
    <p class="muted">No timers running. Start one here or from a step on the Paste tab.</p>
  {/each}

  <div class="card">
    <h3>Keep screen awake</h3>
    <div class="row">
      <button onclick={() => timers.toggleWakeLock()}>{timers.wakeLock === 'on' ? 'Release' : 'Keep awake'}</button>
      <span class="muted">Wake lock: {timers.wakeLock}</span>
    </div>
  </div>

  <div class="card">
    <h3>Notifications: {timers.permission}</h3>
    {#if isAndroid && timers.alarm}
      <p class="muted">
        Exact alarms: {timers.alarm.exactAlarms ? 'yes' : 'NO'} · full-screen alarm: {timers.alarm.fullScreen ? 'yes' : 'NO'}
        · notifications: {timers.alarm.notifications ? 'on' : 'OFF'}
      </p>
    {/if}
    <div class="row">
      <button onclick={() => timers.ensurePermission()}>Request permission</button>
      {#if isAndroid && timers.alarm && !timers.alarm.fullScreen}
        <button class="primary" onclick={() => timers.openFullScreenSettings()}>Allow full-screen alarm</button>
      {/if}
    </div>
  </div>

  <div class="card">
    <h3>Log</h3>
    {#each timers.log as l}<div class="log">{l}</div>{:else}<p class="muted">Nothing yet.</p>{/each}
  </div>
</section>

<style>
  .timer-card {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  .timer-card > div {
    flex: 1;
  }
  .label {
    font-size: 13px;
    color: var(--muted);
  }
  .big {
    font-size: 34px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .done .big {
    color: var(--accent);
  }
  .bar {
    height: 6px;
    background: var(--line);
    border-radius: 3px;
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--accent);
  }
  .log {
    font: 12px ui-monospace, monospace;
    padding: 2px 0;
  }
</style>

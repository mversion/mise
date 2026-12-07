<script lang="ts">
  import '@fontsource-variable/inter';
  import '@fontsource-variable/bricolage-grotesque';
  import { page } from '$app/state';
  import Icon from '$lib/Icon.svelte';
  import { timers } from '$lib/timers.svelte';
  import { cook, Doing } from '$lib/cook.svelte';
  import { fmtClock } from '$lib/format';
  import { loadMediaDir } from '$lib/api';
  import { sync } from '$lib/sync.svelte';
  import { lan } from '$lib/lan.svelte';
  import { updates } from '$lib/update.svelte';

  let { children } = $props();
  let ready = $state(false);
  loadMediaDir().finally(() => (ready = true));

  let path = $derived(page.url.pathname);
  let fullScreen = $derived(path.startsWith('/cook'));
  let kind = $derived(page.url.searchParams.get('kind') ?? '');
  let fav = $derived(page.url.searchParams.get('fav') === '1');
  let onLibrary = $derived(path === '/');
  // Wi-Fi sync, when this device isn't signed in to a server.
  let wifi = $derived(!sync.status?.signed_in && lan.status?.paired ? lan.status : null);
  let wifiState = $derived(wifi?.syncing ? 'syncing' : lan.online.length ? 'ok' : 'idle');
  let wifiText = $derived(
    wifi?.syncing ? 'Syncing…' : lan.online.length ? `With ${lan.online.map((p) => p.name).join(', ')}` : 'Looking for your devices',
  );

  const nav = [
    { href: '/', label: 'Recipes', icon: 'book', match: () => onLibrary && !kind && !fav },
    { href: '/?kind=food', label: 'Food', icon: 'utensils', match: () => onLibrary && kind === 'food' },
    { href: '/?kind=drink', label: 'Drinks', icon: 'glass', match: () => onLibrary && kind === 'drink' },
    { href: '/?fav=1', label: 'Favourites', icon: 'heart', match: () => onLibrary && fav },
  ];
</script>

{#if fullScreen}
  {#if ready}{@render children()}{/if}
{:else}
  <div class="shell">
    <aside class="side">
      <a class="logo" href="/" aria-label="Mise home">mise<span></span></a>

      <a class="btn btn-dark add" href="/add"><Icon name="plus" size={18} stroke={2.2} /> Add recipe</a>

      <nav aria-label="Main">
        {#each nav as n}
          <a class="nav" class:active={n.match()} href={n.href}><Icon name={n.icon} size={19} /> {n.label}</a>
        {/each}
      </nav>

      {#if cook.session || timers.list.length}
        <div class="side-group">
          <div class="side-label">In the kitchen</div>
          {#if cook.session}
            <a class="nav" href="/cook?id={cook.session.recipeId}"><Icon name="flame" size={19} /> {cook.session.title}</a>
          {/if}
          {#each timers.list as t (t.id)}
            <div class="mini-timer" class:done={t.fired}>
              <span class="mini-label">{t.label}</span>
              <span class="mini-time">{t.fired ? 'Done' : fmtClock(timers.left(t))}</span>
              <button class="icon-btn" aria-label="Dismiss timer {t.label}" onclick={() => timers.stop(t.id)}><Icon name="x" size={14} stroke={2.4} /></button>
            </div>
          {/each}
        </div>
      {/if}

      <a class="device" href="/settings" class:active={path === '/settings'}>
        {#if sync.status?.signed_in}
          <span class="avatar">{(sync.status.name || sync.status.email).slice(0, 1).toUpperCase()}</span>
          <div class="device-text">
            <div class="device-title">{sync.status.name || sync.status.email}</div>
            <div class="device-sub">
              <span class="dot" data-state={sync.status.state}></span>
              {sync.status.state === 'syncing' ? 'Syncing…' : sync.status.state === 'ok' ? 'Synced' : sync.status.state === 'offline' ? 'Offline, saved here' : sync.status.state === 'error' ? 'Sync problem' : 'Signed in'}
            </div>
          </div>
        {:else if wifi}
          <span class="avatar">{(wifi.name || '?').slice(0, 1).toUpperCase()}</span>
          <div class="device-text">
            <div class="device-title">{wifi.name}</div>
            <div class="device-sub"><span class="dot" data-state={wifiState}></span>{wifiText}</div>
          </div>
        {:else}
          <span class="dot"></span>
          <div class="device-text">
            <div class="device-title">On this device only</div>
            <div class="device-sub">{sync.status?.server_build ? 'Sign in to sync and share' : 'Pair your devices to sync'}</div>
          </div>
        {/if}
      </a>
    </aside>

    <!-- Phone: a slim top bar and tabs along the bottom instead of the sidebar -->
    <header class="topbar">
      <a class="logo small" href="/" aria-label="Mise home">mise<span></span></a>
      <div class="top-actions">
        {#if timers.running.length}
          <a class="top-timer" href={cook.session ? `/cook?id=${cook.session.recipeId}` : '/'}>
            <Icon name="timer" size={16} />{fmtClock(timers.left(timers.running[0]))}
          </a>
        {/if}
        {#if onLibrary}
          <a class="btn btn-dark top-add" href="/add" aria-label="Add recipe"><Icon name="plus" size={18} stroke={2.2} /></a>
        {/if}
      </div>
    </header>

    <main class="content">
      <div class="panel">
        {#if updates.available && !updates.dismissed}
          <div class="update" role="status">
            <div class="update-text">
              <b>New version of Mise</b>
              <span>{updates.detail}</span>
            </div>
            <button class="btn btn-primary update-btn" onclick={() => updates.install()} disabled={updates.state === 'downloading' || updates.state === 'installing'}>Update</button>
            <button class="icon-btn" aria-label="Not now" onclick={() => (updates.dismissed = true)}><Icon name="x" size={16} stroke={2.4} /></button>
          </div>
        {/if}
        {#if timers.alarmNeedsSetup}
          <div class="update alarm-setup" role="status">
            <div class="update-text">
              <b>Let timers take over the screen</b>
              <span>{timers.alarm?.notifications ? 'Turn on "Allow full screen notifications" for Mise, so a finished timer shows its alarm over the lock screen.' : 'Allow notifications so finished timers can ring and show their alarm.'}</span>
            </div>
            <button class="btn btn-primary update-btn" onclick={() => timers.fixAlarm()}>Allow</button>
          </div>
        {/if}
        {#if ready}{@render children()}{/if}
      </div>
    </main>

    <nav class="tabs" aria-label="Main">
      {#each nav as n}
        <a class="tab" class:active={n.match()} href={n.href}><Icon name={n.icon} size={22} /><span>{n.label}</span></a>
      {/each}
      {#if cook.session}
        <a class="tab" href="/cook?id={cook.session.recipeId}"><Icon name="flame" size={22} /><span>{Doing(cook.session.kind)}</span></a>
      {/if}
      <a class="tab" class:active={path === '/settings'} href="/settings">
        {#if sync.status?.signed_in}
          <span class="tab-avatar">{(sync.status.name || sync.status.email).slice(0, 1).toUpperCase()}<span class="tab-dot" data-state={sync.status.state}></span></span>
        {:else if wifi}
          <span class="tab-avatar">{(wifi.name || '?').slice(0, 1).toUpperCase()}<span class="tab-dot" data-state={wifiState}></span></span>
        {:else}
          <Icon name="repeat" size={22} />
        {/if}
        <span>{sync.status?.server_build ? 'Account' : 'Sync'}</span>
      </a>
    </nav>
  </div>
{/if}

<style>
  :global(:root) {
    --ground: #f1f2ef;
    --surface: #ffffff;
    --soft: #f6f7f4;
    --ink: #16181b;
    --ink-2: #4a5057;
    --muted: #5c636b;
    --line: #e2e4e0;
    --line-2: #eeefec;
    --accent: #c9401f;
    --accent-text: #a8331a;
    --accent-soft: #fbe7e1;
    --green: #2d6a4f;
    --green-text: #1f5039;
    --green-soft: #e1efe7;
    --warm: #f6f4ec;
    --display: 'Bricolage Grotesque Variable', 'Segoe UI', sans-serif;
    --body: 'Inter Variable', 'Segoe UI', system-ui, sans-serif;
    color-scheme: light;
  }
  :global(*) {
    box-sizing: border-box;
  }
  :global(body) {
    margin: 0;
    background: var(--ground);
    color: var(--ink);
    font: 15px/1.5 var(--body);
    -webkit-font-smoothing: antialiased;
  }
  :global(a) {
    color: inherit;
    text-decoration: none;
  }
  :global(button),
  :global(input),
  :global(textarea),
  :global(select) {
    font: inherit;
    color: inherit;
  }
  :global(button) {
    cursor: pointer;
  }
  :global(:focus-visible) {
    outline: 2.5px solid #4b7bb5;
    outline-offset: 2px;
  }
  :global(h1),
  :global(h2),
  :global(h3) {
    font-family: var(--display);
    letter-spacing: -0.025em;
    margin: 0;
  }
  :global(.muted) {
    color: var(--muted);
  }
  :global(.btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 44px;
    padding: 0 18px;
    border-radius: 12px;
    border: 1px solid var(--line);
    background: var(--surface);
    font-weight: 600;
    white-space: nowrap;
    transition: background 0.15s ease, transform 0.15s ease;
  }
  @media (hover: hover) {
    :global(.btn:hover) {
      background: #e9ebe7;
    }
  }
  :global(.btn:active) {
    transform: translateY(1px);
  }
  :global(.btn:disabled) {
    opacity: 0.5;
    cursor: default;
  }
  :global(.btn-primary) {
    background: var(--accent);
    border-color: var(--accent);
    color: #fff;
    font-weight: 700;
  }
  @media (hover: hover) {
    :global(.btn-primary:hover) {
      background: #b33819;
    }
  }
  :global(.btn-dark) {
    background: var(--ink);
    border-color: var(--ink);
    color: #fff;
  }
  @media (hover: hover) {
    :global(.btn-dark:hover) {
      background: #2a2e33;
    }
  }
  :global(.btn-quiet) {
    border-color: transparent;
    background: transparent;
    color: var(--ink-2);
  }
  :global(.icon-btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: inherit;
    padding: 0;
  }
  :global(.icon-btn:hover) {
    background: rgba(22, 24, 27, 0.08);
  }
  :global(.seg) {
    display: inline-flex;
    padding: 4px;
    border-radius: 12px;
    background: var(--ground);
  }
  :global(.seg button) {
    height: 36px;
    padding: 0 16px;
    border: 0;
    border-radius: 9px;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    font-weight: 600;
  }
  :global(.seg button[aria-pressed='true']) {
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 1px 3px rgba(22, 24, 27, 0.12);
  }
  :global(.pill) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 12px;
    border-radius: 99px;
    background: var(--ground);
    color: var(--ink-2);
    font-size: 13px;
    font-weight: 600;
  }
  :global(.chip) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: 8px;
    border: 0;
    font-size: 13px;
    font-weight: 700;
    background: var(--ground);
    color: var(--ink);
  }
  :global(.chip.timer) {
    background: var(--ink);
    color: #fff;
  }
  :global(.chip.timer:hover) {
    background: #2a2e33;
  }
  :global(.chip.temp) {
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  :global(.field) {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  :global(.field > span) {
    font-size: 13px;
    font-weight: 600;
    color: var(--ink-2);
  }
  :global(.input) {
    height: 44px;
    padding: 0 14px;
    border-radius: 12px;
    border: 1.5px solid var(--line);
    background: var(--surface);
    outline: 0;
    width: 100%;
  }
  :global(textarea.input) {
    height: auto;
    padding: 10px 14px;
    resize: vertical;
    line-height: 1.5;
  }
  :global(.input:focus) {
    border-color: #9aa1a8;
  }
  :global(.section-label) {
    font-size: 13px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-2);
    font-weight: 700;
    margin: 0;
    font-family: var(--body);
  }
  :global(.sr-only) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }

  .shell {
    min-height: 100vh;
    display: flex;
  }
  .side {
    flex: 0 0 248px;
    padding: 28px 18px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    position: sticky;
    top: 0;
    height: 100vh;
    overflow-y: auto;
  }
  .logo {
    font-family: var(--display);
    font-weight: 800;
    font-size: 30px;
    letter-spacing: -0.04em;
    padding: 0 10px;
    display: inline-flex;
    align-items: baseline;
    gap: 2px;
  }
  .logo span {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: var(--accent);
    display: inline-block;
  }
  .add {
    height: 46px;
  }
  .side nav,
  .side-group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 42px;
    padding: 0 12px;
    border-radius: 10px;
    color: var(--ink-2);
  }
  .nav:hover {
    background: #e6e8e4;
    color: var(--ink);
  }
  .nav.active {
    background: var(--surface);
    color: var(--ink);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(22, 24, 27, 0.06);
  }
  .side-label {
    padding: 0 12px 6px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .mini-timer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 6px 6px 12px;
    border-radius: 10px;
    background: var(--surface);
    font-size: 13px;
  }
  .mini-timer.done {
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .mini-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mini-time {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .device {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px;
    border-radius: 14px;
    background: var(--surface);
  }
  .device:hover,
  .device.active {
    box-shadow: 0 0 0 1.5px #c9cdc8;
  }
  .device-text {
    min-width: 0;
  }
  .device-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .avatar {
    width: 32px;
    height: 32px;
    border-radius: 99px;
    background: var(--green);
    color: #fff;
    font-weight: 700;
    font-size: 14px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: #8c939a;
    flex: none;
    display: inline-block;
  }
  .dot[data-state='ok'] {
    background: var(--green);
  }
  .dot[data-state='syncing'] {
    background: #4b7bb5;
  }
  .dot[data-state='offline'],
  .dot[data-state='error'] {
    background: var(--accent);
  }
  .device-title {
    font-weight: 600;
    font-size: 14px;
  }
  .device-sub {
    font-size: 12px;
    color: var(--muted);
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .device-sub .dot {
    flex: none;
  }
  .content {
    flex: 1;
    min-width: 0;
    padding: 20px 20px 20px 0;
  }
  .panel {
    /* keeps a banner's top margin inside the white panel */
    display: flow-root;
    min-height: calc(100vh - 40px);
    background: var(--surface);
    border-radius: 24px;
  }
  .topbar,
  .tabs {
    display: none;
  }
  .update {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 12px 16px;
    padding: 12px 12px 12px 16px;
    border-radius: 16px;
    background: var(--green-soft);
    color: var(--green-text);
  }
  .update-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    font-size: 14px;
  }
  .alarm-setup {
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .alarm-setup .update-btn {
    background: var(--accent);
    border-color: var(--accent);
  }
  .update-btn {
    height: 44px;
    min-height: 44px;
    padding: 0 16px;
    background: var(--green);
    border-color: var(--green);
  }
  @media (max-width: 760px) {
    .shell {
      flex-direction: column;
    }
    .side {
      display: none;
    }
    .topbar {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      position: sticky;
      top: 0;
      z-index: 5;
      min-height: calc(56px + env(safe-area-inset-top));
      padding: calc(env(safe-area-inset-top) + 4px) 16px 4px;
      background: var(--surface);
      border-bottom: 1px solid var(--line-2);
    }
    .logo.small {
      font-size: 24px;
      padding: 0;
    }
    .top-actions {
      display: flex;
      align-items: center;
      gap: 8px;
    }
    .top-timer {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      height: 36px;
      padding: 0 12px;
      border-radius: 99px;
      background: var(--accent-soft);
      color: var(--accent-text);
      font-weight: 700;
      font-variant-numeric: tabular-nums;
    }
    .top-add {
      width: 40px;
      height: 40px;
      padding: 0;
      border-radius: 12px;
    }
    .content {
      padding: 0;
    }
    .panel {
      border-radius: 0;
      min-height: calc(100vh - 56px);
      padding-bottom: calc(76px + env(safe-area-inset-bottom));
    }
    .tabs {
      display: flex;
      flex-direction: row;
      position: fixed;
      left: 0;
      right: 0;
      bottom: 0;
      z-index: 5;
      background: var(--surface);
      border-top: 1px solid var(--line);
      padding-bottom: env(safe-area-inset-bottom);
    }
    .tab {
      flex: 1;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 2px;
      min-height: 60px;
      color: var(--muted);
      font-size: 11px;
      font-weight: 600;
    }
    /* Touch sizes for the shared controls */
    :global(.seg button) {
      height: 44px;
    }
    :global(.icon-btn) {
      width: 40px;
      height: 40px;
    }
    :global(.chip) {
      min-height: 40px;
      font-size: 14px;
    }
    :global(.btn) {
      min-height: 48px;
    }
    .tab.active {
      color: var(--accent);
    }
    .tab-avatar {
      position: relative;
      width: 24px;
      height: 24px;
      border-radius: 99px;
      background: var(--green);
      color: #fff;
      font-size: 12px;
      font-weight: 700;
      display: inline-flex;
      align-items: center;
      justify-content: center;
    }
    .tab-dot {
      position: absolute;
      right: -2px;
      bottom: -2px;
      width: 9px;
      height: 9px;
      border-radius: 99px;
      border: 2px solid var(--surface);
      background: #8c939a;
    }
    .tab-dot[data-state='ok'] {
      background: var(--green);
    }
    .tab-dot[data-state='offline'],
    .tab-dot[data-state='error'] {
      background: var(--accent);
    }
  }
</style>

<script lang="ts">
  import Icon from '$lib/Icon.svelte';
  import { sync, type ServerConfig } from '$lib/sync.svelte';
  import { timeAgo } from '$lib/format';
  import { isAndroid } from '$lib/timers.svelte';
  import { updates } from '$lib/update.svelte';
  import { lan } from '$lib/lan.svelte';
  import WifiSync from '$lib/WifiSync.svelte';

  let server = $state(sync.status?.server ?? '');
  let config = $state<ServerConfig | null>(null);
  let configError = $state('');
  let busy = $state(false);
  let error = $state('');
  let devEmail = $state('');

  $effect(() => {
    if (sync.status && !server) server = sync.status.server;
  });

  async function loadConfig() {
    configError = '';
    try {
      config = await sync.config();
    } catch (e) {
      config = null;
      configError = String(e);
    }
  }
  let configLoaded = false;
  $effect(() => {
    if (sync.status?.server_build && !configLoaded) {
      configLoaded = true;
      loadConfig();
    }
  });

  async function run(fn: () => Promise<void>) {
    busy = true;
    error = '';
    try {
      await fn();
    } catch (e) {
      error = e instanceof Error ? e.message : typeof e === 'string' ? e : JSON.stringify(e);
    } finally {
      busy = false;
    }
  }

  async function saveServer() {
    await run(async () => {
      await sync.setServer(server);
      await loadConfig();
    });
  }

  const stateText: Record<string, string> = {
    idle: 'Waiting to sync',
    syncing: 'Syncing…',
    ok: 'Up to date',
    offline: "Can't reach the server",
    error: 'Sync problem',
    signed_out: 'Not signed in',
  };
</script>

<div class="wrap">
  <h1>{sync.status?.server_build ? 'Account and sync' : 'Sync'}</h1>

  {#if sync.status && !sync.status.server_build}
    <WifiSync />
  {/if}

  {#if sync.status?.server_build}
  <section class="card">
    {#if sync.status?.signed_in}
      <div class="who">
        <span class="avatar">{(sync.status.name || sync.status.email).slice(0, 1).toUpperCase()}</span>
        <div>
          <div class="name">{sync.status.name || sync.status.email}</div>
          <div class="muted">{sync.status.email}</div>
        </div>
      </div>
      <div class="state" data-state={sync.status.state}>
        <span class="dot"></span>
        <b>{stateText[sync.status.state] ?? sync.status.state}</b>
        {#if sync.status.last_sync}<span class="muted">· last synced {timeAgo(sync.status.last_sync)}</span>{/if}
      </div>
      {#if sync.status.message}<p class="muted">{sync.status.message}</p>{/if}
      <div class="row">
        <button class="btn btn-dark" onclick={() => run(() => sync.syncNow())} disabled={busy || sync.status.state === 'syncing'}>
          <Icon name="repeat" size={18} /> Sync now
        </button>
        <button class="btn" onclick={() => run(() => sync.signOut())} disabled={busy}>Sign out</button>
      </div>
      {#if sync.status.household.length}
        <div class="household">
          <h2 class="section-label">Household</h2>
          {#each sync.status.household as u}
            <div class="member"><span class="avatar small">{(u.name || u.email).slice(0, 1).toUpperCase()}</span>{u.name || u.email}<span class="muted">{u.email}</span></div>
          {/each}
        </div>
      {/if}
    {:else}
      <h2>Sign in to share and sync</h2>
      <p class="muted">
        Sign in with your Google account to keep recipes in step between your phones and the PC, and share them with
        the household. Your recipes stay on this device either way.
      </p>
      {#if sync.status?.message}<p class="warn">{sync.status.message}</p>{/if}
      <div class="row">
        <button
          class="btn btn-primary big"
          onclick={() => run(() => sync.signInWithGoogle())}
          disabled={busy || !(isAndroid ? config?.google_web_client_id : config?.google_desktop_client_id)}
        >
          {busy ? 'Waiting for Google…' : 'Sign in with Google'}
        </button>
      </div>
      {#if config && !(isAndroid ? config.google_web_client_id : config.google_desktop_client_id)}
        <p class="muted small">The server doesn't have Google sign-in set up yet.</p>
      {/if}
      {#if config?.dev_login}
        <form
          class="row dev"
          onsubmit={(e) => {
            e.preventDefault();
            run(() => sync.devLogin(devEmail));
          }}
        >
          <label class="field grow"><span>Test sign-in (this server allows it)</span><input class="input" bind:value={devEmail} placeholder="email on the allow-list" /></label>
          <button class="btn" disabled={busy || !devEmail}>Sign in for testing</button>
        </form>
      {/if}
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>
  {/if}

  <section class="card">
    <h2>App</h2>
    <p class="muted">
      Version {updates.installedLabel}.
      {#if updates.available}A newer build is ready.{:else if updates.state === 'error'}{updates.message}{:else if updates.checked}You have the newest build.{/if}
    </p>
    <div class="row">
      {#if updates.available}
        <button class="btn btn-primary" onclick={() => updates.install()} disabled={updates.state === 'downloading' || updates.state === 'installing'}>
          {updates.state === 'downloading' ? 'Downloading…' : updates.state === 'installing' ? 'Installing…' : 'Update now'}
        </button>
      {/if}
      <button class="btn" onclick={() => updates.check()} disabled={updates.state === 'checking'}>
        {updates.state === 'checking' ? 'Checking…' : 'Check for updates'}
      </button>
    </div>
  </section>

  {#if sync.status?.server_build}
  {#if lan.status?.paired}
    <WifiSync />
  {:else}
    <details class="more">
      <summary>Sync over Wi-Fi instead</summary>
      <WifiSync />
    </details>
  {/if}

  <section class="card">
    <h2>Server</h2>
    <form
      class="row"
      onsubmit={(e) => {
        e.preventDefault();
        saveServer();
      }}
    >
      <label class="field grow"><span>Address</span><input class="input" bind:value={server} /></label>
      <button class="btn" disabled={busy || server === sync.status?.server}>Use this server</button>
    </form>
    {#if configError}
      <p class="warn">{configError}</p>
    {:else if config}
      <p class="muted small">Connected. If the new address doesn't know your sign-in, you'll be asked to sign in again.</p>
    {/if}
  </section>
  {/if}
</div>

<style>
  .wrap {
    padding: 40px 44px 56px;
    max-width: 820px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  h1 {
    font-size: 40px;
    font-weight: 700;
  }
  h2 {
    font-size: 22px;
  }
  @media (max-width: 760px) {
    .wrap {
      padding: 20px 16px 40px;
    }
    h1 {
      font-size: 32px;
    }
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 24px;
    border-radius: 20px;
    border: 1px solid var(--line);
  }
  .card p {
    margin: 0;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .avatar {
    width: 48px;
    height: 48px;
    border-radius: 99px;
    background: var(--green);
    color: #fff;
    font-weight: 700;
    font-size: 20px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .avatar.small {
    width: 28px;
    height: 28px;
    font-size: 13px;
  }
  .name {
    font-family: var(--display);
    font-size: 22px;
    font-weight: 700;
  }
  .state {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 99px;
    background: #8c939a;
  }
  .state[data-state='ok'] .dot {
    background: var(--green);
  }
  .state[data-state='syncing'] .dot {
    background: #4b7bb5;
  }
  .state[data-state='offline'] .dot,
  .state[data-state='error'] .dot {
    background: var(--accent);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
  }
  .grow {
    flex: 1 1 260px;
  }
  .big {
    height: 50px;
    padding: 0 24px;
  }
  .household h2 {
    font-size: 13px;
  }
  .household {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--line-2);
  }
  .member {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    white-space: nowrap;
  }
  .member .muted {
    margin-left: auto;
    font-size: 13px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .who > div {
    min-width: 0;
  }
  .small {
    font-size: 13px;
  }
  .warn {
    color: #8a5a00;
  }
  .error {
    color: var(--accent-text);
    font-weight: 600;
  }
  .more summary {
    cursor: pointer;
    color: var(--muted);
    font-weight: 600;
    padding: 4px 0 12px;
  }
  .dev {
    padding-top: 12px;
    border-top: 1px dashed var(--line);
  }
</style>

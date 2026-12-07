<script lang="ts">
  import Icon from '$lib/Icon.svelte';
  import { lan, type Invite } from '$lib/lan.svelte';
  import { timeAgo } from '$lib/format';
  import { isAndroid } from '$lib/timers.svelte';
  import { ask } from '@tauri-apps/plugin-dialog';

  let name = $state('');
  let nameLoaded = false;
  $effect(() => {
    if (lan.status && !nameLoaded) {
      nameLoaded = true;
      name = lan.status.name;
    }
  });

  /** '' (overview), 'invite' (showing a code) or 'join' (entering one). */
  let mode = $state<'' | 'invite' | 'join'>('');
  let invite = $state<Invite | null>(null);
  let code = $state('');
  let busy = $state(false);
  let error = $state('');
  let note = $state('');
  let copied = $state(false);
  let peersAtInvite = 0;

  async function run(fn: () => Promise<void>) {
    busy = true;
    error = '';
    note = '';
    try {
      await fn();
    } catch (e) {
      error = e instanceof Error ? e.message : typeof e === 'string' ? e : JSON.stringify(e);
    } finally {
      busy = false;
    }
  }

  function showInvite() {
    run(async () => {
      invite = await lan.invite(name);
      peersAtInvite = lan.status?.peers.length ?? 0;
      copied = false;
      mode = 'invite';
    });
  }

  // Someone joined while the code was showing.
  $effect(() => {
    const peers = lan.status?.peers ?? [];
    if (mode === 'invite' && peers.length > peersAtInvite) {
      note = `Paired with ${peers[peers.length - 1].name}.`;
      mode = '';
      invite = null;
    }
  });

  function joinWith(c: string) {
    return run(async () => {
      const r = await lan.join(c, name);
      mode = '';
      code = '';
      note = r.reached
        ? `Paired with ${r.name}.${r.pulled ? ` ${r.pulled} recipe${r.pulled === 1 ? '' : 's'} came in.` : ''}`
        : `Paired, but Mise couldn't reach ${r.name} just now. They'll sync once both are on the same Wi-Fi with Mise open.`;
    });
  }

  async function scan() {
    error = '';
    if (!name.trim()) {
      error = `Give this device a name first, like "Sam's phone".`;
      return;
    }
    try {
      const bs = await import('@tauri-apps/plugin-barcode-scanner');
      let p = await bs.checkPermissions();
      if (p !== 'granted') p = await bs.requestPermissions();
      if (p !== 'granted') throw new Error('Mise needs the camera to scan the code.');
      const r = await bs.scan({ windowed: false, formats: [bs.Format.QRCode] });
      if (r?.content) await joinWith(r.content);
    } catch (e) {
      const m = e instanceof Error ? e.message : String(e);
      if (!/cancel/i.test(m)) error = m;
    }
  }

  async function copyCode() {
    if (!invite) return;
    await navigator.clipboard.writeText(invite.code);
    copied = true;
  }

  async function leave() {
    const ok = await ask('This device stops syncing with your other devices. Its recipes stay here.', {
      title: 'Stop syncing over Wi-Fi?',
      kind: 'warning',
      okLabel: 'Stop syncing',
      cancelLabel: 'Keep syncing',
    });
    if (ok) run(() => lan.leave());
  }

  let s = $derived(lan.status);
  let stateText = $derived(
    !s ? '' : s.syncing ? 'Syncing…' : lan.online.length ? 'Up to date' : s.peers.length ? 'Looking for your other devices' : 'Waiting for a device to pair',
  );
  let nameChanged = $derived(!!s && name.trim() !== '' && name.trim() !== s.name);
</script>

<section class="card">
  <h2>Sync over Wi-Fi</h2>
  {#if !s?.paired}
    <p class="muted">
      Keep recipes in step with the other phones and PCs in your home. They swap recipes directly over your Wi-Fi,
      encrypted: no account and no server.
    </p>
  {/if}

  <label class="field">
    <span>This device's name</span>
    <div class="row tight">
      <input class="input grow" bind:value={name} maxlength="40" placeholder={isAndroid ? "Sam's phone" : 'Kitchen PC'} />
      {#if s?.paired && nameChanged}<button class="btn" onclick={() => run(() => lan.rename(name))} disabled={busy}>Save</button>{/if}
    </div>
  </label>

  {#if s?.paired && mode === ''}
    <div class="state" data-state={s.syncing ? 'syncing' : lan.online.length ? 'ok' : 'idle'}>
      <span class="dot"></span>
      <b>{stateText}</b>
      {#if s.last_sync}<span class="muted">· last synced {timeAgo(s.last_sync)}</span>{/if}
    </div>
    {#if s.peers.length}
      <div class="peers">
        {#each s.peers as p (p.id)}
          <div class="peer">
            <span class="avatar small" class:off={!p.online}>{(p.name || '?').slice(0, 1).toUpperCase()}</span>
            <div class="peer-text">
              <div>{p.name}</div>
              <div class="muted small">
                {p.online ? 'Here now' : 'Not here'}{p.last_sync ? ` · synced ${timeAgo(p.last_sync)}` : ' · not synced yet'}
              </div>
            </div>
            <button class="icon-btn" aria-label="Remove {p.name}" title="Remove from the list" onclick={() => run(() => lan.forget(p.id))}>
              <Icon name="x" size={16} />
            </button>
          </div>
        {/each}
      </div>
    {/if}
    <p class="muted small">
      Devices sync whenever they're on the same Wi-Fi with Mise open. A PC left on with Mise running keeps everyone in step.
    </p>
    <div class="row">
      <button class="btn btn-dark" onclick={() => run(() => lan.syncNow())} disabled={busy || s.syncing}><Icon name="repeat" size={18} /> Sync now</button>
      <button class="btn" onclick={showInvite} disabled={busy}>Add a device</button>
      <button class="btn" onclick={() => ((mode = 'join'), (error = ''), (note = ''))} disabled={busy}>Join another household</button>
      <button class="btn quiet" onclick={leave} disabled={busy}>Stop syncing here</button>
    </div>
  {:else if mode === ''}
    <div class="row">
      <button class="btn btn-primary big" onclick={showInvite} disabled={busy}>Show a pairing code</button>
      {#if isAndroid}
        <button class="btn btn-dark big" onclick={scan} disabled={busy}>Scan a code</button>
      {/if}
      <button class="btn big" onclick={() => ((mode = 'join'), (error = ''))} disabled={busy}>Enter a code</button>
    </div>
    <p class="muted small">
      Start on one device with <b>Show a pairing code</b>, then {isAndroid ? 'scan it' : 'scan it with a phone, or enter it'} on the other.
    </p>
  {/if}

  {#if mode === 'invite' && invite}
    <div class="invite">
      <div class="qr">{@html invite.svg}</div>
      <div class="invite-text">
        <b>On the other device</b>
        <ol>
          <li>Install Mise and open its <b>Sync</b> page.</li>
          <li>Tap <b>Scan a code</b> and point it here.</li>
          <li>No camera? Use <b>Enter a code</b> and paste the code from <b>Copy code</b>.</li>
        </ol>
        <p class="muted small">Both need to be on the same Wi-Fi. This page updates when they're paired.</p>
        {#if !isAndroid}
          <p class="muted small">If Windows asks whether Mise may use the network, allow it on private networks.</p>
        {/if}
        <div class="row">
          <button class="btn" onclick={copyCode}>{copied ? 'Copied' : 'Copy code'}</button>
          <button class="btn quiet" onclick={() => ((mode = ''), (invite = null))}>Done</button>
        </div>
        <p class="muted small">Anyone with this code can join your recipes, so only share it with your household.</p>
      </div>
    </div>
  {/if}

  {#if mode === 'join'}
    <form
      class="join"
      onsubmit={(e) => {
        e.preventDefault();
        joinWith(code);
      }}
    >
      {#if s?.paired}
        <p class="warn">Joining another household replaces this one: this device stops syncing with {s.peers.map((p) => p.name).join(', ') || 'its devices'}.</p>
      {/if}
      <label class="field">
        <span>Pairing code from the other device</span>
        <textarea class="input code" bind:value={code} rows="3" spellcheck="false" placeholder="mise1:…"></textarea>
      </label>
      <div class="row">
        <button class="btn btn-dark" disabled={busy || !code.trim()}>{busy ? 'Pairing…' : 'Pair'}</button>
        {#if isAndroid}<button type="button" class="btn" onclick={scan} disabled={busy}>Scan instead</button>{/if}
        <button type="button" class="btn quiet" onclick={() => (mode = '')}>Cancel</button>
      </div>
    </form>
  {/if}

  {#if note}<p class="ok" role="status">{note}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if s?.error}<p class="warn">{s.error}</p>{/if}
</section>

<style>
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
  h2 {
    font-size: 22px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .row.tight {
    flex-wrap: nowrap;
  }
  .grow {
    flex: 1 1 auto;
    min-width: 0;
  }
  .big {
    height: 50px;
    padding: 0 22px;
  }
  .quiet {
    background: transparent;
  }
  .small {
    font-size: 13px;
  }
  .state {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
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
  .peers {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 4px 0;
  }
  .peer {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .peer-text {
    flex: 1;
    min-width: 0;
  }
  .avatar {
    width: 34px;
    height: 34px;
    border-radius: 99px;
    background: var(--green);
    color: #fff;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .avatar.off {
    background: #a9afb5;
  }
  .icon-btn {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    border: 0;
    background: transparent;
    color: var(--muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .icon-btn:hover {
    background: var(--ground);
  }
  .invite {
    display: flex;
    flex-wrap: wrap;
    gap: 22px;
    align-items: flex-start;
    padding: 18px;
    border-radius: 16px;
    background: var(--soft);
  }
  .qr {
    flex: none;
    width: 240px;
    max-width: 100%;
    line-height: 0;
    border-radius: 12px;
    overflow: hidden;
    background: #fff;
  }
  .qr :global(svg) {
    width: 100%;
    height: auto;
  }
  .invite-text {
    flex: 1 1 260px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  ol {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .join {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .code {
    font-family: ui-monospace, monospace;
    font-size: 13px;
    resize: vertical;
  }
  .ok {
    color: var(--green-text);
    font-weight: 600;
  }
  .warn {
    color: #8a5a00;
  }
  .error {
    color: var(--accent-text);
    font-weight: 600;
  }
</style>

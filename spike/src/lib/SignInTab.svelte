<script lang="ts">
  import { signIn, signOut } from '@choochmeque/tauri-plugin-google-auth-api';
  import { isAndroid } from './timers.svelte';

  // Client ID and (desktop) secret are entered by you on this screen and kept in
  // this device's local storage only. Nothing is sent anywhere except Google.
  const KEY = 'mise-spike-google';
  const saved = (() => {
    try {
      return JSON.parse(localStorage.getItem(KEY) ?? '{}');
    } catch {
      return {};
    }
  })();

  let clientId = $state<string>(saved.clientId ?? '');
  let clientSecret = $state<string>(saved.clientSecret ?? '');
  let busy = $state(false);
  let error = $state('');
  let claims = $state<Record<string, unknown> | null>(null);
  let accessToken = $state('');

  function save() {
    try {
      localStorage.setItem(KEY, JSON.stringify({ clientId, clientSecret }));
    } catch {
      /* not persisted */
    }
  }

  function decodeJwt(token: string): Record<string, unknown> {
    const part = token.split('.')[1].replace(/-/g, '+').replace(/_/g, '/');
    const json = decodeURIComponent(
      atob(part)
        .split('')
        .map((c) => '%' + c.charCodeAt(0).toString(16).padStart(2, '0'))
        .join(''),
    );
    return JSON.parse(json);
  }

  async function go() {
    save();
    busy = true;
    error = '';
    claims = null;
    try {
      const r = await signIn({
        clientId: clientId.trim(),
        clientSecret: isAndroid ? undefined : clientSecret.trim(),
        scopes: ['openid', 'email', 'profile'],
      });
      accessToken = r.accessToken;
      claims = r.idToken ? decodeJwt(r.idToken) : { note: 'No ID token returned', scopes: r.scopes };
    } catch (e) {
      error = typeof e === 'string' ? e : JSON.stringify(e);
    } finally {
      busy = false;
    }
  }

  async function out() {
    try {
      await signOut({ accessToken: accessToken || undefined });
      claims = null;
      accessToken = '';
    } catch (e) {
      error = String(e);
    }
  }
</script>

<section>
  <p class="muted">
    Needs OAuth clients in Google Cloud (see SPIKE.md). Use the <b>Web application</b> client ID on both platforms.
    {#if !isAndroid}On Windows the client secret is needed too; it opens your browser and returns here.{/if}
  </p>
  <label class="field">Web client ID<input bind:value={clientId} placeholder="…apps.googleusercontent.com" /></label>
  {#if !isAndroid}
    <label class="field">Client secret (desktop only)<input type="password" bind:value={clientSecret} /></label>
  {/if}
  <div class="row">
    <button class="primary" onclick={go} disabled={busy || !clientId}>{busy ? 'Signing in…' : 'Sign in with Google'}</button>
    {#if claims}<button onclick={out}>Sign out</button>{/if}
  </div>
  {#if error}<p class="error">{error}</p>{/if}
  {#if claims}
    <div class="card">
      <h3>Signed in as {claims.email ?? '?'}</h3>
      <p>{claims.name ?? ''}</p>
      <p class="muted">
        email verified: {String(claims.email_verified)} · audience: {String(claims.aud).slice(0, 24)}… · expires:
        {claims.exp ? new Date(Number(claims.exp) * 1000).toLocaleTimeString() : '?'}
      </p>
    </div>
  {/if}
</section>

<style>
  .field {
    display: block;
    margin: 8px 0;
    font-size: 13px;
    color: var(--muted);
  }
  .field input {
    display: block;
    width: 100%;
    box-sizing: border-box;
    margin-top: 4px;
  }
</style>

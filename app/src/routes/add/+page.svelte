<script lang="ts">
  import { goto } from '$app/navigation';
  import Icon from '$lib/Icon.svelte';
  import { api } from '$lib/api';
  import { htmlToText, readClipboard } from '$lib/html-to-text';
  import { saveDraft } from '$lib/draft';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import { isAndroid } from '$lib/timers.svelte';
  import type { Recipe } from '$lib/types';

  let box: HTMLDivElement | undefined = $state();
  let text = $state('');
  let busy = $state(false);
  let error = $state('');
  let link = $state('');
  let fetching = $state(false);
  let linkError = $state('');
  /** Desktop: the Mise browser window is open, waiting for the recipe. */
  let browsing = $state(false);

  const fullLink = () => (/^https?:/i.test(link.trim()) ? link.trim() : `https://${link.trim()}`);

  // The Mise browser window hands the recipe (or a problem) back here.
  onMount(() => {
    if (isAndroid) return;
    const offs = [
      listen<{ recipe: Recipe; text: string }>('import-found', (e) => {
        browsing = false;
        saveDraft({ recipe: e.payload.recipe, source: e.payload.text });
        goto('/edit?draft=1');
      }),
      listen<string>('import-failed', (e) => {
        browsing = false;
        linkError = e.payload;
      }),
      listen('import-closed', () => (browsing = false)),
    ];
    return () => offs.forEach((p) => p.then((off) => off()));
  });

  /** Open the page in a Mise window, where the person browses as usual. */
  async function browse(focusOnly = false) {
    linkError = '';
    try {
      await invoke('open_import_browser', { url: fullLink(), focusOnly });
      browsing = true;
    } catch (e) {
      linkError = typeof e === 'string' ? e : String(e);
    }
  }

  /** A single web link and nothing else. */
  const isLink = (t: string) => /^(https?:\/\/)?[\w-]+(\.[\w-]+)+(\/\S*)?$/i.test(t.trim()) && !/\s/.test(t.trim());

  async function importLink(url = link) {
    if (!url.trim()) return;
    fetching = true;
    linkError = '';
    try {
      const { recipe, text } = await api.importUrl(url);
      saveDraft({ recipe, source: text });
      goto('/edit?draft=1');
    } catch (e) {
      const message = typeof e === 'string' ? e : String(e);
      // Turned away, or no recipe in the page as sent: on the PC, open it in
      // a Mise window instead (the recipe often appears once it's a browser).
      if (!isAndroid && !message.includes("doesn't look like a web link")) {
        fetching = false;
        return browse();
      }
      linkError = message;
    } finally {
      fetching = false;
    }
  }

  function onPaste(e: ClipboardEvent) {
    e.preventDefault();
    const got = readClipboard(e);
    if (!got) return;
    text = got.text;
    if (box) box.innerText = got.text;
  }

  function onInput() {
    text = box ? htmlToText(box.innerHTML).text : '';
  }

  /** A .mise file someone sent: it's added straight away. */
  let fileInput: HTMLInputElement | undefined = $state();
  let fileError = $state('');
  async function openFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    fileError = '';
    try {
      const r = await invoke<Recipe>('open_recipe_file', { text: await file.text() });
      goto(`/recipe?id=${r.id}`);
    } catch (err) {
      fileError = typeof err === 'string' ? err : String(err);
    }
  }

  async function structure() {
    if (!text.trim()) return;
    // A link pasted into the box: fetch the page instead.
    if (isLink(text)) {
      link = text.trim();
      return importLink(link);
    }
    busy = true;
    error = '';
    try {
      const recipe = await api.parse(text);
      saveDraft({ recipe, source: text });
      goto('/edit?draft=1');
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="wrap">
  <div class="head">
    <a class="back" href="/" aria-label="Back to recipes"><Icon name="back" /></a>
    <h1>Add a recipe</h1>
  </div>

  <div class="cols">
    <section class="paste-col" aria-label="Paste a recipe">
      <h2 class="section-label">From a website</h2>
      <form
        class="link-row"
        onsubmit={(e) => {
          e.preventDefault();
          importLink();
        }}
      >
        <label class="link-box">
          <Icon name="link" size={18} />
          <span class="sr-only">Recipe link</span>
          <input type="text" inputmode="url" autocomplete="off" spellcheck="false" placeholder="Paste a recipe link, e.g. https://…" bind:value={link} />
        </label>
        <button class="btn btn-dark" type="submit" disabled={fetching || !link.trim()}>{fetching ? 'Fetching…' : 'Import'}</button>
      </form>
      {#if browsing}
        <div class="browsing" role="status">
          <span class="pulse"></span>
          <p>
            <b>Opened in a Mise window.</b>
            This site doesn't let apps read it directly. Find the recipe there: it comes in as soon as the page shows it.
          </p>
          <button class="btn" onclick={() => browse(true)}>Show window</button>
        </div>
      {:else if linkError}
        <div class="link-error">
          <p class="error">{linkError}</p>
          {#if !isAndroid}<button class="btn" onclick={() => browse()}><Icon name="link" size={16} /> Open in Mise</button>{/if}
          <button class="btn" onclick={() => openUrl(fullLink()).catch(() => {})}>Open in your browser</button>
        </div>
      {/if}

      <h2 class="section-label or">Or paste it</h2>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        bind:this={box}
        class="box"
        contenteditable="true"
        role="textbox"
        tabindex="0"
        aria-multiline="true"
        aria-label="Pasted recipe"
        data-placeholder="Copy a recipe from OneNote, a website or a message, click here and press Ctrl+V."
        onpaste={onPaste}
        oninput={onInput}
      ></div>
      <div class="row">
        <button class="btn btn-dark big" onclick={structure} disabled={busy || !text.trim()}>
          <Icon name="check" size={18} stroke={2.3} />
          {busy ? 'Reading it…' : 'Structure it'}
        </button>
        {#if text}<span class="muted">{text.split('\n').filter((l) => l.trim()).length} lines</span>{/if}
      </div>
      {#if error}<p class="error">{error}</p>{/if}
    </section>

    <aside class="how">
      <h2 class="section-label">What happens next</h2>
      <ol>
        <li><b>Mise reads it.</b> It finds ingredient groups (dough, sauce…), steps, timers like "rest 30 minutes", oven temperatures and "4 to 5 times".</li>
        <li><b>You check it.</b> Everything opens in the editor next to what you pasted, so you can rename a group or fix a line.</li>
        <li><b>Save.</b> Quantities and timers are read again from your words every time you save, so you only ever edit text.</li>
      </ol>
      <div class="other">
        <a class="btn" href="/edit"><Icon name="edit" size={18} /> Type it in instead</a>
        <button class="btn" onclick={() => fileInput?.click()}><Icon name="file" size={18} /> Open a recipe file</button>
        <input bind:this={fileInput} type="file" accept={isAndroid ? undefined : '.mise,application/json'} hidden onchange={openFile} />
        {#if fileError}<p class="error small">{fileError}</p>{/if}
        <p class="muted small">Links work for most recipe sites (they publish the recipe for search engines); if one doesn't, copy the recipe and paste it.</p>
      </div>
    </aside>
  </div>
</div>

<style>
  .wrap {
    padding: 28px 44px 48px;
    display: flex;
    flex-direction: column;
    gap: 28px;
    max-width: 1320px;
    margin: 0 auto;
  }
  @media (max-width: 760px) {
    .wrap {
      padding: 20px 16px 40px;
    }
    .box {
      min-height: 260px;
    }
  }
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .back {
    width: 40px;
    height: 40px;
    border-radius: 10px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--ground);
  }
  h1 {
    font-size: 34px;
    font-weight: 700;
  }
  .cols {
    display: flex;
    flex-wrap: wrap;
    gap: 32px;
    align-items: flex-start;
  }
  .paste-col {
    flex: 999 1 520px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .box {
    min-height: 420px;
    max-height: 62vh;
    overflow: auto;
    padding: 20px 22px;
    border-radius: 18px;
    background: var(--soft);
    border: 1.5px dashed #c9cdc8;
    outline: 0;
    white-space: pre-wrap;
    font-size: 15px;
  }
  .box:focus {
    border-style: solid;
    border-color: #9aa1a8;
    background: var(--surface);
  }
  .box:empty::before {
    content: attr(data-placeholder);
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .big {
    height: 52px;
    padding: 0 24px;
    font-size: 16px;
  }
  .how {
    flex: 1 1 300px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 24px;
    border-radius: 20px;
    background: var(--warm);
  }
  ol {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .other {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-start;
    padding-top: 8px;
    border-top: 1px solid #e6e1d2;
  }
  .small {
    font-size: 13px;
    margin: 0;
  }
  .error {
    color: var(--accent-text);
    margin: 0;
  }
  .link-row {
    display: flex;
    gap: 10px;
  }
  .link-box {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 52px;
    padding: 0 16px;
    border-radius: 14px;
    background: var(--surface);
    border: 1.5px solid var(--line);
    color: var(--muted);
  }
  .link-box:focus-within {
    border-color: #9aa1a8;
  }
  .link-box input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    font: inherit;
    font-size: 15px;
    color: var(--ink);
  }
  .link-row .btn {
    height: 52px;
    padding: 0 22px;
  }
  .or {
    margin-top: 10px;
  }
  .link-error {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .link-error .error {
    flex: 1 1 260px;
  }
  .browsing {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border-radius: 14px;
    background: var(--green-soft);
    color: var(--green-text);
  }
  .browsing p {
    flex: 1;
    margin: 0;
  }
  .browsing .pulse {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--green);
    animation: pulse 1.4s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.3;
      transform: scale(0.75);
    }
  }
</style>

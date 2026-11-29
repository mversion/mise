<script lang="ts">
  import { goto } from '$app/navigation';
  import Icon from '$lib/Icon.svelte';
  import { api } from '$lib/api';
  import { htmlToText, readClipboard } from '$lib/html-to-text';
  import { saveDraft } from '$lib/draft';

  let box: HTMLDivElement | undefined = $state();
  let text = $state('');
  let busy = $state(false);
  let error = $state('');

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

  async function structure() {
    if (!text.trim()) return;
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
      <h2 class="section-label">Paste it</h2>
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
        <p class="muted small">Website links, YouTube and imports from Claude come later.</p>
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
  }
</style>

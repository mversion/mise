<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { readClipboard } from './html-to-text';
  import { FOCACCIA, MARGARITA } from './samples';
  import { timers, fmtShort } from './timers.svelte';
  import { fmtQty, type ParsedRecipe, type Step } from './types';

  let text = $state('');
  let info = $state('');
  let result = $state<ParsedRecipe | null>(null);
  let error = $state('');
  let ms = $state(0);
  let checked = $state<Record<string, boolean>>({});

  async function parse() {
    error = '';
    const t0 = performance.now();
    try {
      result = await invoke<ParsedRecipe>('parse_pasted', { text });
      ms = Math.round((performance.now() - t0) * 10) / 10;
    } catch (e) {
      error = String(e);
    }
  }

  function onPaste(e: ClipboardEvent) {
    const r = readClipboard(e);
    if (!r) return;
    e.preventDefault();
    text = r.text;
    info = r.fromHtml
      ? `Formatted paste: ${r.text.split('\n').length} lines` +
        (r.images ? `, ${r.images} image(s) ignored` : '') +
        (r.tables ? `, ${r.tables} table(s) skipped` : '')
      : 'Plain-text paste';
    parse();
  }

  function sample(s: string) {
    text = s;
    info = 'Sample loaded';
    parse();
  }

  function startStep(s: Step, seconds: number) {
    const label = s.section ? `${s.section}: ${s.text}` : s.text;
    timers.start(label.length > 60 ? label.slice(0, 58) + '…' : label, seconds);
  }
</script>

<section>
  <div class="paste" contenteditable="true" role="textbox" tabindex="0" onpaste={onPaste}>
    Tap or click here and paste (Ctrl+V / long-press → Paste) a recipe from OneNote
  </div>
  <div class="row">
    <button onclick={() => sample(FOCACCIA)}>Focaccia sample</button>
    <button onclick={() => sample(MARGARITA)}>Margarita sample</button>
    <button class="primary" onclick={parse} disabled={!text}>Structure it</button>
  </div>
  {#if info}<p class="muted">{info}</p>{/if}
  <details>
    <summary>Text sent to the parser ({text.split('\n').length} lines)</summary>
    <textarea bind:value={text} rows="10"></textarea>
  </details>
  {#if error}<p class="error">{error}</p>{/if}

  {#if result}
    <p class="muted">Parsed in {ms} ms</p>
    <h2>{result.title ?? 'Untitled'}</h2>
    {#each result.links as l}
      <p class="link">▶ {l.title ?? l.url}<br /><small>{l.url}</small></p>
    {/each}

    {#if result.equipment.length || result.prep.length}
      <div class="card">
        <h3>Before you start</h3>
        {#each [...result.equipment, ...result.prep] as item}
          <label class="check"><input type="checkbox" bind:checked={checked['b:' + item]} /> {item}</label>
        {/each}
      </div>
    {/if}

    {#each result.components as c}
      <div class="card">
        <h3>{c.name}{#if !c.named}<span class="badge">rename me</span>{/if}</h3>
        {#each c.ingredients as i}
          <label class="check">
            <input type="checkbox" bind:checked={checked['i:' + c.name + i.raw]} />
            <span class="qty">{fmtQty(i)}</span>
            <span>{i.item}{#if i.note}<span class="note">, {i.note}</span>{/if}</span>
          </label>
        {/each}
      </div>
    {/each}

    <div class="card">
      <h3>Steps</h3>
      <ol>
        {#each result.steps as s}
          <li>
            {#if s.section}<span class="badge">{s.section}</span>{/if}
            {s.text}
            {#if s.temperature}<span class="badge temp">{s.temperature.value}°{s.temperature.unit}</span>{/if}
            {#if s.repeat}<span class="badge">×{s.repeat.min}{s.repeat.max ? `–${s.repeat.max}` : ''}</span>{/if}
            {#each s.timers as t}
              <button class="timer" onclick={() => startStep(s, t.min_seconds)}>
                ▶ {fmtShort(t.min_seconds)}{t.max_seconds ? `–${fmtShort(t.max_seconds)}` : ''}
              </button>
            {/each}
          </li>
        {/each}
      </ol>
    </div>

    <details>
      <summary>Raw JSON</summary>
      <pre>{JSON.stringify(result, null, 2)}</pre>
    </details>
  {/if}
</section>

<style>
  .paste {
    border: 2px dashed var(--line);
    border-radius: 10px;
    padding: 18px;
    color: var(--muted);
    min-height: 56px;
    outline: none;
  }
  .paste:focus {
    border-color: var(--accent);
  }
  textarea {
    width: 100%;
    font: 13px/1.4 ui-monospace, monospace;
    box-sizing: border-box;
    background: var(--card);
    color: var(--fg);
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .qty {
    min-width: 72px;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .note {
    color: var(--muted);
  }
  ol {
    padding-left: 22px;
  }
  li {
    margin: 8px 0;
    line-height: 1.5;
  }
  .link {
    color: var(--accent);
  }
  .link small {
    color: var(--muted);
    word-break: break-all;
  }
  pre {
    font-size: 11px;
    overflow: auto;
    max-height: 300px;
  }
</style>

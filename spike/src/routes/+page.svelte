<script lang="ts">
  import PasteTab from '$lib/PasteTab.svelte';
  import TimersTab from '$lib/TimersTab.svelte';
  import VideoTab from '$lib/VideoTab.svelte';
  import SignInTab from '$lib/SignInTab.svelte';
  import { timers } from '$lib/timers.svelte';

  const tabs = ['Paste', 'Timers', 'Video', 'Sign-in'] as const;
  let tab = $state<(typeof tabs)[number]>('Paste');
  let running = $derived(timers.list.filter((t) => !t.fired).length);
</script>

<header>
  <h1>Mise <span>spike</span></h1>
  <nav>
    {#each tabs as t}
      <button class:active={tab === t} onclick={() => (tab = t)}>
        {t}{#if t === 'Timers' && running}<span class="count">{running}</span>{/if}
      </button>
    {/each}
  </nav>
</header>

<main>
  <!-- keep every tab mounted so the video and sign-in state survive switching -->
  <div hidden={tab !== 'Paste'}><PasteTab /></div>
  <div hidden={tab !== 'Timers'}><TimersTab /></div>
  <div hidden={tab !== 'Video'}><VideoTab /></div>
  <div hidden={tab !== 'Sign-in'}><SignInTab /></div>
</main>

<style>
  :global(:root) {
    --bg: #faf8f5;
    --fg: #1f1d1a;
    --muted: #6d675f;
    --card: #ffffff;
    --line: #e3ddd4;
    --accent: #b5532a;
    --accent-fg: #ffffff;
    color-scheme: light dark;
  }
  @media (prefers-color-scheme: dark) {
    :global(:root) {
      --bg: #171513;
      --fg: #ece7e0;
      --muted: #a39a8f;
      --card: #221f1c;
      --line: #3a352f;
      --accent: #e07a4b;
      --accent-fg: #171513;
    }
  }
  :global(body) {
    margin: 0;
    background: var(--bg);
    color: var(--fg);
    font: 15px/1.45 system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif;
  }
  :global(button) {
    font: inherit;
    padding: 8px 14px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--fg);
    cursor: pointer;
  }
  :global(button.primary) {
    background: var(--accent);
    color: var(--accent-fg);
    border-color: var(--accent);
  }
  :global(button:disabled) {
    opacity: 0.5;
  }
  :global(input) {
    font: inherit;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--fg);
  }
  :global(.row) {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    margin: 10px 0;
  }
  :global(.card) {
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 12px 16px;
    margin: 12px 0;
  }
  :global(.card h3) {
    margin: 0 0 8px;
    font-size: 16px;
  }
  :global(.check) {
    display: flex;
    gap: 10px;
    align-items: baseline;
    padding: 5px 0;
  }
  :global(.muted) {
    color: var(--muted);
    font-size: 13px;
  }
  :global(.error) {
    color: #c0392b;
    white-space: pre-wrap;
  }
  :global(.badge) {
    display: inline-block;
    font-size: 11px;
    padding: 1px 7px;
    margin: 0 4px;
    border-radius: 99px;
    background: var(--line);
    color: var(--fg);
    vertical-align: middle;
  }
  :global(.badge.temp) {
    background: #f3d9c9;
    color: #7a3315;
  }
  :global(button.timer) {
    padding: 2px 10px;
    font-size: 13px;
    margin-left: 4px;
    border-color: var(--accent);
    color: var(--accent);
  }
  header {
    position: sticky;
    top: 0;
    background: var(--bg);
    border-bottom: 1px solid var(--line);
    padding: 10px 16px 0;
    padding-top: max(10px, env(safe-area-inset-top));
    z-index: 2;
  }
  h1 {
    margin: 0 0 8px;
    font-size: 20px;
  }
  h1 span {
    color: var(--muted);
    font-weight: 400;
  }
  nav {
    display: flex;
    gap: 4px;
    overflow-x: auto;
  }
  nav button {
    border: 0;
    border-radius: 8px 8px 0 0;
    background: transparent;
    border-bottom: 3px solid transparent;
  }
  nav button.active {
    border-bottom-color: var(--accent);
    font-weight: 600;
  }
  .count {
    background: var(--accent);
    color: var(--accent-fg);
    border-radius: 99px;
    font-size: 11px;
    padding: 0 6px;
    margin-left: 6px;
  }
  main {
    padding: 12px 16px 40px;
    max-width: 760px;
    margin: 0 auto;
  }
</style>

<script lang="ts">
  import { openUrl } from '@tauri-apps/plugin-opener';

  const KEY = 'mise-spike-video';
  const saved = (() => {
    try {
      return JSON.parse(localStorage.getItem(KEY) ?? '{}');
    } catch {
      return {};
    }
  })();

  let url = $state<string>(saved.url ?? '');
  let wrapper = $state<string>(saved.wrapper ?? '');
  let mode = $state<'youtube' | 'nocookie' | 'wrapper'>('youtube');
  let start = $state(0);

  function ytId(s: string): string | null {
    const m = s.match(/(?:v=|youtu\.be\/|shorts\/|embed\/|live\/)([A-Za-z0-9_-]{11})/) ?? s.trim().match(/^([A-Za-z0-9_-]{11})$/);
    return m?.[1] ?? null;
  }

  let id = $derived(ytId(url));
  let src = $derived.by(() => {
    if (!id) return '';
    const q = `playsinline=1&rel=0${start ? `&start=${start}` : ''}`;
    if (mode === 'nocookie') return `https://www.youtube-nocookie.com/embed/${id}?${q}`;
    if (mode === 'wrapper') return wrapper ? `${wrapper}${wrapper.includes('?') ? '&' : '?'}v=${id}&start=${start}` : '';
    return `https://www.youtube.com/embed/${id}?${q}`;
  });

  $effect(() => {
    try {
      localStorage.setItem(KEY, JSON.stringify({ url, wrapper }));
    } catch {
      /* not persisted */
    }
  });
</script>

<section>
  <p class="muted">
    Paste the focaccia video link from OneNote. If the player shows "Error 153", switch variants. App origin:
    <code>{location.origin}</code>
  </p>
  <input placeholder="https://www.youtube.com/watch?v=…" bind:value={url} />
  <div class="row">
    <label><input type="radio" bind:group={mode} value="youtube" /> youtube.com</label>
    <label><input type="radio" bind:group={mode} value="nocookie" /> youtube-nocookie</label>
    <label><input type="radio" bind:group={mode} value="wrapper" /> wrapper page</label>
  </div>
  {#if mode === 'wrapper'}
    <input placeholder="https://recipes.mversion.com/embed (not hosted yet)" bind:value={wrapper} />
  {/if}

  {#if src}
    {#key src}
      <div class="frame">
        <iframe
          {src}
          title="Recipe video"
          referrerpolicy="strict-origin-when-cross-origin"
          allow="autoplay; encrypted-media; picture-in-picture; fullscreen"
          allowfullscreen
        ></iframe>
      </div>
    {/key}
    <div class="row">
      <button onclick={() => (start = 0)}>From start</button>
      <button onclick={() => (start = 90)}>Jump to 1:30</button>
      <button onclick={() => (start = 240)}>Jump to 4:00</button>
      <button onclick={() => openUrl(`https://www.youtube.com/watch?v=${id}&t=${start}s`)}>Open in YouTube</button>
    </div>
  {:else if url && !id}
    <p class="error">That doesn't look like a YouTube link.</p>
  {/if}
</section>

<style>
  input:not([type]) {
    width: 100%;
    box-sizing: border-box;
    margin: 6px 0;
  }
  .frame {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    margin: 10px 0;
    background: #000;
    border-radius: 8px;
    overflow: hidden;
  }
  iframe {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
  }
  code {
    font-size: 12px;
  }
</style>

<!-- Drop a picture on the window, or paste one (Ctrl+V), to set the photo.
     Shows a full-window target while a picture is dragged over. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import { importImageFile, pastedImage, watchPhotoDrops } from './photo';

  let { onphoto, onerror }: { onphoto: (name: string) => void; onerror: (message: string) => void } = $props();
  let over = $state(false);

  onMount(() => {
    const stop = watchPhotoDrops({ hover: (v) => (over = v), drop: (name) => onphoto(name), error: onerror });
    const paste = async (e: ClipboardEvent) => {
      const file = pastedImage(e);
      if (!file) return;
      e.preventDefault();
      try {
        onphoto(await importImageFile(file));
      } catch (err) {
        onerror(String(err));
      }
    };
    window.addEventListener('paste', paste);
    return () => {
      stop();
      window.removeEventListener('paste', paste);
    };
  });
</script>

{#if over}
  <div class="drop" aria-hidden="true">
    <div class="target">
      <Icon name="image" size={34} stroke={1.8} />
      <b>Drop to use as the photo</b>
    </div>
  </div>
{/if}

<style>
  .drop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    padding: 24px;
    background: color-mix(in srgb, var(--ground) 70%, transparent);
    backdrop-filter: blur(3px);
    pointer-events: none;
  }
  .target {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    width: min(460px, 100%);
    padding: 48px 24px;
    border: 2.5px dashed var(--accent);
    border-radius: 22px;
    background: var(--surface);
    color: var(--accent);
    font-size: 18px;
    box-shadow: 0 20px 50px rgb(0 0 0 / 0.12);
  }
  b {
    color: var(--ink);
  }
</style>

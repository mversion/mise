<script lang="ts">
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import Icon from '$lib/Icon.svelte';
  import { api, photoUrl } from '$lib/api';
  import { cook, Doing } from '$lib/cook.svelte';
  import { timers } from '$lib/timers.svelte';
  import { sync } from '$lib/sync.svelte';
  import { ownerName } from '$lib/people.svelte';
  import { fmtClock, fmtShort, tone } from '$lib/format';
  import type { RecipeSummary } from '$lib/types';

  let kind = $derived((page.url.searchParams.get('kind') ?? '') as '' | 'food' | 'drink');
  let favourites = $derived(page.url.searchParams.get('fav') === '1');

  let text = $state('');
  let withIng = $state<string[]>([]);
  let without = $state<string[]>([]);
  let adding = $state<'with' | 'without' | null>(null);
  let draft = $state('');
  let results = $state<RecipeSummary[]>([]);
  let loaded = $state(false);
  let error = $state('');
  let searchEl: HTMLInputElement | undefined = $state();

  $effect(() => {
    const q = { text, with: withIng, without, kind, favourites };
    void sync.version; // reload when a sync brings changes
    const handle = setTimeout(async () => {
      try {
        results = await api.list(q);
        error = '';
      } catch (e) {
        error = String(e);
      }
      loaded = true;
    }, 60);
    return () => clearTimeout(handle);
  });

  function setKind(k: '' | 'food' | 'drink') {
    goto(k ? `/?kind=${k}` : favourites ? '/?fav=1' : '/', { replaceState: true, keepFocus: true, noScroll: true });
  }

  function addIngredient() {
    const v = draft.trim().toLowerCase();
    if (v && adding) {
      if (adding === 'with' && !withIng.includes(v)) withIng = [...withIng, v];
      if (adding === 'without' && !without.includes(v)) without = [...without, v];
    }
    draft = '';
    adding = null;
  }

  function onKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      searchEl?.focus();
    }
  }

  let filtering = $derived(!!text.trim() || withIng.length > 0 || without.length > 0);
  let heading = $derived(
    favourites ? 'Favourites' : kind === 'drink' ? 'What are we pouring?' : kind === 'food' ? 'What are we cooking?' : 'What are we making?',
  );
  let countLabel = $derived(
    `${results.length} ${kind === 'drink' ? (results.length === 1 ? 'drink' : 'drinks') : kind === 'food' ? (results.length === 1 ? 'dish' : 'dishes') : results.length === 1 ? 'recipe' : 'recipes'}`,
  );
  let cookingTimers = $derived(timers.list.filter((t) => t.recipeId === cook.session?.recipeId).slice(0, 2));
</script>

<svelte:window onkeydown={onKey} />

<div class="wrap">
  <header>
    <div class="top">
      <h1>{heading}</h1>
      <div class="seg" role="group" aria-label="Show">
        <button aria-pressed={kind === ''} onclick={() => setKind('')}>All</button>
        <button aria-pressed={kind === 'food'} onclick={() => setKind('food')}>Food</button>
        <button aria-pressed={kind === 'drink'} onclick={() => setKind('drink')}>Drinks</button>
      </div>
    </div>

    <label class="search">
      <Icon name="search" size={22} stroke={2} />
      <span class="sr-only">Search recipes</span>
      <input bind:this={searchEl} bind:value={text} type="search" placeholder="Search recipes, ingredients, notes…" />
      <kbd>Ctrl K</kbd>
    </label>

    <div class="chips">
      {#if withIng.length}<span class="muted small">With</span>{/if}
      {#each withIng as w}
        <button class="ing with" onclick={() => (withIng = withIng.filter((x) => x !== w))} aria-label="Remove {w}">
          {w} <Icon name="x" size={14} stroke={2.6} />
        </button>
      {/each}
      {#if without.length}<span class="muted small gap">Without</span>{/if}
      {#each without as w}
        <button class="ing without" onclick={() => (without = without.filter((x) => x !== w))} aria-label="Remove {w}">
          {w} <Icon name="x" size={14} stroke={2.6} />
        </button>
      {/each}

      {#if adding}
        <form
          class="ing-form"
          onsubmit={(e) => {
            e.preventDefault();
            addIngredient();
          }}
        >
          <!-- svelte-ignore a11y_autofocus -->
          <input
            class="ing-input"
            bind:value={draft}
            autofocus
            placeholder={adding === 'with' ? 'Ingredient to include' : 'Ingredient to leave out'}
            onblur={addIngredient}
            onkeydown={(e) => e.key === 'Escape' && ((draft = ''), (adding = null))}
          />
        </form>
      {:else}
        <button class="ing add" onclick={() => (adding = 'with')}><Icon name="plus" size={14} stroke={2.6} /> With ingredient</button>
        <button class="ing add" onclick={() => (adding = 'without')}><Icon name="x" size={14} stroke={2.6} /> Without</button>
      {/if}
    </div>
  </header>

  {#if cook.session && !filtering}
    <a class="cooking" href="/cook?id={cook.session.recipeId}">
      <div class="cooking-title">
        <span class="pulse"></span>
        <div>
          <div class="eyebrow">{Doing(cook.session.kind)} now</div>
          <div class="cooking-name">
            {cook.session.title}{cook.session.idx >= 0 ? ` · step ${cook.session.idx + 1}` : ' · getting ready'}
          </div>
        </div>
      </div>
      <div class="cooking-timers">
        {#each cookingTimers as t (t.id)}
          <div class="ct">
            <span class="ct-label">{t.label}</span>
            <span class="ct-time" class:hot={!t.fired}>{t.fired ? 'Done' : fmtClock(timers.left(t))}</span>
          </div>
        {/each}
      </div>
      <span class="open">Open <Icon name="next" size={18} stroke={2.2} /></span>
    </a>
  {/if}

  <section aria-label="Recipes">
    <div class="list-head">
      <h2>{countLabel}</h2>
      <span class="muted small sort">{filtering ? 'Best matches first' : 'Recently changed first'}</span>
    </div>

    {#if error}
      <p class="error">{error}</p>
    {:else if loaded && results.length === 0}
      <div class="empty">
        {#if filtering}
          <h3>Nothing matches</h3>
          <p class="muted">Try fewer words or remove an ingredient filter.</p>
        {:else}
          <h3>No recipes here yet</h3>
          <p class="muted">Paste one from OneNote, or type it in.</p>
          <a class="btn btn-dark" href="/add"><Icon name="plus" size={18} /> Add recipe</a>
        {/if}
      </div>
    {:else}
      <div class="grid">
        {#each results as r (r.id)}
          {@const [bg, ink] = tone(r.title)}
          {@const src = photoUrl(r.photo)}
          <a class="card" href="/recipe?id={r.id}">
            <div class="photo" style="background: {bg}; color: {ink}">
              {#if src}
                <img {src} alt="" />
              {:else}
                <span class="mono" aria-hidden="true">{r.title.slice(0, 1)}</span>
              {/if}
              {#if r.tags[0]}<span class="tag">{r.tags[0]}</span>{/if}
              {#if r.favourite}<span class="fav" aria-label="Favourite"><Icon name="heart" size={15} fill stroke={0} /></span>{/if}
              {#if ownerName(r.owner) && ownerName(r.owner) !== 'You'}
                <span class="owner" title="Added by {ownerName(r.owner)}">{ownerName(r.owner).slice(0, 1).toUpperCase()}</span>
              {/if}
            </div>
            <div class="card-text">
              <span class="card-title">{r.title}</span>
              <span class="card-meta">
                {#if r.total_seconds}<Icon name="clock" size={15} stroke={2} /><span>{fmtShort(r.total_seconds)}</span>{/if}
                {#if r.total_seconds && r.tags[1]}<span>·</span>{/if}
                {#if r.tags[1]}<span class="cap">{r.tags[1]}</span>{/if}
              </span>
            </div>
          </a>
        {/each}
      </div>
    {/if}
  </section>
</div>

<style>
  .wrap {
    padding: 40px 44px 56px;
    display: flex;
    flex-direction: column;
    gap: 30px;
  }
  header {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
  }
  h1 {
    font-size: 44px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.03em;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 56px;
    padding: 0 18px;
    border-radius: 16px;
    background: var(--ground);
    color: var(--muted);
    border: 1.5px solid transparent;
  }
  .search:focus-within {
    border-color: #c9cdc8;
    background: var(--surface);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    font-size: 17px;
    color: var(--ink);
  }
  kbd {
    font: 600 12px var(--body);
    padding: 3px 8px;
    border-radius: 6px;
    background: var(--surface);
    color: var(--muted);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-height: 34px;
  }
  .small {
    font-size: 13px;
  }
  .gap {
    margin-left: 8px;
  }
  .ing {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 12px;
    border-radius: 99px;
    border: 0;
    font-size: 14px;
    font-weight: 600;
  }
  .ing.with {
    background: var(--green-soft);
    color: var(--green-text);
  }
  .ing.without {
    background: var(--surface);
    border: 1.5px solid #e7b9ac;
    color: var(--accent-text);
  }
  .ing.add {
    background: transparent;
    border: 1.5px dashed #c9cdc8;
    color: var(--ink-2);
    font-weight: 500;
  }
  .ing.add:hover {
    border-color: #9aa1a8;
    color: var(--ink);
  }
  .ing-input {
    height: 34px;
    padding: 0 14px;
    border-radius: 99px;
    border: 1.5px solid #9aa1a8;
    outline: 0;
    min-width: 220px;
  }
  .cooking {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 24px;
    padding: 20px 24px;
    border-radius: 20px;
    background: var(--ink);
    color: #f3f3f0;
  }
  .cooking:hover {
    background: #202327;
  }
  .cooking-title {
    display: flex;
    align-items: center;
    gap: 14px;
    flex: 1 1 260px;
    min-width: 0;
  }
  .pulse {
    width: 10px;
    height: 10px;
    border-radius: 99px;
    background: #ff6b4a;
    box-shadow: 0 0 0 6px rgba(255, 107, 74, 0.18);
    flex: none;
  }
  .eyebrow {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #a4abb2;
    font-weight: 600;
  }
  .cooking-name {
    font-family: var(--display);
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .cooking-timers {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .ct {
    display: flex;
    flex-direction: column;
    padding: 8px 14px;
    border-radius: 12px;
    background: #24272b;
    min-width: 150px;
  }
  .ct-label {
    font-size: 12px;
    color: #a4abb2;
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ct-time {
    font-family: var(--display);
    font-size: 24px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .ct-time.hot {
    color: #ff8a6e;
  }
  .open {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .list-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    font-size: 22px;
    font-weight: 700;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 22px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    border-radius: 18px;
    transition: transform 0.18s ease;
  }
  @media (hover: hover) {
    .card:hover {
      transform: translateY(-3px);
    }
    .card:hover .photo {
      box-shadow: 0 14px 30px -18px rgba(22, 24, 27, 0.5);
    }
  }
  .mono {
    font-family: var(--display);
    font-size: 72px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.04em;
    opacity: 0.32;
  }
  .photo {
    position: relative;
    aspect-ratio: 4 / 3;
    border-radius: 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    transition: box-shadow 0.18s ease;
  }
  .photo :global(svg) {
    opacity: 0.5;
  }
  .photo img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .tag {
    position: absolute;
    left: 10px;
    top: 10px;
    height: 26px;
    padding: 0 10px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.9);
    font-size: 12px;
    font-weight: 600;
    display: flex;
    align-items: center;
    color: var(--ink);
    text-transform: capitalize;
  }
  .fav {
    position: absolute;
    right: 10px;
    top: 10px;
    width: 28px;
    height: 28px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.9);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .owner {
    position: absolute;
    right: 10px;
    bottom: 10px;
    width: 28px;
    height: 28px;
    border-radius: 99px;
    background: var(--accent);
    color: #fff;
    font-size: 12px;
    font-weight: 700;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 2px solid #fff;
  }
  .card-text {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 0 4px;
  }
  .card-title {
    font-family: var(--display);
    font-size: 19px;
    font-weight: 700;
    letter-spacing: -0.015em;
    line-height: 1.2;
  }
  .card-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 14px;
    color: var(--muted);
    min-height: 21px;
  }
  .cap {
    text-transform: capitalize;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 40px;
    border-radius: 20px;
    background: var(--soft);
  }
  .empty p {
    margin: 0;
  }
  .error {
    color: var(--accent-text);
  }
  @media (max-width: 760px) {
    .wrap {
      padding: 16px 16px 32px;
      gap: 18px;
    }
    header {
      gap: 12px;
    }
    h1 {
      font-size: 26px;
      white-space: nowrap;
    }
    /* The Drinks tab already does this on the phone */
    .top .seg {
      display: none;
    }
    .search {
      height: 48px;
      padding: 0 14px;
      border-radius: 14px;
    }
    .search input {
      font-size: 16px;
    }
    kbd,
    .sort {
      display: none;
    }
    .chips {
      flex-wrap: nowrap;
      overflow-x: auto;
      scrollbar-width: none;
      margin: 0 -16px;
      padding: 0 16px;
    }
    .ing {
      height: 36px;
      flex: none;
      white-space: nowrap;
    }
    .ing.add {
      border: 0;
      background: var(--soft);
      color: var(--ink-2);
    }
    .ing-input {
      min-width: 200px;
      height: 36px;
    }
    .mono {
      font-size: 56px;
    }
    .cooking {
      padding: 14px 16px;
      gap: 12px;
      border-radius: 16px;
    }
    .cooking-name {
      font-size: 18px;
    }
    .grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 14px;
    }
    .card-title {
      font-size: 16px;
    }
    .ct {
      min-width: 0;
    }
  }
</style>

<script lang="ts">
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { ask, save } from '@tauri-apps/plugin-dialog';
  import { invoke } from '@tauri-apps/api/core';
  import { isAndroid } from '$lib/timers.svelte';
  import { pickPhoto } from '$lib/photo';
  import PhotoDrop from '$lib/PhotoDrop.svelte';
  import Icon from '$lib/Icon.svelte';
  import { api, photoUrl } from '$lib/api';
  import { cook, doing } from '$lib/cook.svelte';
  import { timers } from '$lib/timers.svelte';
  import { sync } from '$lib/sync.svelte';
  import { addedBy as ownerName } from '$lib/people.svelte';
  import { fmtRepeat, fmtShort, fmtTemp, fmtTimer, ingredientLine, sectionColor, tone } from '$lib/format';
  import { convertible, prefs, type Units } from '$lib/units.svelte';
  import { componentNames, groupSteps, ovenTemp, timerLabel, totalSeconds, youtubeId } from '$lib/recipe-view';
  import type { Recipe, Timer } from '$lib/types';

  let id = $derived(page.url.searchParams.get('id') ?? '');
  let recipe = $state<Recipe | null>(null);
  let missing = $state(false);
  let batches = $state(1);
  let checked = $state<Record<string, boolean>>({});
  let showVideo = $state(false);
  let notice = $state('');

  $effect(() => {
    const current = id;
    void sync.version;
    api.get(current).then((r) => {
      if (current !== id) return;
      recipe = r;
      missing = !r;
      batches = cook.session?.recipeId === current ? cook.session.batches : 1;
    });
  });

  let names = $derived(recipe ? componentNames(recipe) : []);
  let hasApprox = $derived(!!recipe && recipe.components.some((c) => c.ingredients.some((i) => ingredientLine(i, 1, prefs.units).approx)));
  let canConvert = $derived(!!recipe && convertible(recipe.components.flatMap((c) => c.ingredients)));
  const UNIT_CHOICES: [Units, string][] = [
    ['written', 'As written'],
    ['metric', 'Metric'],
    ['us', 'US'],
  ];
  let groups = $derived(recipe ? groupSteps(recipe) : []);
  let total = $derived(recipe ? totalSeconds(recipe) : 0);
  let oven = $derived(recipe ? ovenTemp(recipe) : '');
  let video = $derived(youtubeId(recipe?.video?.url));
  let photo = $derived(photoUrl(recipe?.photo));
  let toneColors = $derived(tone(recipe?.title ?? ''));
  let makes = $derived(
    recipe?.makes ? (batches > 1 ? `${batches} × ${recipe.makes}` : recipe.makes) : batches > 1 ? `${batches} batches` : '1 batch',
  );

  function startTimer(t: Timer, stepIndex: number) {
    if (!recipe) return;
    const step = recipe.steps[stepIndex];
    timers.start(timerLabel(step), t.max_seconds ?? t.min_seconds, recipe.id, recipe.title);
    notice = `Timer started: ${fmtShort(t.max_seconds ?? t.min_seconds)}`;
    setTimeout(() => (notice = ''), 2500);
  }

  async function toggleFavourite() {
    if (!recipe) return;
    const fav = !recipe.favourite;
    await api.favourite(recipe.id, fav);
    recipe.favourite = fav;
  }

  /** Send this recipe to someone: a .mise file they open from Add recipe. */
  async function share() {
    if (!recipe) return;
    try {
      if (isAndroid) {
        const path = await invoke<string>('share_recipe_file', { id: recipe.id });
        await invoke('alarm', { cmd: 'shareFile', payload: { path, title: recipe.title } });
      } else {
        const name = recipe.title.replace(/[^\p{L}\p{N} -]+/gu, ' ').replace(/\s+/g, ' ').trim() || 'Recipe';
        const path = await save({ defaultPath: `${name}.mise`, filters: [{ name: 'Mise recipe', extensions: ['mise'] }] });
        if (!path) return;
        await invoke('save_recipe_file', { id: recipe.id, path });
        notice = 'Saved. Anyone with Mise can open it from Add recipe.';
        setTimeout(() => (notice = ''), 5000);
      }
    } catch (e) {
      notice = String(e);
    }
  }

  async function addPhoto() {
    if (!recipe) return;
    try {
      const name = await pickPhoto();
      if (name) await setPhoto(name);
    } catch (e) {
      notice = String(e);
    }
  }

  /** A dropped, pasted or picked picture becomes the recipe's photo. */
  async function setPhoto(name: string) {
    if (!recipe) return;
    try {
      recipe = await api.save({ ...recipe, photo: name });
    } catch (e) {
      notice = String(e);
    }
  }

  async function remove() {
    if (!recipe) return;
    const yes = await ask(`Delete "${recipe.title}"? You can't undo this yet.`, { title: 'Delete recipe', kind: 'warning', okLabel: 'Delete', cancelLabel: 'Keep it' });
    if (!yes) return;
    await api.remove(recipe.id);
    if (cook.session?.recipeId === recipe.id) cook.end();
    goto('/');
  }

  function startCooking() {
    if (!recipe) return;
    cook.begin(recipe.id, recipe.title, batches, recipe.kind);
    goto(`/cook?id=${recipe.id}`);
  }
</script>

{#if recipe}<PhotoDrop onphoto={setPhoto} onerror={(m) => (notice = m)} />{/if}

{#if missing}
  <div class="wrap">
    <a class="back" href="/"><Icon name="back" /> Recipes</a>
    <h1>That recipe isn't here any more</h1>
  </div>
{:else if recipe}
  <div class="wrap">
    <div class="toolbar">
      <a class="back" href="/"><Icon name="back" /> Recipes</a>
      <div class="actions">
        {#if notice}<span class="notice" role="status">{notice}</span>{/if}
        <button class="btn" aria-pressed={recipe.favourite} onclick={toggleFavourite} aria-label={recipe.favourite ? 'Remove from favourites' : 'Add to favourites'}>
          <span style:color={recipe.favourite ? 'var(--accent)' : 'inherit'} style="display:inline-flex"><Icon name="heart" size={18} fill={recipe.favourite} stroke={recipe.favourite ? 0 : 1.9} /></span>
        </button>
        <a class="btn" href="/edit?id={recipe.id}"><Icon name="edit" size={18} /> Edit</a>
        <button class="btn" onclick={share} aria-label="Share recipe" title="Save it as a file to send to someone"><Icon name="share" size={18} /></button>
        <button class="btn" onclick={remove} aria-label="Delete recipe"><Icon name="trash" size={18} /></button>
        <button class="btn btn-primary" onclick={startCooking}>
          <Icon name="play" size={16} fill stroke={0} />
          {cook.session?.recipeId === recipe.id ? `Back to ${doing(recipe.kind)}` : `Start ${doing(recipe.kind)}`}
        </button>
      </div>
    </div>

    <div class="hero">
      <div class="hero-photo" style="background: {toneColors[0]}; color: {toneColors[1]}">
        {#if photo}
          <img src={photo} alt={recipe.title} />
        {:else}
          <span class="mono" aria-hidden="true">{recipe.title.slice(0, 1)}</span>
        {/if}
        <button class="photo-btn" onclick={addPhoto} title="Or drop a picture on the window, or paste one with Ctrl+V"><Icon name="image" size={16} /> {photo ? 'Change photo' : 'Add a photo'}</button>
        <!-- Phone: the toolbar's actions sit on the photo -->
        <div class="photo-actions">
          <a class="round" href="/" aria-label="Back to recipes"><Icon name="back" size={20} stroke={2.2} /></a>
          <span class="grow"></span>
          <button class="round" onclick={toggleFavourite} aria-label={recipe.favourite ? 'Remove from favourites' : 'Add to favourites'}>
            <span style:color={recipe.favourite ? 'var(--accent)' : 'inherit'} style="display:inline-flex"><Icon name="heart" size={20} fill={recipe.favourite} stroke={recipe.favourite ? 0 : 2} /></span>
          </button>
          <button class="round" onclick={share} aria-label="Share recipe"><Icon name="share" size={19} stroke={2} /></button>
          <a class="round" href="/edit?id={recipe.id}" aria-label="Edit recipe"><Icon name="edit" size={19} stroke={2} /></a>
        </div>
      </div>
      <div class="hero-text">
        <div class="pills">
          {#each recipe.tags.slice(0, 3) as t}<span class="pill tag">{t}</span>{/each}
          {#if recipe.private}<span class="pill">Only you</span>{/if}
        </div>
        <h1>{recipe.title}</h1>
        {#if recipe.description}<p class="lead">{recipe.description}</p>{/if}

        <div class="stats">
          <div><span>Total</span><b>{total ? fmtShort(total) : '—'}</b></div>
          <div><span>Steps</span><b>{recipe.steps.length}</b></div>
          {#if recipe.kind === 'drink'}
            <div><span>Ingredients</span><b>{recipe.components.reduce((n, c) => n + c.ingredients.length, 0)}</b></div>
          {:else}
            <div><span>Oven</span><b>{oven || '—'}</b></div>
          {/if}
          <div><span>Makes</span><b>{makes}</b></div>
        </div>

        <div class="batches">
          <span class="label">{recipe.kind === 'drink' ? 'Serves' : 'Batches'}</span>
          <div class="seg" role="group" aria-label="Batches">
            {#each [1, 2, 3, 4] as n}
              <button aria-pressed={batches === n} onclick={() => (batches = n)}>×{n}</button>
            {/each}
          </div>
          {#if batches > 1}<span class="muted small">Quantities are scaled.</span>{/if}
        </div>
        {#if canConvert}
          <div class="batches">
            <span class="label">Units</span>
            <div class="seg" role="group" aria-label="Units">
              {#each UNIT_CHOICES as [u, label]}
                <button aria-pressed={prefs.units === u} onclick={() => prefs.set(u)}>{label}</button>
              {/each}
            </div>
            {#if prefs.units !== 'written' && hasApprox}<span class="muted small">≈ converted by typical weight per cup.</span>{/if}
          </div>
        {/if}
      </div>
    </div>

    <!-- Phone: Start cooking / preparing stays within thumb reach -->
    <button class="btn btn-primary cta" onclick={startCooking}>
      <Icon name="play" size={18} fill stroke={0} />
      {cook.session?.recipeId === recipe.id ? `Back to ${doing(recipe.kind)}` : `Start ${doing(recipe.kind)}`}
    </button>

    {#if recipe.equipment.length || recipe.prep.length}
      <section class="before" aria-label="Before you start">
        <div class="before-head">
          <h2>Before you start</h2>
          <span class="muted small">Get these out first. {recipe.kind === 'drink' ? 'Step-by-step mode' : 'Cook mode'} ticks them off with you.</span>
        </div>
        <div class="before-body">
          {#if recipe.equipment.length}
            <div class="row">
              {#each recipe.equipment as e}<span class="tool">{e}</span>{/each}
            </div>
          {/if}
          {#if recipe.prep.length}
            <div class="row">
              {#each recipe.prep as p}
                <span class="tool prep" class:hot={/oven|preheat/i.test(p)}>
                  {#if /oven|preheat/i.test(p)}<Icon name="flame" size={16} />{/if}{p}
                </span>
              {/each}
            </div>
          {/if}
        </div>
      </section>
    {/if}

    <div class="body">
      <section class="ingredients" aria-label="Ingredients">
        <h2>Ingredients</h2>
        {#each recipe.components as c, ci}
          <div class="comp">
            <div class="comp-head">
              <span class="comp-name"><span class="swatch" style="background: {sectionColor(names, c.name)}"></span>{c.name}</span>
              <span class="muted small">{c.ingredients.length} {c.ingredients.length === 1 ? 'item' : 'items'}</span>
            </div>
            <div class="comp-list">
              {#each c.ingredients as ing, ii}
                {@const line = ingredientLine(ing, batches, prefs.units)}
                {@const key = `${ci}-${ii}`}
                <label class="ing" class:got={checked[key]}>
                  <input type="checkbox" bind:checked={checked[key]} />
                  <span class="qty">{line.qty}</span>
                  <span class="item">{line.item}<span class="muted">{line.note}</span></span>
                </label>
              {/each}
            </div>
          </div>
        {/each}
      </section>

      <section class="method" aria-label="Method">
        <h2>Method</h2>

        {#if recipe.video}
          <div class="video">
            {#if showVideo && video}
              <div class="frame">
                <iframe
                  src="https://www.youtube.com/embed/{video}?playsinline=1&rel=0&autoplay=1"
                  title={recipe.video.title ?? 'Recipe video'}
                  referrerpolicy="strict-origin-when-cross-origin"
                  allow="autoplay; encrypted-media; picture-in-picture; fullscreen"
                  allowfullscreen
                ></iframe>
              </div>
            {:else}
              <button class="video-card" onclick={() => (showVideo = true)} disabled={!video}>
                <span class="video-thumb" style={video ? `background-image: url(https://i.ytimg.com/vi/${video}/hqdefault.jpg)` : ''}>
                  <span class="play"><Icon name="play" size={20} fill stroke={0} /></span>
                </span>
                <span class="video-text">
                  <span class="eyebrow">Video · plays here</span>
                  <span class="video-title">{recipe.video.title ?? recipe.video.url}</span>
                </span>
              </button>
            {/if}
          </div>
        {/if}

        {#each groups as g}
          <div class="group">
            {#if g.section}
              <div class="group-head">
                <span class="swatch" style="background: {sectionColor(names, g.section)}"></span>
                <h3 class="section-label">{g.section}</h3>
                {#if g.parallel}<span class="along">runs alongside</span>{/if}
              </div>
            {/if}
            {#each g.steps as { n, step }}
              <div class="step">
                <span class="num">{n}</span>
                <div class="step-body">
                  <p>{step.text}</p>
                  {#if step.timers.length || step.temperature || step.repeat}
                    <div class="row">
                      {#if step.temperature}<span class="chip temp"><Icon name="flame" size={14} />{fmtTemp(step)}</span>{/if}
                      {#if step.repeat}<span class="chip"><Icon name="repeat" size={14} />{fmtRepeat(step)}</span>{/if}
                      {#each step.timers as t}
                        <button class="chip timer" onclick={() => startTimer(t, n - 1)} aria-label="Start {fmtTimer(t)} timer">
                          <Icon name="play" size={12} fill stroke={0} />{fmtTimer(t)}
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/each}

        {#if recipe.notes}
          <div class="notes">
            <h3 class="section-label">Notes</h3>
            <p>{recipe.notes}</p>
          </div>
        {/if}
        {#if (recipe.source && !['Paste', 'Manual'].includes(recipe.source)) || ownerName(recipe.owner)}
          <p class="meta">
            {#if ownerName(recipe.owner)}Added by {ownerName(recipe.owner)}{/if}{#if ownerName(recipe.owner) && recipe.source && !['Paste', 'Manual'].includes(recipe.source)} · {/if}{#if recipe.source && !['Paste', 'Manual'].includes(recipe.source)}From {recipe.source}{/if}
          </p>
        {/if}
        {#if recipe.links.length}
          <div class="row">
            {#each recipe.links as l}
              <a class="pill" href={l.url} target="_blank" rel="noreferrer"><Icon name="link" size={14} />{l.title ?? l.url}</a>
            {/each}
          </div>
        {/if}
      </section>
    </div>
  </div>
{/if}

<style>
  .wrap {
    padding: 28px 44px 64px;
    display: flex;
    flex-direction: column;
    gap: 36px;
    max-width: 1320px;
    margin: 0 auto;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    padding: 0 12px 0 6px;
    border-radius: 10px;
    color: var(--ink-2);
    font-weight: 600;
  }
  .back:hover {
    background: var(--ground);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .notice {
    font-size: 14px;
    color: var(--green-text);
    background: var(--green-soft);
    padding: 6px 12px;
    border-radius: 99px;
    font-weight: 600;
  }
  .hero {
    display: flex;
    flex-wrap: wrap;
    gap: 40px;
  }
  .hero-photo {
    flex: 1 1 420px;
    min-height: 340px;
    border-radius: 22px;
    position: relative;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .mono {
    font-family: var(--display);
    font-size: 140px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.04em;
    opacity: 0.3;
  }
  .photo-actions,
  .cta {
    display: none;
  }
  .meta {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .hero-photo img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .photo-btn {
    position: absolute;
    left: 14px;
    bottom: 14px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.92);
    color: var(--ink);
    font-size: 13px;
    font-weight: 600;
  }
  .hero-text {
    flex: 1 1 420px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    justify-content: center;
  }
  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .pill.tag {
    background: #f7ebcc;
    color: #6b4f0f;
    text-transform: capitalize;
  }
  h1 {
    font-size: clamp(40px, 5vw, 64px);
    font-weight: 800;
    line-height: 0.98;
    letter-spacing: -0.04em;
  }
  .lead {
    margin: 0;
    font-size: 17px;
    color: var(--ink-2);
    max-width: 540px;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 1px;
    background: var(--line);
    border-radius: 16px;
    overflow: hidden;
  }
  .stats div {
    background: var(--surface);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
  }
  .stats span {
    font-size: 12px;
    color: var(--muted);
    font-weight: 600;
  }
  .stats b {
    font-family: var(--display);
    font-size: 21px;
    font-weight: 700;
  }
  .batches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px;
  }
  .batches .seg button {
    min-width: 48px;
    font-weight: 700;
  }
  .label {
    font-weight: 600;
  }
  .small {
    font-size: 14px;
  }
  .before {
    display: flex;
    flex-wrap: wrap;
    gap: 24px;
    padding: 24px 28px;
    border-radius: 20px;
    background: var(--warm);
  }
  .before-head {
    flex: 1 1 200px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  h2 {
    font-size: 24px;
    font-weight: 700;
  }
  .before-body {
    flex: 3 1 520px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    padding: 4px 14px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid #e6e1d2;
    font-size: 14px;
    font-weight: 600;
  }
  .tool.hot {
    background: var(--accent-soft);
    border-color: transparent;
    color: var(--accent-text);
  }
  .body {
    display: flex;
    flex-wrap: wrap;
    gap: 44px;
    align-items: flex-start;
  }
  .ingredients {
    flex: 1 1 340px;
    max-width: 440px;
    display: flex;
    flex-direction: column;
    gap: 18px;
    position: sticky;
    top: 20px;
  }
  .ingredients h2,
  .method h2 {
    font-size: 28px;
  }
  .comp {
    border: 1px solid var(--line);
    border-radius: 18px;
    overflow: hidden;
  }
  .comp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 13px 18px;
    background: var(--soft);
  }
  .comp-name {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 700;
  }
  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .comp-list {
    display: flex;
    flex-direction: column;
    padding: 6px 8px;
  }
  .ing {
    display: flex;
    align-items: baseline;
    gap: 12px;
    padding: 8px 10px;
    border-radius: 10px;
    cursor: pointer;
  }
  .ing:hover {
    background: var(--soft);
  }
  .ing input {
    width: 18px;
    height: 18px;
    accent-color: var(--green);
    transform: translateY(3px);
    flex: none;
  }
  .ing.got .qty,
  .ing.got .item {
    color: var(--muted);
    text-decoration: line-through;
  }
  .qty {
    flex: none;
    min-width: 64px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .item {
    flex: 1;
  }
  .method {
    flex: 999 1 480px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 26px;
  }
  .video-card {
    display: flex;
    flex-wrap: wrap;
    gap: 18px;
    align-items: center;
    width: 100%;
    padding: 14px;
    border: 0;
    border-radius: 18px;
    background: var(--ink);
    color: #f3f3f0;
    text-align: left;
  }
  .video-card:hover:not(:disabled) {
    background: #202327;
  }
  .video-thumb {
    flex: 0 0 220px;
    aspect-ratio: 16 / 9;
    border-radius: 12px;
    background: #2a2d31 center / cover;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .play {
    width: 48px;
    height: 48px;
    border-radius: 99px;
    background: #ff6b4a;
    color: var(--ink);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .video-text {
    flex: 1 1 240px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .eyebrow {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #a4abb2;
    font-weight: 600;
  }
  .video-title {
    font-weight: 600;
    line-height: 1.35;
  }
  .frame {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: 18px;
    overflow: hidden;
    background: #000;
  }
  .frame iframe {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
  }
  .group {
    display: flex;
    flex-direction: column;
  }
  .group-head {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-bottom: 8px;
  }
  .along {
    font-size: 12px;
    color: var(--green-text);
    background: var(--green-soft);
    border-radius: 99px;
    padding: 2px 9px;
    font-weight: 600;
  }
  .step {
    display: flex;
    gap: 16px;
    padding: 14px 0;
    border-top: 1px solid var(--line-2);
  }
  .num {
    flex: none;
    width: 32px;
    height: 32px;
    border-radius: 99px;
    background: var(--ground);
    font-weight: 700;
    font-size: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .step-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 4px;
  }
  .step-body p {
    margin: 0;
    font-size: 16px;
  }
  .notes p {
    margin: 6px 0 0;
    white-space: pre-wrap;
  }
  @media (max-width: 760px) {
    .wrap {
      padding: 0 16px 96px;
      gap: 24px;
    }
    .toolbar {
      display: none;
    }
    .hero {
      gap: 16px;
    }
    .hero-photo {
      flex: none;
      width: calc(100% + 32px);
      min-height: 0;
      aspect-ratio: 16 / 10;
      margin: 0 -16px;
      border-radius: 0;
    }
    .mono {
      font-size: 96px;
    }
    .photo-actions {
      display: flex;
      position: absolute;
      top: 12px;
      left: 12px;
      right: 12px;
      gap: 8px;
    }
    .grow {
      flex: 1;
    }
    .round {
      width: 44px;
      height: 44px;
      border-radius: 99px;
      border: 0;
      padding: 0;
      background: rgba(255, 255, 255, 0.92);
      color: var(--ink);
      display: inline-flex;
      align-items: center;
      justify-content: center;
      box-shadow: 0 2px 8px rgba(22, 24, 27, 0.12);
    }
    .photo-btn {
      left: auto;
      right: 12px;
      bottom: 12px;
    }
    .hero-text {
      gap: 14px;
    }
    h1 {
      font-size: 34px;
      line-height: 1.02;
    }
    .lead {
      font-size: 16px;
    }
    .stats div {
      padding: 10px 12px;
    }
    .stats span {
      font-size: 11px;
    }
    .stats b {
      font-size: 17px;
    }
    .cta {
      display: flex;
      position: fixed;
      left: 16px;
      right: 16px;
      bottom: calc(72px + env(safe-area-inset-bottom));
      z-index: 4;
      height: 56px;
      border-radius: 16px;
      font-size: 17px;
      box-shadow: 0 10px 24px -10px rgba(201, 64, 31, 0.6);
    }
    .before {
      padding: 20px 16px;
      gap: 14px;
    }
    .ingredients {
      position: static;
      max-width: none;
    }
    .ingredients h2,
    .method h2 {
      font-size: 24px;
    }
    .ing {
      min-height: 48px;
      align-items: center;
    }
    .ing input {
      width: 22px;
      height: 22px;
      transform: none;
    }
    .step-body .row {
      padding: 4px 0;
    }
    .video-thumb {
      flex: 1 1 100%;
    }
  }
</style>

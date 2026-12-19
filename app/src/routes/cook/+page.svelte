<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import Icon from '$lib/Icon.svelte';
  import { api } from '$lib/api';
  import { cook, doing } from '$lib/cook.svelte';
  import { isAndroid, timers, type RunningTimer } from '$lib/timers.svelte';
  import { fmtClock, fmtRepeat, fmtTemp, fmtTimer, ingredientLine, sectionColor } from '$lib/format';
  import { prefs } from '$lib/units.svelte';
  import { componentNames, timerLabel } from '$lib/recipe-view';
  import type { Recipe } from '$lib/types';

  let id = $derived(page.url.searchParams.get('id') ?? '');
  let recipe = $state<Recipe | null>(null);
  let finished = $state(false);
  let wake = $state<'on' | 'off'>('off');
  let sentinel: WakeLockSentinel | null = null;

  $effect(() => {
    const current = id;
    api.get(current).then((r) => {
      if (current !== id) return;
      recipe = r;
      if (r && cook.session?.recipeId !== r.id) cook.begin(r.id, r.title, 1, r.kind);
    });
  });

  onMount(() => {
    const lock = async () => {
      try {
        sentinel = await navigator.wakeLock?.request('screen');
        wake = sentinel ? 'on' : 'off';
        sentinel?.addEventListener('release', () => (wake = 'off'));
      } catch {
        wake = 'off';
      }
    };
    lock();
    const again = () => document.visibilityState === 'visible' && lock();
    document.addEventListener('visibilitychange', again);
    // Light status bar icons over the dark cook screen.
    const bars = (dark: boolean) => isAndroid && invoke('alarm', { cmd: 'systemBars', payload: { dark } }).catch(() => {});
    bars(true);
    return () => {
      document.removeEventListener('visibilitychange', again);
      sentinel?.release();
      bars(false);
    };
  });

  let s = $derived(cook.session);
  let idx = $derived(s?.idx ?? -1);
  let round = $derived(s?.round ?? 1);
  let batches = $derived(s?.batches ?? 1);
  let names = $derived(recipe ? componentNames(recipe) : []);
  let step = $derived(recipe && idx >= 0 ? recipe.steps[idx] : null);
  let rounds = $derived(step?.repeat ? (step.repeat.max ?? step.repeat.min) : 0);
  let timer = $derived(step?.timers[0] ?? null);
  let timerSecs = $derived(timer ? (timer.max_seconds ?? timer.min_seconds) : 0);
  let isLast = $derived(!!recipe && idx === recipe.steps.length - 1);

  // The section's ingredients, shown on the first step of that section.
  let stepIngredients = $derived.by(() => {
    if (!recipe || !step?.section) return [];
    const first = recipe.steps.findIndex((x) => x.section === step.section);
    if (first !== idx) return [];
    const comp = recipe.components.find((c) => c.name.toLowerCase() === step.section!.toLowerCase());
    return comp ? comp.ingredients.map((i) => ingredientLine(i, batches, prefs.units)) : [];
  });

  let progress = $derived(recipe && recipe.steps.length ? Math.max(0, (idx + (rounds ? (round - 1) / rounds : 0)) / recipe.steps.length) : 0);

  let primaryLabel = $derived.by(() => {
    if (!step) return '';
    if (rounds) return timer ? `Round ${round} done, start ${fmtTimer(timer)}` : round < rounds ? `Round ${round} done` : 'Last round done';
    if (timer) return `Start ${fmtTimer(timer)} timer`;
    return isLast ? 'Finish' : 'Done, next step';
  });

  function go(i: number) {
    if (!recipe) return;
    finished = false;
    cook.update({ idx: Math.max(-1, Math.min(recipe.steps.length - 1, i)), round: 1 });
  }

  function next() {
    if (!recipe) return;
    if (isLast) finished = true;
    else go(idx + 1);
  }

  function primary() {
    if (!recipe || !step) return;
    if (timer) {
      const label = rounds ? `${step.section ?? 'Step ' + (idx + 1)} · round ${round}` : timerLabel(step);
      timers.start(label, timerSecs, recipe.id, recipe.title);
    }
    if (rounds && round < rounds) cook.update({ round: round + 1 });
    else next();
  }

  function onKey(e: KeyboardEvent) {
    if (e.target instanceof HTMLInputElement) return;
    if (e.key === 'ArrowRight') next();
    if (e.key === 'ArrowLeft') go(idx - 1);
  }

  function endCooking() {
    const rid = recipe?.id;
    cook.end();
    goto(rid ? `/recipe?id=${rid}` : '/');
  }

  // Rough clock times for the next few steps.
  let comingUp = $derived.by(() => {
    if (!recipe || idx < 0) return [];
    const now = timers.now;
    const running = timers.running.filter((t) => t.recipeId === recipe!.id);
    let at = now + (running.length ? Math.max(...running.map((t) => t.endsAt - now)) : 0);
    const out: { time: string; text: string }[] = [];
    for (let i = idx + 1; i < recipe.steps.length && out.length < 3; i++) {
      const st = recipe.steps[i];
      out.push({ time: new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }), text: st.text });
      if (!st.parallel) {
        const t = Math.max(0, ...st.timers.map((x) => x.max_seconds ?? x.min_seconds));
        const times = st.repeat ? (st.repeat.max ?? st.repeat.min) : 1;
        at += (t * times + 120) * 1000;
      }
    }
    return out;
  });

  const C = 2 * Math.PI * 26;
  function ring(t: RunningTimer) {
    return t.fired ? 0 : C * (timers.left(t) / t.durationS);
  }

  let checkTotal = $derived(
    recipe ? recipe.equipment.length + recipe.prep.length + recipe.components.reduce((n, c) => n + c.ingredients.length, 0) : 0,
  );
</script>

<svelte:window onkeydown={onKey} />

<div class="cook">
  <header>
    <div class="head-left">
      <a class="exit" href={recipe ? `/recipe?id=${recipe.id}` : '/'} aria-label="Back to the recipe"><Icon name="back" size={18} /><span class="label-text">Recipe</span></a>
      <span class="title">{recipe?.title ?? ''}</span>
      {#if batches > 1}<span class="badge">×{batches}</span>{/if}
    </div>
    <div class="head-right">
      <span class="status" title={wake === 'on' ? 'Screen stays on' : 'Screen may sleep'}><Icon name="sun" size={16} /><span class="label-text">{wake === 'on' ? 'Screen stays on' : 'Screen may sleep'}</span></span>
      <button class="end" onclick={endCooking}>End {doing(recipe?.kind)}</button>
    </div>
  </header>
  <div class="bar" aria-hidden="true"><div style="width: {Math.round(progress * 100)}%"></div></div>

  {#if recipe}
    <div class="cols">
      <nav class="rail" aria-label="Steps">
        <button class="rail-step" class:active={idx === -1} onclick={() => go(-1)}>
          <span class="dot" class:done={idx > -1}>{idx > -1 ? '✓' : '·'}</span>
          <span class="rail-text">Before you start</span>
        </button>
        {#each recipe.steps as st, i}
          <button class="rail-step" class:active={i === idx} class:done={i < idx} onclick={() => go(i)}>
            <span
              class="dot"
              class:done={i < idx}
              style={i === idx ? `background: ${sectionColor(names, st.section)}; color: #111315` : i < idx ? '' : `box-shadow: inset 0 0 0 1.5px ${sectionColor(names, st.section)}`}
              >{i < idx ? '✓' : i + 1}</span
            >
            <span class="rail-text">{st.text}</span>
          </button>
        {/each}
      </nav>

      <main class="stage">
        {#if finished}
          <div class="done-screen">
            <span class="big">Done.</span>
            <p class="text">Enjoy the {recipe.title.toLowerCase()}.</p>
            <div class="buttons">
              <button class="b-soft" onclick={() => go(recipe!.steps.length - 1)}>Back to last step</button>
              <button class="b-primary" onclick={endCooking}><Icon name="check" size={22} stroke={2.4} /> Finish {doing(recipe.kind)}</button>
            </div>
          </div>
        {:else if idx === -1}
          <div class="eyebrow">Before you start · {s?.checked.length ?? 0} of {checkTotal} ready</div>
          <h1 class="text">Get everything out first.</h1>
          <div class="mise">
            {#if recipe.equipment.length || recipe.prep.length}
              <div class="mise-col">
                <h2>Tools and prep</h2>
                {#each recipe.equipment as e}
                  {@const key = 'eq:' + e}
                  <label class="tick" class:got={s?.checked.includes(key)}>
                    <input type="checkbox" checked={s?.checked.includes(key)} onchange={() => cook.toggle(key)} />{e}
                  </label>
                {/each}
                {#each recipe.prep as p}
                  {@const key = 'prep:' + p}
                  <label class="tick" class:got={s?.checked.includes(key)}>
                    <input type="checkbox" checked={s?.checked.includes(key)} onchange={() => cook.toggle(key)} />{p}
                  </label>
                {/each}
              </div>
            {/if}
            {#each recipe.components as c}
              <div class="mise-col">
                <h2><span class="sw" style="background: {sectionColor(names, c.name)}"></span>{c.name}</h2>
                {#each c.ingredients as ing}
                  {@const key = 'ing:' + c.name + ':' + ing.raw}
                  {@const line = ingredientLine(ing, batches, prefs.units)}
                  <label class="tick" class:got={s?.checked.includes(key)}>
                    <input type="checkbox" checked={s?.checked.includes(key)} onchange={() => cook.toggle(key)} />
                    <b>{line.qty}</b>
                    <span>{line.item}<span class="dim">{line.note}</span></span>
                  </label>
                {/each}
              </div>
            {/each}
          </div>
          <div class="buttons">
            <button class="b-primary" onclick={() => go(0)}>Start step 1 <Icon name="next" size={22} stroke={2.4} /></button>
          </div>
        {:else if step}
          <div class="eyebrow">
            <span class="sw" style="background: {sectionColor(names, step.section)}"></span>
            Step {idx + 1} of {recipe.steps.length}{step.section ? ' · ' + step.section : ''}
          </div>

          {#if rounds}
            <div class="rounds">
              <span class="big">Round {round} <span class="of">of {rounds}</span></span>
              <div class="round-bars" aria-label="Round {round} of {rounds}">
                {#each Array.from({ length: rounds }, (_, i) => i + 1) as n}
                  <span class:past={n < round} class:now={n === round}></span>
                {/each}
              </div>
            </div>
          {/if}

          <p class="text">{step.text}</p>

          {#if step.temperature || step.timers.length || step.repeat || step.parallel}
            <div class="chips">
              {#if step.temperature}<span class="c hot"><Icon name="flame" size={16} />{fmtTemp(step)}</span>{/if}
              {#each step.timers as t}<span class="c"><Icon name="timer" size={16} />{fmtTimer(t)}</span>{/each}
              {#if step.repeat}<span class="c"><Icon name="repeat" size={16} />{fmtRepeat(step)}</span>{/if}
              {#if step.parallel}<span class="c green">Runs alongside the next steps</span>{/if}
            </div>
          {/if}

          {#if stepIngredients.length}
            <div class="step-ings">
              {#each stepIngredients as l}
                <span class="si"><b>{l.qty}</b> {l.item}</span>
              {/each}
            </div>
          {/if}

          <div class="buttons">
            <button class="b-soft" onclick={() => go(idx - 1)}><Icon name="back" size={20} /> Back</button>
            <button class="b-primary" onclick={primary}>
              <Icon name={timer ? 'timer' : 'check'} size={22} stroke={2.3} />
              {primaryLabel}
            </button>
            {#if timer && !rounds}
              <button class="b-soft" onclick={next}>{isLast ? 'Finish' : 'Next'} without timer</button>
            {/if}
            {#if rounds}
              <button class="b-soft" onclick={next}>Skip to next step</button>
            {/if}
          </div>
        {/if}
      </main>

      <aside class="side" class:has-timers={timers.list.length > 0} aria-label="Timers">
        <div class="side-head">
          <h2 class="lbl">Timers</h2>
          {#if timers.list.some((t) => t.fired)}<button class="mini" onclick={() => timers.clearFired()}>Clear done</button>{/if}
        </div>
        {#each timers.list as t (t.id)}
          <div class="tm" class:fired={t.fired}>
            <svg role="img" aria-label="{t.label}: {t.fired ? 'done' : fmtClock(timers.left(t)) + ' left'}" width="64" height="64" viewBox="0 0 64 64">
              <circle cx="32" cy="32" r="26" fill="none" stroke="#2C3035" stroke-width="6" />
              <circle
                cx="32"
                cy="32"
                r="26"
                fill="none"
                stroke={t.fired ? '#FF6B4A' : '#FF8A6E'}
                stroke-width="6"
                stroke-linecap="round"
                stroke-dasharray={C}
                stroke-dashoffset={C - ring(t)}
                transform="rotate(-90 32 32)"
              />
            </svg>
            <div class="tm-text">
              <span class="tm-time">{t.fired ? 'Done' : fmtClock(timers.left(t))}</span>
              <span class="tm-label">{t.label}</span>
              <div class="tm-actions">
                {#if !t.fired}<button class="mini" onclick={() => timers.adjust(t.id, 60)}>+1 min</button>{/if}
                <button class="mini" onclick={() => timers.stop(t.id)}>{t.fired ? 'Dismiss' : 'Cancel'}</button>
              </div>
            </div>
          </div>
        {:else}
          <p class="dim small empty">Timers you start from a step show up here, and keep running if you leave this screen.</p>
        {/each}

        {#if comingUp.length}
          <div class="upcoming">
            <h2 class="lbl up">Coming up, roughly</h2>
            {#each comingUp as c}
              <div class="up-row"><span class="up-time">{c.time}</span><span>{c.text}</span></div>
            {/each}
          </div>
        {/if}
        {#if timers.running.length && !isAndroid}
          <p class="dim small hint">On Windows, keep Mise open (minimised is fine) for timers to ring.</p>
        {/if}
      </aside>
    </div>
  {/if}
</div>

<style>
  :global(body:has(.cook)) {
    background: #111315;
  }
  .cook {
    color-scheme: dark;
    min-height: 100vh;
    background: #111315;
    color: #f1f2f0;
    display: flex;
    flex-direction: column;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 28px;
    border-bottom: 1px solid #23272b;
  }
  .head-left,
  .head-right {
    display: flex;
    align-items: center;
    gap: 16px;
    min-width: 0;
  }
  .exit {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    padding: 0 14px 0 8px;
    border-radius: 10px;
    background: #1a1d20;
    color: #c9ced3;
    font-weight: 600;
  }
  .exit:hover {
    background: #23272b;
  }
  .title {
    font-family: var(--display);
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .badge {
    font-size: 13px;
    color: #c9ced3;
    padding: 3px 10px;
    border-radius: 99px;
    background: #1a1d20;
    font-weight: 700;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: #9aa1a8;
  }
  .end {
    height: 36px;
    padding: 0 14px;
    border-radius: 10px;
    border: 1px solid #2c3035;
    background: transparent;
    color: #c9ced3;
    font-size: 13px;
    font-weight: 600;
  }
  .end:hover {
    background: #1a1d20;
  }
  .bar {
    height: 4px;
    background: #1a1d20;
  }
  .bar div {
    height: 4px;
    background: #ff6b4a;
    transition: width 0.3s ease;
  }
  .cols {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: stretch;
  }
  .rail {
    flex: 1 1 250px;
    max-width: 300px;
    padding: 20px 12px;
    border-right: 1px solid #23272b;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: calc(100vh - 78px);
    overflow-y: auto;
    position: sticky;
    top: 0;
  }
  .rail-step {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 44px;
    padding: 6px 10px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: #c9ced3;
    font-size: 14px;
    text-align: left;
  }
  .rail-step:hover {
    background: #1a1d20;
  }
  .rail-step.active {
    background: #23272b;
    color: #f1f2f0;
    font-weight: 700;
  }
  .rail-step.done {
    color: #7c838a;
  }
  .rail-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 26px;
    height: 26px;
    border-radius: 99px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    font-weight: 700;
    background: #1a1d20;
  }
  .dot.done {
    background: #1f3a2d;
    color: #5fbf8f;
  }
  .stage {
    flex: 999 1 480px;
    min-width: 0;
    padding: 52px 60px;
    display: flex;
    flex-direction: column;
    gap: 28px;
  }
  .eyebrow {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 14px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: #9aa1a8;
    font-weight: 700;
  }
  .sw {
    width: 12px;
    height: 12px;
    border-radius: 4px;
    display: inline-block;
    flex: none;
  }
  .rounds {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .big {
    font-family: var(--display);
    font-size: clamp(56px, 7vw, 88px);
    font-weight: 800;
    letter-spacing: -0.045em;
    line-height: 0.95;
  }
  .of {
    color: #5e656c;
  }
  .round-bars {
    display: flex;
    gap: 8px;
  }
  .round-bars span {
    width: 56px;
    height: 8px;
    border-radius: 99px;
    background: #2c3035;
  }
  .round-bars .past {
    background: #e2b85c;
  }
  .round-bars .now {
    background: #ff6b4a;
  }
  .text {
    margin: 0;
    font-family: var(--display);
    font-size: clamp(28px, 3.2vw, 40px);
    font-weight: 500;
    line-height: 1.18;
    letter-spacing: -0.02em;
    max-width: 860px;
  }
  .chips,
  .step-ings {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .c {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 16px;
    border-radius: 12px;
    background: #1a1d20;
    border: 1px solid #2c3035;
    font-size: 16px;
    font-weight: 600;
  }
  .c.hot {
    color: #ff8a6e;
  }
  .c.green {
    color: #5fbf8f;
  }
  .si {
    padding: 8px 14px;
    border-radius: 12px;
    background: #1a1d20;
    font-size: 16px;
  }
  .buttons {
    margin-top: auto;
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: center;
  }
  .b-primary,
  .b-soft {
    height: 64px;
    padding: 0 26px;
    border-radius: 16px;
    border: 0;
    font-size: 18px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
  }
  .b-primary {
    flex: 1 1 320px;
    background: #ff6b4a;
    color: #16181b;
    font-weight: 700;
  }
  .b-primary:hover {
    background: #ff8466;
  }
  .b-soft {
    background: #23272b;
    color: #f1f2f0;
  }
  .b-soft:hover {
    background: #2c3035;
  }
  .mise {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 18px;
  }
  .mise-col {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 16px;
    border-radius: 18px;
    background: #1a1d20;
  }
  .mise-col h2 {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 18px;
    margin-bottom: 6px;
  }
  .tick {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 7px 6px;
    border-radius: 8px;
    cursor: pointer;
  }
  .tick:hover {
    background: #23272b;
  }
  .tick input {
    width: 18px;
    height: 18px;
    accent-color: #5fbf8f;
    transform: translateY(3px);
    flex: none;
  }
  .tick b {
    min-width: 56px;
  }
  .tick.got {
    color: #7c838a;
    text-decoration: line-through;
  }
  .dim {
    color: #9aa1a8;
  }
  .small {
    font-size: 14px;
  }
  .side {
    flex: 1 1 300px;
    max-width: 380px;
    padding: 24px;
    border-left: 1px solid #23272b;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .lbl {
    margin: 0;
    font-family: var(--body);
    font-size: 13px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: #9aa1a8;
    font-weight: 700;
  }
  .lbl.up {
    margin-top: 18px;
  }
  .mini {
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    border: 0;
    background: #23272b;
    color: #f1f2f0;
    font-size: 13px;
    font-weight: 600;
  }
  .mini:hover {
    background: #2c3035;
  }
  .tm {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px;
    border-radius: 18px;
    background: #1a1d20;
  }
  .tm.fired {
    background: #3a1d16;
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      background: #4a2219;
    }
  }
  .tm-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .tm-time {
    font-family: var(--display);
    font-size: 32px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1.05;
    color: #ff8a6e;
  }
  .tm-label {
    font-size: 14px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tm-actions {
    display: flex;
    gap: 6px;
    margin-top: 6px;
  }
  .up-row {
    display: flex;
    gap: 12px;
    padding: 10px 2px;
    border-bottom: 1px solid #23272b;
    font-size: 14px;
  }
  .up-time {
    font-variant-numeric: tabular-nums;
    font-weight: 700;
    color: #c9ced3;
    min-width: 46px;
  }
  .hint {
    margin-top: 12px;
  }
  .done-screen {
    display: flex;
    flex-direction: column;
    gap: 20px;
    margin: auto 0;
  }
  @media (max-width: 760px) {
    .cook {
      padding-bottom: env(safe-area-inset-bottom);
    }
    header {
      position: sticky;
      top: 0;
      z-index: 5;
      background: #111315;
      flex-wrap: nowrap;
      gap: 10px;
      padding: calc(env(safe-area-inset-top) + 8px) 12px 10px;
    }
    .head-left {
      gap: 10px;
      flex: 1;
    }
    .head-right {
      gap: 8px;
      flex: none;
    }
    .exit {
      width: 44px;
      height: 44px;
      padding: 0;
      justify-content: center;
      flex: none;
    }
    .label-text {
      display: none;
    }
    .title {
      font-size: 18px;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .end {
      height: 40px;
    }
    .rail {
      display: none;
    }
    .cols {
      flex-direction: column;
      flex-wrap: nowrap;
    }
    .stage {
      flex: 1 1 auto;
      padding: 20px 16px 0;
      gap: 20px;
    }
    .text {
      font-size: clamp(28px, 7.5vw, 40px);
    }
    .big {
      font-size: 64px;
    }
    /* Running timers sit right under the header; nothing when there are none */
    .side {
      order: -1;
      max-width: none;
      border-left: 0;
      padding: 12px 16px 0;
      gap: 8px;
      flex: none;
    }
    .side:not(.has-timers),
    .side-head,
    .upcoming,
    .empty,
    .hint {
      display: none;
    }
    .tm {
      padding: 10px 12px;
      gap: 12px;
    }
    .tm svg {
      width: 44px;
      height: 44px;
    }
    .tm-time {
      font-size: 26px;
    }
    .tm-text {
      flex: 1;
      flex-direction: row;
      flex-wrap: wrap;
      align-items: baseline;
      column-gap: 10px;
    }
    .tm-actions {
      margin: 4px 0 0;
      width: 100%;
    }
    .mini {
      height: 36px;
      padding: 0 12px;
    }
    /* The main action stays within thumb reach */
    .buttons {
      position: sticky;
      bottom: 0;
      z-index: 4;
      margin: auto -16px 0;
      padding: 24px 16px calc(12px + env(safe-area-inset-bottom));
      background: linear-gradient(rgba(17, 19, 21, 0), #111315 35%);
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 10px;
    }
    .b-primary {
      grid-column: 1 / -1;
      order: -1;
      height: 64px;
      font-size: 18px;
    }
    .b-soft {
      height: 52px;
      padding: 0 12px;
      font-size: 16px;
    }
    .mise {
      grid-template-columns: minmax(0, 1fr);
      gap: 12px;
    }
    .tick {
      min-height: 52px;
      font-size: 18px;
      align-items: center;
    }
    .tick input {
      width: 26px;
      height: 26px;
      transform: none;
    }
    .c {
      height: 44px;
    }
  }
</style>

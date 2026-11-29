<script lang="ts">
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { pickPhoto as choosePhoto } from '$lib/photo';
  import PhotoDrop from '$lib/PhotoDrop.svelte';
  import { isAndroid } from '$lib/timers.svelte';
  import Icon from '$lib/Icon.svelte';
  import { api, photoUrl } from '$lib/api';
  import { clearDraft, takeDraft } from '$lib/draft';
  import { sectionColor, tone } from '$lib/format';
  import { emptyRecipe, type Recipe } from '$lib/types';
  import { ask } from '@tauri-apps/plugin-dialog';
  import { cook } from '$lib/cook.svelte';

  // The editor works on words: one ingredient per line, one step per box.
  // Quantities, timers and temperatures are read from them when you save.
  type Model = {
    title: string;
    kind: 'food' | 'drink';
    description: string;
    tags: string;
    makes: string;
    private: boolean;
    video: string;
    equipment: string;
    prep: string;
    notes: string;
    components: { name: string; lines: string }[];
    steps: { text: string; section: string; parallel: boolean }[];
  };

  let id = $derived(page.url.searchParams.get('id') ?? '');
  let isDraft = $derived(page.url.searchParams.get('draft') === '1');
  let base = $state<Recipe>(emptyRecipe());
  let model = $state<Model | null>(null);
  let source = $state('');
  let saving = $state(false);
  let error = $state('');

  function toModel(r: Recipe): Model {
    return {
      title: r.title,
      kind: r.kind,
      description: r.description,
      tags: r.tags.join(', '),
      makes: r.makes,
      private: r.private,
      video: r.video?.url ?? '',
      equipment: r.equipment.join('\n'),
      prep: r.prep.join('\n'),
      notes: r.notes,
      components: r.components.map((c) => ({ name: c.name, lines: c.ingredients.map((i) => i.raw || i.item).join('\n') })),
      steps: r.steps.map((s) => ({ text: s.text, section: s.section ?? '', parallel: s.parallel })),
    };
  }

  function lines(s: string) {
    return s.split('\n').map((l) => l.trim()).filter(Boolean);
  }

  function toRecipe(m: Model): Recipe {
    const videoUrl = m.video.trim();
    return {
      ...base,
      title: m.title,
      kind: m.kind,
      description: m.description.trim(),
      tags: m.tags.split(',').map((t) => t.trim()).filter(Boolean),
      makes: m.makes.trim(),
      private: m.private,
      video: videoUrl ? { url: videoUrl, title: base.video?.url === videoUrl ? base.video.title : null } : null,
      equipment: lines(m.equipment),
      prep: lines(m.prep),
      notes: m.notes.trim(),
      components: m.components.map((c) => ({
        name: c.name,
        ingredients: lines(c.lines).map((raw) => ({ raw, qty: null, unit: null, item: raw, note: null })),
      })),
      steps: m.steps.map((s) => ({ text: s.text, section: s.section || null, parallel: s.parallel, timers: [], temperature: null, repeat: null })),
    };
  }

  $effect(() => {
    const current = id;
    const draft = isDraft ? takeDraft() : null;
    if (draft) {
      base = draft.recipe;
      source = draft.source;
      model = toModel(draft.recipe);
    } else if (current) {
      api.get(current).then((r) => {
        if (r && current === id) {
          base = r;
          model = toModel(r);
        }
      });
    } else {
      base = emptyRecipe();
      model = toModel(base);
    }
  });

  let names = $derived(model ? model.components.map((c) => c.name.trim()).filter(Boolean) : []);
  let unnamed = $derived(
    model && model.components.length > 1 ? model.components.filter((c) => /^ingredients( \d+)?$/i.test(c.name.trim()) || !c.name.trim()) : [],
  );
  let photo = $derived(photoUrl(base.photo));
  let sourceLabel = $derived(base.source.startsWith('http') ? 'From the website' : 'What you pasted');

  async function remove() {
    if (!base.id) return;
    const yes = await ask(`Delete "${base.title}"? You can't undo this yet.`, { title: 'Delete recipe', kind: 'warning', okLabel: 'Delete', cancelLabel: 'Keep it' });
    if (!yes) return;
    await api.remove(base.id);
    if (cook.session?.recipeId === base.id) cook.end();
    clearDraft();
    goto('/', { replaceState: true });
  }

  async function save() {
    if (!model) return;
    if (!model.title.trim()) {
      error = 'Give it a title first.';
      return;
    }
    saving = true;
    error = '';
    try {
      const saved = await api.save(toRecipe(model));
      clearDraft();
      goto(`/recipe?id=${saved.id}`, { replaceState: true });
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  async function pickPhoto() {
    try {
      const name = await choosePhoto();
      if (name) base.photo = name;
    } catch (e) {
      error = String(e);
    }
  }

  function move<T>(list: T[], i: number, d: number) {
    const j = i + d;
    if (j < 0 || j >= list.length) return;
    [list[i], list[j]] = [list[j], list[i]];
  }

  function rows(text: string, min = 2) {
    return Math.max(min, Math.ceil(text.length / 70) + text.split('\n').length - 1);
  }
</script>

<PhotoDrop onphoto={(name) => ((base.photo = name), (error = ""))} onerror={(m) => (error = m)} />

{#if model}
  <div class="wrap">
    <div class="head">
      <div class="head-left">
        <a class="back" href={base.id ? `/recipe?id=${base.id}` : '/add'} aria-label="Cancel"><Icon name="back" /></a>
        <h1>{base.id ? 'Edit recipe' : isDraft ? 'Check and save' : 'New recipe'}</h1>
      </div>
      <div class="head-right">
        {#if error}<span class="error" role="alert">{error}</span>{/if}
        <a class="btn" href={base.id ? `/recipe?id=${base.id}` : '/'}>Cancel</a>
        <button class="btn btn-dark" onclick={save} disabled={saving}><Icon name="check" size={18} stroke={2.3} />{saving ? 'Saving…' : 'Save'}</button>
      </div>
    </div>

    <div class="cols">
      {#if source}
        <aside class="source" aria-label={sourceLabel}>
          <h2 class="section-label">{sourceLabel}</h2>
          <pre>{source}</pre>
        </aside>
      {/if}

      <div class="form">
        {#if isDraft && unnamed.length}
          <div class="check">
            <Icon name="warn" size={20} />
            <div>
              <b>{unnamed.length === 1 ? 'One ingredient group needs a name' : `${unnamed.length} ingredient groups need names`}.</b>
              <span class="muted"> Name it after what it makes ("Garlic butter"), so steps can point to it.</span>
            </div>
          </div>
        {/if}

        <section class="card basics">
          <label class="field title-field">
            <span>Title</span>
            <input class="input title" bind:value={model.title} placeholder="Garlic focaccia" />
          </label>
          <div class="grid2">
            <div class="field">
              <span>Kind</span>
              <div class="seg" role="group" aria-label="Kind">
                <button aria-pressed={model.kind === 'food'} onclick={() => (model!.kind = 'food')}>Food</button>
                <button aria-pressed={model.kind === 'drink'} onclick={() => (model!.kind = 'drink')}>Drink</button>
              </div>
            </div>
            <label class="field"><span>Makes</span><input class="input" bind:value={model.makes} placeholder="1 tray, 4 serves, 1 drink" /></label>
            <label class="field"><span>Tags, separated by commas</span><input class="input" bind:value={model.tags} placeholder="bread, baking" /></label>
            <label class="field"><span>YouTube link</span><input class="input" bind:value={model.video} placeholder="https://www.youtube.com/watch?v=…" /></label>
          </div>
          <label class="opt private">
            <input type="checkbox" bind:checked={model.private} />
            <span><b>Only me.</b> <span class="muted">Keep this recipe private instead of sharing it with the household.</span></span>
          </label>
          <label class="field"><span>Short description</span><textarea class="input" rows="2" bind:value={model.description}></textarea></label>
          <div class="photo-row">
            <div class="thumb" style="background: {tone(model.title)[0]}">{#if photo}<img src={photo} alt="" />{/if}</div>
            <button class="btn" onclick={pickPhoto}><Icon name="image" size={18} />{photo ? 'Change photo' : 'Add a photo'}</button>
            {#if !isAndroid}<span class="muted small">or drop or paste a picture</span>{/if}
          </div>
        </section>

        <section class="card">
          <h2>Before you start</h2>
          <div class="grid2">
            <label class="field"><span>Tools, one per line</span><textarea class="input" rows={Math.max(3, lines(model.equipment).length + 1)} bind:value={model.equipment}></textarea></label>
            <label class="field"><span>Prep, one per line</span><textarea class="input" rows={Math.max(3, lines(model.prep).length + 1)} bind:value={model.prep}></textarea></label>
          </div>
        </section>

        <section class="card">
          <div class="card-head">
            <h2>Ingredients</h2>
            <span class="muted small">One per line, as you'd write it: "500 g water", "2 bulbs garlic (20–25 cloves)".</span>
          </div>
          <div class="comps">
            {#each model.components as c, i}
              <div class="comp" class:needs={unnamed.includes(c)}>
                <div class="comp-head">
                  <span class="sw" style="background: {sectionColor(names, c.name)}"></span>
                  <input class="name" bind:value={c.name} aria-label="Group name" placeholder="Group name, e.g. Dough" />
                  <button class="icon-btn" aria-label="Move group up" onclick={() => move(model!.components, i, -1)}><Icon name="up" size={16} /></button>
                  <button class="icon-btn" aria-label="Delete group {c.name}" onclick={() => model!.components.splice(i, 1)}><Icon name="trash" size={16} /></button>
                </div>
                <textarea class="lines" rows={Math.max(3, lines(c.lines).length + 1)} bind:value={c.lines} aria-label="Ingredients for {c.name}"></textarea>
              </div>
            {/each}
          </div>
          <button class="btn add" onclick={() => model!.components.push({ name: '', lines: '' })}><Icon name="plus" size={18} /> Add an ingredient group</button>
        </section>

        <section class="card">
          <div class="card-head">
            <h2>Method</h2>
            <span class="muted small">Write times and temperatures in the text ("rest 30 minutes", "bake at 230 °C"): Mise turns them into timers.</span>
          </div>
          <div class="steps">
            {#each model.steps as st, i}
              <div class="step">
                <span class="num">{i + 1}</span>
                <div class="step-main">
                  <textarea class="input" rows={rows(st.text)} bind:value={st.text} aria-label="Step {i + 1}"></textarea>
                  <div class="step-opts">
                    <label class="opt">
                      <span class="sw" style="background: {sectionColor(names, st.section)}"></span>
                      <select bind:value={st.section} aria-label="Part of">
                        <option value="">No group</option>
                        {#each names as n}<option value={n}>{n}</option>{/each}
                        {#if st.section && !names.includes(st.section)}<option value={st.section}>{st.section}</option>{/if}
                      </select>
                    </label>
                    <label class="opt"><input type="checkbox" bind:checked={st.parallel} /> Runs alongside other steps</label>
                  </div>
                </div>
                <div class="step-tools">
                  <button class="icon-btn" aria-label="Move step {i + 1} up" onclick={() => move(model!.steps, i, -1)}><Icon name="up" size={16} /></button>
                  <button class="icon-btn" aria-label="Move step {i + 1} down" onclick={() => move(model!.steps, i, 1)}><Icon name="down" size={16} /></button>
                  <button class="icon-btn" aria-label="Delete step {i + 1}" onclick={() => model!.steps.splice(i, 1)}><Icon name="trash" size={16} /></button>
                </div>
              </div>
            {/each}
          </div>
          <button class="btn add" onclick={() => model!.steps.push({ text: '', section: model!.steps.at(-1)?.section ?? '', parallel: false })}>
            <Icon name="plus" size={18} /> Add a step
          </button>
        </section>

        <section class="card">
          <label class="field"><span>Notes</span><textarea class="input" rows="3" bind:value={model.notes} placeholder="What worked, what to change next time"></textarea></label>
        </section>

        <div class="footer">
          {#if base.id}
            <button class="btn danger" onclick={remove}><Icon name="trash" size={18} /> Delete recipe</button>
          {/if}
          <button class="btn btn-dark big" onclick={save} disabled={saving}><Icon name="check" size={18} stroke={2.3} />{saving ? 'Saving…' : 'Save recipe'}</button>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .wrap {
    padding: 24px 40px 48px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    max-width: 1400px;
    margin: 0 auto;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--surface);
    padding: 6px 0;
  }
  .head-left,
  .head-right {
    display: flex;
    align-items: center;
    gap: 12px;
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
    font-size: 32px;
    font-weight: 700;
  }
  .error {
    color: var(--accent-text);
    font-weight: 600;
    font-size: 14px;
  }
  .cols {
    display: flex;
    flex-wrap: wrap;
    gap: 28px;
    align-items: flex-start;
  }
  .source {
    flex: 1 1 340px;
    max-width: 460px;
    position: sticky;
    top: 70px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .source pre {
    margin: 0;
    max-height: calc(100vh - 160px);
    overflow: auto;
    padding: 18px 20px;
    border-radius: 18px;
    background: var(--soft);
    border: 1px solid var(--line);
    font: 14px/1.6 var(--body);
    white-space: pre-wrap;
    color: var(--ink-2);
  }
  .form {
    flex: 999 1 560px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .check {
    display: flex;
    gap: 12px;
    padding: 14px 18px;
    border-radius: 16px;
    background: #fff6e6;
    border: 1px solid #f0d9a8;
    color: #6b4a00;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 22px 24px;
    border-radius: 20px;
    border: 1px solid var(--line);
  }
  .card h2 {
    font-size: 22px;
    font-weight: 700;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px 14px;
  }
  .small {
    font-size: 13px;
  }
  .title {
    height: 56px;
    font-family: var(--display);
    font-size: 26px;
    font-weight: 700;
  }
  .grid2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }
  .photo-row {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .thumb {
    width: 96px;
    height: 72px;
    border-radius: 12px;
    overflow: hidden;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .comps {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 14px;
  }
  .comp {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: 16px;
    overflow: hidden;
  }
  .comp.needs {
    border: 1.5px dashed #e0b04a;
  }
  .comp-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 8px 8px 14px;
    background: var(--soft);
  }
  .name {
    flex: 1;
    min-width: 0;
    height: 34px;
    border: 0;
    background: transparent;
    font-weight: 700;
    outline: 0;
    border-radius: 8px;
    padding: 0 6px;
  }
  .name:focus {
    background: var(--surface);
  }
  .lines {
    border: 0;
    outline: 0;
    padding: 12px 14px;
    resize: vertical;
    line-height: 1.7;
  }
  .sw {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .add {
    align-self: flex-start;
    border-style: dashed;
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .step {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .num {
    flex: none;
    width: 32px;
    height: 32px;
    margin-top: 6px;
    border-radius: 99px;
    background: var(--ground);
    font-weight: 700;
    font-size: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .step-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .step-opts {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .opt {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .opt select {
    height: 30px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface);
    padding: 0 8px;
  }
  .opt input {
    accent-color: var(--green);
  }
  .step-tools {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--muted);
  }
  .footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
  }
  .danger {
    margin-right: auto;
    color: var(--accent-text);
    border-color: #e7b9ac;
  }
  .big {
    height: 52px;
    padding: 0 26px;
  }
  @media (max-width: 760px) {
    .wrap {
      padding: 16px;
    }
    .grid2 {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>

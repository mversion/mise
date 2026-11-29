import type { Recipe, RecipeStep } from './types';

export type StepGroup = { section: string | null; parallel: boolean; steps: { n: number; step: RecipeStep }[] };

/** Consecutive steps with the same section, numbered from 1. */
export function groupSteps(r: Recipe): StepGroup[] {
  const out: StepGroup[] = [];
  r.steps.forEach((step, i) => {
    const last = out[out.length - 1];
    if (last && last.section === step.section) {
      last.steps.push({ n: i + 1, step });
      last.parallel = last.parallel || step.parallel;
    } else {
      out.push({ section: step.section, parallel: step.parallel, steps: [{ n: i + 1, step }] });
    }
  });
  return out;
}

export function componentNames(r: Recipe): string[] {
  return r.components.map((c) => c.name);
}

/** Hottest oven temperature in the recipe, for the headline numbers. */
export function ovenTemp(r: Recipe): string {
  const temps = r.steps.map((s) => s.temperature).filter((t) => t != null);
  if (!temps.length) return '';
  const t = temps.reduce((a, b) => (b!.value > a!.value ? b : a))!;
  return `${Math.round(t.value)} °${t.unit}`;
}

export function totalSeconds(r: Recipe): number {
  return r.steps
    .filter((s) => !s.parallel)
    .reduce((sum, s) => {
      const t = Math.max(0, ...s.timers.map((t) => t.max_seconds ?? t.min_seconds));
      const times = s.repeat ? (s.repeat.max ?? s.repeat.min) : 1;
      return sum + t * Math.max(1, times);
    }, 0);
}

export function youtubeId(url: string | null | undefined): string | null {
  if (!url) return null;
  const m = url.match(/(?:v=|youtu\.be\/|shorts\/|embed\/|live\/)([A-Za-z0-9_-]{11})/);
  return m?.[1] ?? null;
}

/** Name for a timer started from a step: "Dough · Cover and rest". */
export function timerLabel(step: RecipeStep, fallback = 'Timer'): string {
  const base = step.timers[0]?.label || step.text.slice(0, 40) || fallback;
  return step.section ? `${step.section} · ${base}` : base;
}

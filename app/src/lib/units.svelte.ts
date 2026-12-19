// Showing quantities in another measure: "As written", metric (g, ml) or US
// (cups, spoons, oz). Exact where the units allow it (oz to g, cups to ml);
// cups to grams and back only for ingredients with a known weight per cup,
// and those are marked as approximate. An amount the recipe itself gives in
// the other measure ("¾ cup (180 ml)") always wins over a conversion.

import type { Ingredient, Quantity } from './types';

export type Units = 'written' | 'metric' | 'us';

const KEY = 'mise-units';

class Prefs {
  units = $state<Units>(load());
  set(u: Units) {
    this.units = u;
    try {
      localStorage.setItem(KEY, u);
    } catch {
      /* not persisted */
    }
  }
}

function load(): Units {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'metric' || v === 'us' ? v : 'written';
  } catch {
    return 'written';
  }
}

export const prefs = new Prefs();

const ML: Record<string, number> = { tsp: 4.929, tbsp: 14.787, cup: 236.59, 'fl oz': 29.574, ml: 1, cl: 10, l: 1000 };
const G: Record<string, number> = { mg: 0.001, g: 1, kg: 1000, oz: 28.35, lb: 453.59 };
const METRIC = ['g', 'kg', 'mg', 'ml', 'cl', 'l'];

/** Grams per millilitre for common baking and cooking ingredients; first match wins. */
const DENSITY: [RegExp, number][] = [
  [/\b(icing|powdered|confectioners'?) sugar/i, 0.507],
  [/\bbrown sugar/i, 0.93],
  [/\bsugar\b/i, 0.845],
  [/\bcocoa\b/i, 0.36],
  [/\b(almond (meal|flour)|ground almonds)\b/i, 0.41],
  [/\bflour\b/i, 0.507],
  [/\bbutter\b/i, 0.96],
  [/\b(honey|golden syrup)\b/i, 1.42],
  [/\bmaple syrup\b/i, 1.32],
  [/\b(yogh?urt|sour cream|cr[eè]me fra[iî]che)\b/i, 1.04],
  [/\b(milk|buttermilk)\b/i, 1.03],
  [/\bcream\b/i, 1.0],
  [/\b(water|stock|broth|juice)\b/i, 1.0],
  [/\boil\b/i, 0.92],
  [/\brolled oats|\boats\b/i, 0.38],
  [/\brice\b/i, 0.78],
  [/\bchocolate chips\b/i, 0.72],
];

function density(item: string): number | null {
  for (const [re, d] of DENSITY) if (re.test(item)) return d;
  return null;
}

export type Shown = { qty: Quantity; unit: string; approx: boolean };

function map(q: Quantity, f: (v: number) => number): Quantity {
  return { min: f(q.min), max: q.max != null ? f(q.max) : null };
}

function roundMetric(v: number): number {
  if (v >= 100) return Math.round(v / 5) * 5;
  if (v >= 10) return Math.round(v);
  return Math.round(v * 2) / 2;
}

/** Cups to the nearest quarter or third, the measures people own. */
function roundCup(c: number): number {
  const whole = Math.floor(c);
  const steps = [0, 1 / 4, 1 / 3, 1 / 2, 2 / 3, 3 / 4, 1];
  const rest = steps.reduce((best, f) => (Math.abs(f - (c - whole)) < Math.abs(best - (c - whole)) ? f : best));
  return whole + rest;
}

/** Millilitres as cups, tablespoons or teaspoons, whichever reads naturally. */
function usVolume(q: Quantity): { qty: Quantity; unit: string } {
  const v = q.max ?? q.min;
  if (v >= 59) return { qty: map(q, (x) => roundCup(x / ML.cup)), unit: 'cup' };
  if (v >= 14) return { qty: map(q, (x) => Math.round((x / ML.tbsp) * 2) / 2), unit: 'tbsp' };
  return { qty: map(q, (x) => Math.round((x / ML.tsp) * 4) / 4), unit: 'tsp' };
}

/** Grams as ounces, or pounds from a pound up. */
function usWeight(q: Quantity): { qty: Quantity; unit: string } {
  const v = q.max ?? q.min;
  if (v >= G.lb) return { qty: map(q, (x) => Math.round((x / G.lb) * 4) / 4), unit: 'lb' };
  return { qty: map(q, (x) => Math.round((x / G.oz) * 4) / 4), unit: 'oz' };
}

/**
 * The quantity to show for `units`, already scaled. Null means show it as
 * written (no quantity, a unit that isn't a measure, or nothing to convert).
 */
export function convert(i: Ingredient, units: Units, scale = 1): Shown | null {
  if (units === 'written' || !i.qty || !i.unit) return null;
  const unit = i.unit;
  if (!(unit in ML) && !(unit in G)) return null;
  const qty = map(i.qty, (x) => x * scale);
  const alt = i.alt && i.alt.unit ? { qty: map(i.alt.qty, (x) => x * scale), unit: i.alt.unit } : null;
  const d = density(i.item);

  if (units === 'metric') {
    if (METRIC.includes(unit)) return null;
    if (alt && METRIC.includes(alt.unit)) return { ...alt, approx: false };
    if (unit in G) return { qty: map(qty, (x) => roundMetric(x * G[unit])), unit: 'g', approx: false };
    // Spoons stay spoons: metric recipes measure them the same way.
    if (unit === 'tsp' || unit === 'tbsp') return null;
    const ml = map(qty, (x) => x * ML[unit]);
    if (d != null) return { qty: map(ml, (x) => roundMetric(x * d)), unit: 'g', approx: true };
    return { qty: map(ml, roundMetric), unit: 'ml', approx: false };
  }

  // US
  if (!METRIC.includes(unit)) return null;
  if (alt && !METRIC.includes(alt.unit)) return { ...alt, approx: false };
  if (unit in ML) return { ...usVolume(map(qty, (x) => x * ML[unit])), approx: false };
  const g = map(qty, (x) => x * G[unit]);
  if (d != null) return { ...usVolume(map(g, (x) => x / d)), approx: true };
  return { ...usWeight(g), approx: false };
}

/** Does switching units change anything in this list? */
export function convertible(list: Ingredient[]): boolean {
  return list.some((i) => convert(i, 'metric') || convert(i, 'us'));
}

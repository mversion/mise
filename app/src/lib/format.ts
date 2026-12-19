import type { Ingredient, Quantity, RecipeStep, Timer } from './types';
import { convert, type Units } from './units.svelte';

const FRACTIONS: [number, string][] = [
  [1 / 8, '⅛'],
  [1 / 4, '¼'],
  [1 / 3, '⅓'],
  [1 / 2, '½'],
  [2 / 3, '⅔'],
  [3 / 4, '¾'],
];

function num(v: number, unit: string | null): string {
  // Metric weights and volumes: whole numbers, rounded sensibly when scaled.
  if (unit && ['g', 'ml', 'kg', 'l', 'cl', 'mg'].includes(unit)) {
    if (v >= 100) return String(Math.round(v / 5) * 5);
    return String(Math.round(v * 10) / 10);
  }
  const whole = Math.floor(v + 1e-6);
  const rest = v - whole;
  if (rest < 0.04) return String(whole);
  if (rest > 0.96) return String(whole + 1);
  const [, glyph] = FRACTIONS.reduce((best, f) => (Math.abs(f[0] - rest) < Math.abs(best[0] - rest) ? f : best));
  return (whole ? String(whole) : '') + glyph;
}

export function fmtQty(q: Quantity | null, unit: string | null, scale = 1): string {
  if (!q) return '';
  const a = num(q.min * scale, unit);
  const b = q.max != null ? '–' + num(q.max * scale, unit) : '';
  const top = (q.max ?? q.min) * scale;
  const shown = unit === 'cup' && top > 1.04 ? 'cups' : unit;
  return a + b + (shown ? ' ' + shown : '');
}

/**
 * One ingredient for display, scaled and in the chosen units. As written, an
 * amount the recipe also gives in the other measure leads the note
 * ("bread flour, 300 g, plus more for dusting").
 */
export function ingredientLine(i: Ingredient, scale = 1, units: Units = 'written') {
  const shown = convert(i, units, scale);
  const notes: string[] = [];
  if (!shown && i.alt?.unit && units === 'written') notes.push(fmtQty(i.alt.qty, i.alt.unit, scale));
  if (i.note) notes.push(i.note);
  const qty = shown ? (shown.approx ? '≈ ' : '') + fmtQty(shown.qty, shown.unit) : fmtQty(i.qty, i.unit, scale);
  return { qty, item: i.item, note: notes.length ? ', ' + notes.join(', ') : '', approx: !!shown?.approx };
}

export function fmtClock(totalS: number): string {
  const s = Math.max(0, Math.round(totalS));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (h) return `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
  return `${m}:${String(sec).padStart(2, '0')}`;
}

/** 30 min, 1 h, 1 h 20, 45 s */
export function fmtShort(totalS: number): string {
  if (!totalS) return '';
  if (totalS < 60) return `${totalS} s`;
  const h = Math.floor(totalS / 3600);
  const m = Math.round((totalS % 3600) / 60);
  if (!h) return `${m} min`;
  return m ? `${h} h ${m}` : `${h} h`;
}

export function fmtTimer(t: Timer): string {
  if (t.max_seconds && t.max_seconds !== t.min_seconds) {
    const both = t.min_seconds < 3600 && t.max_seconds < 3600;
    return both ? `${Math.round(t.min_seconds / 60)}–${Math.round(t.max_seconds / 60)} min` : `${fmtShort(t.min_seconds)}–${fmtShort(t.max_seconds)}`;
  }
  return fmtShort(t.min_seconds);
}

export function fmtRepeat(step: RecipeStep): string {
  const r = step.repeat;
  if (!r) return '';
  return r.max ? `${r.min}–${r.max} rounds` : `${r.min} rounds`;
}

export function fmtTemp(step: RecipeStep): string {
  const t = step.temperature;
  return t ? `${Math.round(t.value)} °${t.unit}` : '';
}

/** Component colours, in order. Readable as fills behind dark or light text. */
const SECTION_COLORS = ['#E2B85C', '#7FB24A', '#C9401F', '#4B7BB5', '#9A6BB8', '#3E9C8F'];

export function sectionColor(names: string[], name: string | null | undefined): string {
  if (!name) return '#8C939A';
  const i = names.findIndex((n) => n.toLowerCase() === name.toLowerCase());
  return i < 0 ? '#8C939A' : SECTION_COLORS[i % SECTION_COLORS.length];
}

/** Placeholder tones for recipes without a photo: [background, ink]. */
const TONES: [string, string][] = [
  ['#EFD9A7', '#7A5A16'],
  ['#DCEBC4', '#41622A'],
  ['#F2C4AE', '#8A3A1C'],
  ['#EFB7AE', '#86281C'],
  ['#D9C6B2', '#5E4230'],
  ['#F4E7A8', '#6E6012'],
  ['#CFE0EA', '#2E5266'],
  ['#D8CBBE', '#4D3A2A'],
];

export function tone(seed: string): [string, string] {
  let h = 0;
  for (const c of seed) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return TONES[h % TONES.length];
}

export function timeAgo(ms: number): string {
  const d = (Date.now() - ms) / 1000;
  if (d < 60) return 'just now';
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  const days = Math.round(d / 86400);
  return days === 1 ? 'yesterday' : `${days} days ago`;
}

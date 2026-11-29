// Mirrors mise_core::ParsedRecipe (serde output).
export type Quantity = { min: number; max: number | null };
export type Ingredient = { raw: string; qty: Quantity | null; unit: string | null; item: string; note: string | null };
export type Timer = { label: string; min_seconds: number; max_seconds: number | null };
export type Temperature = { value: number; unit: string };
export type Repeat = { min: number; max: number | null };
export type Step = { text: string; section: string | null; timers: Timer[]; temperature: Temperature | null; repeat: Repeat | null };
export type Component = { name: string; named: boolean; ingredients: Ingredient[] };
export type Link = { url: string; title: string | null };
export type ParsedRecipe = {
  title: string | null;
  components: Component[];
  steps: Step[];
  equipment: string[];
  prep: string[];
  links: Link[];
};

const FRACTIONS: Record<string, string> = { '0.125': '⅛', '0.25': '¼', '0.333': '⅓', '0.5': '½', '0.667': '⅔', '0.75': '¾' };

function num(n: number): string {
  const whole = Math.floor(n);
  const frac = Math.round((n - whole) * 1000) / 1000;
  const f = FRACTIONS[String(frac)];
  if (f) return whole ? `${whole}${f}` : f;
  return String(Math.round(n * 100) / 100);
}

export function fmtQty(i: Ingredient): string {
  if (!i.qty) return '';
  const q = i.qty.max != null ? `${num(i.qty.min)}–${num(i.qty.max)}` : num(i.qty.min);
  return i.unit ? `${q} ${i.unit}` : q;
}

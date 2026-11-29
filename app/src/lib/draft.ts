import type { Recipe } from './types';

/** A structured-but-unsaved recipe handed from the Add screen to the editor. */
export type Draft = { recipe: Recipe; source: string };

const KEY = 'mise-draft';

export function saveDraft(d: Draft) {
  try {
    sessionStorage.setItem(KEY, JSON.stringify(d));
  } catch {
    /* too big or unavailable: editor falls back to blank */
  }
}

export function takeDraft(): Draft | null {
  try {
    const d = JSON.parse(sessionStorage.getItem(KEY) ?? 'null');
    return d;
  } catch {
    return null;
  }
}

export function clearDraft() {
  try {
    sessionStorage.removeItem(KEY);
  } catch {
    /* nothing to clear */
  }
}

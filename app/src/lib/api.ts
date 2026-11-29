import { invoke, convertFileSrc } from '@tauri-apps/api/core';
import type { Recipe, RecipeSummary, SearchQuery } from './types';

export const api = {
  list: (query: SearchQuery) => invoke<RecipeSummary[]>('list_recipes', { query }),
  get: (id: string) => invoke<Recipe | null>('get_recipe', { id }),
  parse: (text: string) => invoke<Recipe>('parse_pasted', { text }),
  importUrl: (url: string) => invoke<{ recipe: Recipe; text: string }>('import_url', { url }),
  save: (recipe: Recipe) => invoke<Recipe>('save_recipe', { recipe }),
  remove: (id: string) => invoke<void>('delete_recipe', { id }),
  favourite: (id: string, favourite: boolean) => invoke<void>('set_favourite', { id, favourite }),
  importPhoto: (path: string) => invoke<string>('import_photo', { path }),
};

let mediaDir: string | null = null;
let mediaDirPromise: Promise<string> | null = null;

/** Kept for callers that wait on it before rendering. */
export function loadMediaDir(): Promise<string> {
  mediaDirPromise ??= invoke<string>('media_dir').then((d) => (mediaDir = d));
  return mediaDirPromise;
}

/** Photos are served by the app's own `photo` protocol (see lib.rs). */
export function photoUrl(name: string | null | undefined): string | null {
  if (!name) return null;
  return convertFileSrc(name, 'photo');
}

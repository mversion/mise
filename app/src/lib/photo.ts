import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { api } from './api';
import { isAndroid } from './timers.svelte';

const EXTS = ['jpg', 'jpeg', 'png', 'webp', 'gif', 'avif'];
/** Longest side of a photo taken from the phone; plenty for a recipe header. */
const MAX_SIDE = 2000;

/** Let the person pick a picture; returns its file name in the media folder, or null if cancelled. */
export async function pickPhoto(): Promise<string | null> {
  if (!isAndroid) {
    const file = await open({ multiple: false, filters: [{ name: 'Pictures', extensions: EXTS }] });
    return typeof file === 'string' ? api.importPhoto(file) : null;
  }
  // Android's picker hands back content links, not paths, and its WebView can
  // only send JSON to the app: read the picture here, shrink it, send base64.
  const file = await new Promise<File | null>((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = 'image/*';
    input.onchange = () => resolve(input.files?.[0] ?? null);
    input.oncancel = () => resolve(null);
    input.click();
  });
  if (!file) return null;
  const { blob, ext } = await shrink(file);
  return invoke<string>('import_photo_data', { ext, data: await toBase64(blob) });
}

/** Scale big phone photos down to MAX_SIDE and re-encode as JPEG. */
async function shrink(file: File): Promise<{ blob: Blob; ext: string }> {
  try {
    const bitmap = await createImageBitmap(file, { imageOrientation: 'from-image' });
    const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(bitmap.width * scale);
    canvas.height = Math.round(bitmap.height * scale);
    canvas.getContext('2d')!.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    bitmap.close();
    const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, 'image/jpeg', 0.85));
    if (blob) return { blob, ext: 'jpg' };
  } catch {
    /* fall back to the original file */
  }
  const ext = (file.name.split('.').pop() ?? '').toLowerCase() || file.type.split('/')[1] || 'jpg';
  return { blob: file, ext };
}

function toBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(',', 2)[1] ?? '');
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

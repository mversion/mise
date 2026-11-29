// Convert pasted HTML (OneNote, Word, web pages) into plain lines the Rust
// parser understands. Paragraphs become lines, empty paragraphs become blank
// lines (which separate blocks), links keep their URL, tables are skipped.

export type PasteResult = { text: string; images: number; tables: number; fromHtml: boolean };

const LINE_TAGS = new Set(['P', 'LI', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'PRE', 'BLOCKQUOTE', 'DT', 'DD']);
const WRAP_TAGS = new Set(['DIV', 'SECTION', 'ARTICLE', 'UL', 'OL', 'DL', 'BODY', 'MAIN', 'HEADER', 'FOOTER']);

export function htmlToText(html: string): PasteResult {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const out: string[] = [];
  let line = '';
  let images = 0;
  let tables = 0;

  const flush = (always: boolean) => {
    const t = line.replace(/\s+/g, ' ').trim();
    if (t || always) out.push(t);
    line = '';
  };

  const walk = (node: Node) => {
    if (node.nodeType === Node.TEXT_NODE) {
      line += node.textContent ?? '';
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    const el = node as HTMLElement;
    const tag = el.tagName;
    if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'HEAD' || tag === 'TITLE') return;
    if (tag === 'IMG') {
      images++;
      return;
    }
    if (tag === 'TABLE') {
      tables++;
      flush(false);
      return;
    }
    if (tag === 'BR') {
      flush(true);
      return;
    }
    if (tag === 'A') {
      const href = el.getAttribute('href') ?? '';
      const text = (el.textContent ?? '').trim();
      line += text;
      if (/^https?:\/\//.test(href) && !text.includes(href)) line += ` ${href} `;
      return;
    }
    const isLine = LINE_TAGS.has(tag);
    const isWrap = WRAP_TAGS.has(tag);
    if (isLine || isWrap) flush(false);
    el.childNodes.forEach(walk);
    if (isLine) flush(true);
    else if (isWrap) flush(false);
  };

  doc.body.childNodes.forEach(walk);
  flush(false);

  // collapse runs of blank lines
  const lines: string[] = [];
  for (const l of out) {
    if (l === '' && (lines.length === 0 || lines[lines.length - 1] === '')) continue;
    lines.push(l);
  }
  return { text: lines.join('\n').trim(), images, tables, fromHtml: true };
}

export function readClipboard(e: ClipboardEvent): PasteResult | null {
  const dt = e.clipboardData;
  if (!dt) return null;
  const html = dt.getData('text/html');
  if (html) return htmlToText(html);
  const text = dt.getData('text/plain');
  return text ? { text, images: 0, tables: 0, fromHtml: false } : null;
}

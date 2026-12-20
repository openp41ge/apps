// A PDF card's page: see pdf.html.
import { ask } from './ask.js';
import { createCompare } from './compare.js';
import { createDocBar } from './doc-bar.js';
import { blocksOf, breaksOf, passageAt } from './passages.js';
import { SUGGESTION } from './suggest-icons.js';
import { getDocument, renderTextLayer } from './reader/read/viewer.js';

const { invoke } = window.__TAURI__.core;
const { emit, emitTo, listen } = window.__TAURI__.event;
const VIEW = window.__TAURI__.webview.getCurrentWebview().label;
const params = new URLSearchParams(location.search);
const DOC = params.get('doc');
const $ = (id) => document.getElementById(id);
const holder = $('pages');
const PAD = 16, GAP = 12;
document.title = params.get('name') || 'PDF';
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const say = (text) => holder.replaceChildren(el('div', 'say', text));
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

// Fonts a PDF names without embedding them, from our bundled stand-ins.
const fontFiles = new Map();
const fonts = (file) => {
  if (!fontFiles.has(file)) fontFiles.set(file, fetch(`reader/fonts/${file}`).then((r) => (r.ok ? r.arrayBuffer() : null)).catch(() => null));
  return fontFiles.get(file);
};

// What's remembered on this Mac: how pages are laid out, for every document; and for each document
// its zoom and the place it was read to (those last open, up to 100).
const kept = (key, usual) => { try { return JSON.parse(localStorage.getItem(key)) ?? usual; } catch { return usual; } };
const keep = (key, value) => { try { localStorage.setItem(key, JSON.stringify(value)); } catch {} };
const place = kept('pdf-places', {})[DOC];
let placing = 0;
function keepPlace() {
  clearTimeout(placing);
  placing = setTimeout(() => {
    const top = pages.length && spotAt(holder.getBoundingClientRect().top + PAD);
    if (!top) return;
    const all = { ...kept('pdf-places', {}), [DOC]: { zoom, page: top.p.n, within: top.fy, at: Date.now() } };
    keep('pdf-places', Object.fromEntries(Object.entries(all).sort((a, b) => b[1].at - a[1].at).slice(0, 100)));
  }, 400);
}

// Each page: { n, page (the reader's), w, h (its size at scale 1), el, scale (as laid out), canvas,
// drawnAt (the scale its canvas was drawn at), content (a promise of its text), model (its text laid
// over it: { text, spans }), marks }.
let pages = [];
// What the document's known by to its threads, whichever card it's opened in: its bytes' SHA-256.
let print = null;
const printOf = async (data) => [...new Uint8Array(await crypto.subtle.digest('SHA-256', data))].map((b) => b.toString(16).padStart(2, '0')).join('');

async function open() {
  if (params.get('problem')) return say(`“${document.title}” can’t be shown. ${params.get('problem')}`);
  let doc;
  try {
    const data = new Uint8Array(await invoke('doc_bytes', { id: DOC }));
    print = await printOf(data);
    doc = await getDocument({ data, fonts }).promise;
  } catch (error) {
    return say(`This document can’t be opened: ${error?.message ?? error}`);
  }
  const all = [];
  for (let n = 1; n <= doc.numPages; n++) {
    const page = await doc.getPage(n);
    const { width: w, height: h } = page.getViewport({ scale: 1 });
    const node = el('div', 'page');
    node.dataset.page = n;
    all.push({ n, page, w, h, el: node, canvas: null, drawnAt: 0, content: null, model: null, marks: null });
  }
  holder.replaceChildren(...all.map((p) => p.el));
  pages = all;
  if (place?.zoom) zoom = clamp(place.zoom, ZOOMS[0], ZOOMS.at(-1));
  arrange();
  fit();
  const at = pages[(place?.page ?? 0) - 1];
  if (at) holder.scrollTop = at.el.offsetTop + place.within * at.el.offsetHeight - PAD;
  // (Opened by a link to one of its pages.)
  if (params.has('page')) showPage(Number(params.get('page')));
  holder.focus({ preventScroll: true }); // (for the keys that scroll)
  pages.forEach((p) => seen.observe(p.el));
  findThreads();
  holder.addEventListener('scroll', keepPlace, { passive: true });
  if (params.get('fresh')) showNotes();
  // Every page's text laid out in time, so Select All takes the whole document (a very long one's as
  // it's read).
  if (pages.length <= 100) for (const p of pages) { await layText(p); await new Promise((r) => setTimeout(r)); }
}

// What didn't come out as it is, said once, as a converted document first opens.
async function showNotes() {
  const info = await invoke('doc_info', { id: DOC });
  if (!info?.notes?.length) return;
  const from = { docx: 'Word', xlsx: 'Excel', pptx: 'PowerPoint', markdown: 'Markdown', text: 'text' }[info.kind];
  $('notes-text').replaceChildren(el('b', '', from ? `Converted from ${from}` : 'Converted'), ...info.notes.map((line) => el('div', '', line)));
  $('notes').hidden = false;
  makeRoom();
}
$('notes-close').addEventListener('click', () => { $('notes').hidden = true; makeRoom(); });
// Room over the first page for the note floating at the top, so it covers
// nothing that can't be scrolled clear of it; what's in view stays where it is.
function makeRoom() {
  const room = $('notes').hidden ? PAD : Math.round($('notes').getBoundingClientRect().bottom) + GAP;
  const was = parseFloat(holder.style.paddingTop) || PAD, at = holder.scrollTop;
  holder.style.paddingTop = `${room}px`;
  if (at > 0) holder.scrollTop = at + room - was;
}

// --- Laying the pages out ------------------------------------------------------------------------

// One page under another, two side by side (1 and 2, 3 and 4…), or as a printed book (the user's
// choice in SmartDoc, for what's printed across facing pages): the first alone, then each left-hand
// page touching its right-hand one, and a last left-hand page alone.
let layout = kept('pdf-layout', 'single');
const shownLayout = () => (layout === 'two' && pages.length >= 2) || (layout === 'book' && pages.length >= 3) ? layout : 'single';
function arrange() {
  const shown = shownLayout(), last = pages.length;
  holder.className = shown;
  for (const { n, el: node } of pages) {
    const alone = shown === 'book' && (n === 1 || (n % 2 === 0 && n === last));
    const left = (n % 2 === 1) === (shown === 'two');
    node.className = `page ${shown === 'single' ? '' : alone ? 'alone' : left ? 'left' : 'right'}`;
  }
}
const layOut = (name) => holding(null, () => {
  layout = name;
  keep('pdf-layout', layout);
  arrange();
  fit();
  tellState();
});

// Every page as wide as the card leaves room for, the same scale for all (the widest fits), times
// the zoom.
let width = 0; // the room they're fitted to
function fit() {
  const room = holder.offsetWidth - 2 * PAD;
  if (!pages.length || room <= 0) return;
  width = room;
  const shown = shownLayout();
  const each = shown === 'single' ? room : (room - (shown === 'two' ? GAP : 0)) / 2;
  const scale = (each / Math.max(...pages.map((p) => p.w))) * zoom;
  for (const p of pages) {
    p.scale = scale;
    p.el.style.width = `${Math.floor(p.w * scale + 0.01)}px`; // (never over: two a pixel too wide had a scrollbar)
    p.el.style.height = `${Math.round(p.h * scale)}px`;
    p.el.style.setProperty('--total-scale-factor', String(scale));
  }
}

// The page at a height in the view (or the nearest), and how far down it that is.
function spotAt(y, x = null) {
  let best = null;
  for (const p of pages) {
    const r = p.el.getBoundingClientRect();
    const dy = Math.max(r.top - y, y - r.bottom, 0), dx = x === null ? 0 : Math.max(r.left - x, x - r.right, 0);
    if (!best || dy + dx < best.off) best = { p, off: dy + dx, fx: x === null ? 0 : (x - r.left) / r.width, fy: (y - r.top) / r.height };
    if (r.top > y + holder.clientHeight) break;
  }
  return best;
}
// Changes how the pages are laid out with what's at a point of the view staying there (the pointer's
// when zooming; without one, what's at the top).
function holding(at, change) {
  const view = holder.getBoundingClientRect();
  const y = at?.y ?? view.top + PAD, x = at?.x ?? null;
  // (At the very top, it stays there.)
  const top = !at && holder.scrollTop <= 0;
  const spot = pages.length && !top ? spotAt(y, x) : null;
  change();
  if (top) holder.scrollTop = 0;
  if (spot) {
    const r = spot.p.el.getBoundingClientRect();
    holder.scrollTop += r.top + spot.fy * r.height - y;
    if (x !== null) holder.scrollLeft += r.left + spot.fx * r.width - x;
  }
  drawSoon();
  keepPlace();
}

// The card resized (by the user, or gliding): fitted again at once, drawn again once it settles.
new ResizeObserver(() => {
  if (pages.length && holder.offsetWidth - 2 * PAD !== width) holding(null, fit);
}).observe(holder);

// --- Zoom ----------------------------------------------------------------------------------------

// From the fitted size (100%): the card's menu, ⌘+ ⌘− ⌘0, and a pinch or ⌘ and
// scrolling, which keep what's under the pointer where it is. (The steps are the card menu's.)
const ZOOMS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
let zoom = 1;
// What the card's menu shows of it (its ⋯, where Find is too), and the row along the bottom, which has
// the zoom and the layouts as well (the user's choice, 2026-12-19).
function tellState() {
  bar.update({ zoom, pages: pages.length, layout: shownLayout() });
  emitTo('main', 'pdf-state', { view: VIEW, zoom, pages: pages.length, layout: shownLayout() });
}
function zoomTo(next, at = null) {
  next = clamp(next, ZOOMS[0], ZOOMS.at(-1));
  if (!pages.length || Math.abs(next - zoom) < 1e-3) return;
  const view = holder.getBoundingClientRect();
  holding(at ?? { x: view.left + view.width / 2, y: view.top + view.height / 2 }, () => { zoom = next; fit(); });
  tellState();
}
const acts = {
  'zoom-in': () => zoomTo(ZOOMS.find((z) => z > zoom + 1e-3) ?? zoom),
  'zoom-out': () => zoomTo(ZOOMS.findLast((z) => z < zoom - 1e-3) ?? zoom),
  'zoom-reset': () => zoomTo(1),
  'layout-single': () => layOut('single'), 'layout-two': () => layOut('two'), 'layout-book': () => layOut('book'),
  find: () => openFind(),
};
// (Comparing, only Find does anything, and goes back to the document for it.)
const act = (name) => {
  if (comparing) { if (name !== 'find') return; showCompare(null); }
  acts[name]?.();
};
const bar = createDocBar({ draft: DOC, variation: params.get('variation'), act, least: ZOOMS[0], most: ZOOMS.at(-1), goTo: goToDraft, compare: (before, after) => showCompare(comparing ? null : [before, after]), comparing: () => comparing, ask, openSuggestion: (id) => openSuggestion(id) });

// Another draft of this document, in this one's place, so going back leads to where the document was
// opened from; at the place this one's read to, if it's not been read itself. `same`: it's this one
// written again, or what's left with it gone, compared as this was.
function goToDraft({ name, doc, variation }, same = false) {
  const places = kept('pdf-places', {});
  if (places[DOC] && !places[doc]) keep('pdf-places', { ...places, [doc]: { ...places[DOC], at: Date.now() } });
  location.replace(`pdf.html?${new URLSearchParams({ name, doc, variation, ...(same && comparing && { compare: 1 }) })}`);
}
// The preview beside the draft it was written from, in place of the document's own pages.
let comparing = false;
const compare = createCompare({ el: $('compare'), track: $('changes'), open: (id) => {
  let doc = null;
  return { promise: invoke('doc_bytes', { id }).then((data) => (doc = getDocument({ data: new Uint8Array(data), fonts })).promise), destroy: () => doc?.destroy() };
}, words: layWords, bars: barsOf, boxOver });
function showCompare(both) {
  comparing = !!both;
  if (both) closeFind();
  document.body.classList.toggle('comparing', comparing);
  if (both) compare.show(...both); else { compare.close(); holder.focus({ preventScroll: true }); }
  bar.update({ zoom, pages: pages.length, layout: shownLayout() });
}
// (Every view hears every event: only those for this one.)
listen('pdf-act', ({ payload }) => { if (payload.view === VIEW && pages.length) act(payload.action); });
holder.addEventListener('wheel', (e) => {
  if (!e.ctrlKey && !e.metaKey) return;
  e.preventDefault();
  zoomTo(zoom * Math.exp(-e.deltaY * 0.01), { x: e.clientX, y: e.clientY });
}, { passive: false });
// (WebKit gives a pinch as gestures, not as a wheel.)
let pinchedFrom = 1;
addEventListener('gesturestart', (e) => { e.preventDefault(); pinchedFrom = zoom; });
addEventListener('gesturechange', (e) => { e.preventDefault(); zoomTo(pinchedFrom * e.scale, { x: e.clientX, y: e.clientY }); });
addEventListener('gestureend', (e) => e.preventDefault());

// --- Drawing -------------------------------------------------------------------------------------

// Pages are drawn as they come near the view, one at a time, at the screen's pixels; one drawn at
// another scale is drawn again (its picture stretched meanwhile). Of those no longer near, only the
// last few keep their pictures, so a long document doesn't hold them all.
const MOST_PIXELS = 24e6, KEEP_DRAWN = 8;
const near = new Set();
let drawn = []; // the pages with pictures, the last near at the end
const wanted = (p) => Math.min(p.scale * (devicePixelRatio || 1), Math.sqrt(MOST_PIXELS / (p.w * p.h)));
const seen = new IntersectionObserver((entries) => {
  for (const e of entries) {
    const p = pages[e.target.dataset.page - 1];
    if (e.isIntersecting) near.add(p); else near.delete(p);
  }
  drawNear();
}, { root: holder, rootMargin: '100% 0px' });

let settle = 0;
function drawSoon() { clearTimeout(settle); settle = setTimeout(drawNear, 200); }
// (Moved to a screen with other pixels, or the card shown larger or smaller.)
addEventListener('resize', drawSoon);

let drawing = false;
async function drawNear() {
  if (drawing) return;
  drawing = true;
  try {
    for (;;) {
      const p = [...near].sort((a, b) => a.n - b.n).find((x) => Math.abs(x.drawnAt - wanted(x)) > 1e-6);
      if (!p) break;
      await draw(p);
    }
  } finally {
    drawing = false;
  }
}
async function draw(p) {
  const at = wanted(p);
  const viewport = p.page.getViewport({ scale: at });
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.floor(viewport.width));
  canvas.height = Math.max(1, Math.floor(viewport.height));
  try {
    await p.page.render({ canvas, viewport }).promise;
  } catch (error) {
    console.log(`page ${p.n} not drawn: ${error?.message ?? error}`);
  }
  p.drawnAt = at;
  // Swapped in once drawn, so a page never goes blank while it's drawn again.
  if (p.canvas) p.canvas.replaceWith(canvas); else p.el.prepend(canvas);
  p.canvas = canvas;
  drawn = [...drawn.filter((x) => x !== p), p];
  for (const old of drawn.filter((x) => !near.has(x)).slice(0, -KEEP_DRAWN)) {
    old.canvas.remove();
    old.canvas = null;
    old.drawnAt = 0;
    drawn = drawn.filter((x) => x !== old);
  }
  await layText(p);
}

// --- Text and links ------------------------------------------------------------------------------

// A page's text: its items joined, a line break after each that ends a line. (Places in it, page and
// offsets, are SmartDoc's.)
const contentOf = (p) => (p.content ??= p.page.getTextContent().catch(() => ({ items: [], styles: {} })));
const textOf = (content) => content.items.filter((i) => typeof i.str === 'string').map((i) => i.str + (i.hasEOL ? '\n' : '')).join('');

// Lays a page's text over it.
async function layWords(p) {
  const content = p.items = await contentOf(p);
  const viewport = p.page.getViewport({ scale: 1 });
  const layer = el('div', 'textLayer');
  const divs = renderTextLayer({ textContent: content, container: layer, viewport });
  let at = 0;
  const spans = content.items.filter((i) => typeof i.str === 'string').map((i, k) => {
    const span = { el: divs[k], start: at, end: at + i.str.length };
    at = span.end + (i.hasEOL ? 1 : 0);
    return span;
  });
  // While selecting, what can't be selected fills the gaps between the lines (as pdf.js's viewer
  // does), so the selection doesn't jump to the page's end over them.
  layer.append(el('div', 'endOfContent'));
  layer.addEventListener('mousedown', () => layer.classList.add('selecting'));
  p.el.append(layer);
  p.model = { text: textOf(content), spans };
  return viewport;
}
// The same, to select, with what's marked on it, and its links over that.
function layText(p) {
  return (p.laying ??= (async () => {
    const viewport = await layWords(p);
    mark(p);
    markThreads(p);
    for (const link of await p.page.getLinks().catch(() => [])) addLink(p, link, viewport);
  })());
}
addEventListener('mouseup', () => { for (const l of document.querySelectorAll('.textLayer.selecting')) l.classList.remove('selecting'); });

const onPage = ({ transform: [a, b, c, d, e, f] }, x, y) => [a * x + c * y + e, b * x + d * y + f];
function addLink(p, link, viewport) {
  if (link.url && !/^(https?|openp41ge):/i.test(link.url)) return;
  const [x1, y1] = onPage(viewport, link.rect[0], link.rect[1]), [x2, y2] = onPage(viewport, link.rect[2], link.rect[3]);
  const a = el('div', 'link');
  a.title = link.url ?? `Page ${link.page + 1}`;
  if (link.url) a.dataset.address = link.url; // (for its right-click menu: main.rs's `menus`)
  const share = (v, of) => `${(v / of) * 100}%`;
  Object.assign(a.style, { left: share(Math.min(x1, x2), p.w), top: share(Math.min(y1, y2), p.h), width: share(Math.abs(x2 - x1), p.w), height: share(Math.abs(y2 - y1), p.h) });
  a.addEventListener('click', () => {
    // A site's, in a new tab, as any link from outside the sites is; or a place in the document.
    // (Another card's opens in this tab.)
    if (link.url) return emitTo('main', /^openp41ge:/i.test(link.url) ? 'address-open' : 'open-link', { url: link.url });
    const to = pages[link.page];
    const down = link.top == null ? 0 : onPage(to.page.getViewport({ scale: 1 }), to.page.view[0], link.top)[1];
    holder.scrollTop = to.el.offsetTop + clamp(down, 0, to.h) * to.scale - PAD;
  });
  p.el.append(a);
}

// The place in a page's text nearest a point: on the same line if there's one, else the nearest
// line. { node, offset }, or null if it has none.
function nearestText(p, x, y) {
  let best = null;
  for (const { el: span } of p?.model?.spans ?? []) {
    const node = span?.firstChild;
    if (node?.nodeType !== Node.TEXT_NODE || !node.length) continue;
    const r = span.getBoundingClientRect();
    const off = Math.max(r.top - y, y - r.bottom, 0) * 1000 + Math.max(r.left - x, x - r.right, 0);
    if (!best || off < best.off) best = { off, node, r };
  }
  if (!best) return null;
  const { node, r } = best;
  if (x <= r.left) return { node, offset: 0 };
  if (x >= r.right) return { node, offset: node.length };
  const caret = document.caretRangeFromPoint(x, clamp(y, r.top + 1, r.bottom - 1));
  if (caret?.startContainer === node) return { node, offset: caret.startOffset };
  return { node, offset: Math.round(((x - r.left) / r.width) * node.length) };
}
// A selection can start anywhere on a page, not only on its text: from the nearest character, and
// on to the one nearest the pointer, across pages too. (On the text itself, the browser's own.)
holder.addEventListener('mousedown', (e) => {
  const on = (node) => pages[node?.closest?.('.page')?.dataset.page - 1];
  const p = on(e.target);
  if (e.button !== 0 || !p || e.target.closest('.link') || [...e.target.childNodes].some((c) => c.nodeType === Node.TEXT_NODE)) return;
  const from = nearestText(p, e.clientX, e.clientY);
  if (!from) return;
  e.preventDefault();
  holder.focus({ preventScroll: true });
  const selection = getSelection();
  if (e.shiftKey && !selection.isCollapsed) return selection.extend(from.node, from.offset);
  selection.setBaseAndExtent(from.node, from.offset, from.node, from.offset);
  let last = p;
  const move = (m) => {
    if (held) return; // (a long press since: it's that, not a selection)
    last = on(document.elementFromPoint(m.clientX, m.clientY)) ?? last;
    const to = nearestText(last, m.clientX, m.clientY);
    if (to) selection.setBaseAndExtent(from.node, from.offset, to.node, to.offset);
  };
  addEventListener('mousemove', move);
  addEventListener('mouseup', () => removeEventListener('mousemove', move), { once: true });
});

// --- Find ----------------------------------------------------------------------------------------

// Case and spacing don't matter, so a phrase is found across a line's end, and straight and curly
// quotes are the same.
const ALIKE = { "'": "['’‘]", '’': "['’‘]", '‘': "['’‘]", '"': '["“”]', '“': '["“”]', '”': '["“”]' };
function patternFor(query) {
  const words = query.trim().split(/\s+/).filter(Boolean).map((w) => [...w].map((c) => ALIKE[c] ?? c.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join(''));
  return words.length ? new RegExp(words.join('\\s+'), 'gi') : null;
}
let query = '', matches = [], current = -1, search = 0; // matches: { p, start, end }

async function find(text) {
  const mine = ++search;
  query = text.trim();
  matches = [];
  current = -1;
  pages.forEach(mark);
  const pattern = patternFor(query);
  showCount(!pattern);
  if (!pattern) return;
  // From the page at the top of the view on: the first match there is gone to as it's found.
  const from = spotAt(holder.getBoundingClientRect().top + PAD)?.p.n ?? 1;
  for (const p of pages) {
    const all = [...textOf(await contentOf(p)).matchAll(pattern)].map((m) => ({ p, start: m.index, end: m.index + m[0].length }));
    if (mine !== search) return;
    if (!all.length) continue;
    matches.push(...all);
    mark(p);
    if (current < 0 && p.n >= from) goTo(matches.length - all.length); else showCount();
  }
  if (current < 0 && matches.length) goTo(0);
  showCount(true);
}
function showCount(done = false) {
  $('find-count').textContent = !query ? '' : matches.length ? `${Math.max(current, 0) + 1} of ${matches.length}` : done ? 'No matches' : '';
  $('find-back').disabled = $('find-on').disabled = !matches.length;
}
async function goTo(i) {
  const was = matches[current], m = matches[i];
  current = i;
  if (was) mark(was.p);
  showCount();
  await layText(m.p);
  if (matches[current] !== m) return;
  mark(m.p);
  // Brought to the middle, unless it's in view already, and out from under Find.
  const r = m.p.marks?.querySelector('.current')?.getBoundingClientRect();
  const view = holder.getBoundingClientRect();
  if (!r) { m.p.el.scrollIntoView({ block: 'start' }); return; }
  if (r.top < view.top + 24 || r.bottom > view.bottom - 24) holder.scrollTop += r.top - view.top - view.height / 2;
  const over = $('find').getBoundingClientRect(), now = m.p.marks.querySelector('.current').getBoundingClientRect();
  if (now.bottom > over.top && now.top < over.bottom && now.right > over.left && now.left < over.right) {
    holder.scrollTop += now.top - view.top - view.height * (over.top + over.height / 2 < view.top + view.height / 2 ? 0.7 : 0.3);
  }
  if (r.left < view.left || r.right > view.right) holder.scrollLeft += r.left - view.left - view.width / 3;
}
const step = (by) => { if (matches.length) goTo((current + by + matches.length) % matches.length); };

// Marks a page's matches on it, once its text is laid out: in shares of the page, so they stay put
// as it's zoomed.
function mark(p) {
  p.marks?.remove();
  p.marks = null;
  const here = p.model ? matches.filter((m) => m.p === p) : [];
  if (!here.length) return;
  p.marks = el('div', 'marks');
  for (const m of here) for (const r of placesOf(p, m.start, m.end)) p.marks.append(boxOver(p, r, m === matches[current] ? 'mark current' : 'mark'));
  p.el.append(p.marks);
}
// Where some of a page's text is in the view, a box for each piece of it.
function placesOf(p, start, end) {
  const out = [], range = document.createRange();
  for (const span of p.model.spans) {
    const node = span.el?.firstChild;
    if (span.end <= start || span.start >= end || !node) continue;
    range.setStart(node, Math.max(0, start - span.start));
    range.setEnd(node, Math.min(node.length, end - span.start));
    out.push(...[...range.getClientRects()].filter((r) => r.width >= 0.5));
  }
  return out;
}
function boxOver(p, r, className) {
  const box = p.el.getBoundingClientRect(), one = el('div', className);
  Object.assign(one.style, { left: `${((r.left - box.left) / box.width) * 100}%`, top: `${((r.top - box.top) / box.height) * 100}%`, width: `${((r.right - r.left) / box.width) * 100}%`, height: `${((r.bottom - r.top) / box.height) * 100}%` });
  return one;
}

// --- Long press -----------------------------------------------------------------------------------

// Held still for a moment, the pointer picks a passage to start a thread about (the user's design,
// plans/2026-12-18-threads.md): the words highlighted, if it's on them, else the sentence, heading,
// list item or cell there (passages.js). A ring is drawn round the pointer as it's held, so it's
// clear something's about to happen; moving, which is selecting or dragging, or letting go before it
// closes, calls it off. No ring shows where there's nothing to pick.
const HOLD = 500, SHOW_AFTER = 130, STILL = 4;
let held = false; // (from when it's picked until the press that did it is over)
// (What's picked: [{ p, start, end }], a part for each page it's on.)

// The highlighted words, if the point's on them.
function highlightAt(x, y) {
  const s = getSelection();
  if (!s.rangeCount || s.isCollapsed) return null;
  const range = s.getRangeAt(0);
  if (![...range.getClientRects()].some((r) => x >= r.left - 2 && x <= r.right + 2 && y >= r.top - 2 && y <= r.bottom + 2)) return null;
  const parts = [];
  for (const p of pages) {
    if (!p.model || !range.intersectsNode(p.el)) continue;
    let start = Infinity, end = -1;
    for (const span of p.model.spans) {
      const node = span.el?.firstChild;
      if (!node || !range.intersectsNode(node)) continue;
      const a = span.start + (range.startContainer === node ? range.startOffset : 0), b = range.endContainer === node ? span.start + range.endOffset : span.end;
      if (b > a) { start = Math.min(start, a); end = Math.max(end, b); }
    }
    const words = p.model.text.slice(start, end);
    if (words.trim()) parts.push({ p, start: start + words.length - words.trimStart().length, end: start + words.trimEnd().length });
  }
  return parts.length ? parts : null;
}
async function guessAt(p, x, y) {
  await layText(p);
  const box = p.el.getBoundingClientRect();
  const found = passageAt(p.model.text, blocksIn(p), (x - box.left) / p.scale, (y - box.top) / p.scale);
  return found && [{ p, ...found }];
}

function showPassage(parts) {
  for (const old of document.querySelectorAll('.passage')) old.remove();
  for (const { p, start, end } of parts ?? []) {
    const over = el('div', 'marks passage');
    over.append(...barsOf(p, start, end).map((r) => boxOver(p, r, 'bar')));
    p.el.append(over);
  }
}
// One bar a line, over the spaces between its pieces and whatever their sizes.
function barsOf(p, start, end) {
  const lines = [];
  for (const r of placesOf(p, start, end)) {
    const l = lines.findLast((o) => Math.min(o.bottom, r.bottom) - Math.max(o.top, r.top) > 0.4 * Math.min(o.bottom - o.top, r.height) && r.left - o.right < 3 * r.height && o.left - r.right < 3 * r.height);
    if (l) Object.assign(l, { left: Math.min(l.left, r.left), right: Math.max(l.right, r.right), top: Math.min(l.top, r.top), bottom: Math.max(l.bottom, r.bottom) });
    else lines.push({ left: r.left, right: r.right, top: r.top, bottom: r.bottom });
  }
  return lines.map((l) => ({ left: l.left - 2, right: l.right + 2, top: l.top - 1, bottom: l.bottom + 1 }));
}

holder.addEventListener('pointerdown', async (down) => {
  if (down.target.closest?.('.to-thread')) return;
  const p = pages[down.target.closest?.('.page')?.dataset.page - 1];
  if (down.button !== 0 || !down.isPrimary || !p || down.shiftKey || down.metaKey || down.ctrlKey || down.altKey) return;
  const { clientX: x, clientY: y } = down, began = performance.now();
  // (Looked at before the press itself lets go of what was highlighted.)
  let parts = highlightAt(x, y), chosen = !!parts, ring = null, over = false;
  const timers = [];
  const off = () => {
    over = true;
    timers.forEach(clearTimeout);
    ring?.remove();
    for (const [kind, f] of ends) removeEventListener(kind, f, true);
  };
  const ends = [['pointermove', (m) => { if (Math.hypot(m.clientX - x, m.clientY - y) > STILL) off(); }], ['pointerup', off], ['pointercancel', off], ['wheel', off], ['keydown', off], ['blur', (b) => { if (b.target === window) off(); }]]; // (not a field's blur, as the press takes the keys)
  for (const [kind, f] of ends) addEventListener(kind, f, true);
  parts ??= await guessAt(p, x, y).catch(() => null);
  if (over) return;
  if (!parts) return off();
  const after = (ms, f) => timers.push(setTimeout(f, Math.max(0, began + ms - performance.now())));
  after(SHOW_AFTER, () => {
    ring = el('div', 'ring');
    ring.innerHTML = `<svg viewBox="0 0 72 72">${['dark', 'light', 'blue'].map((c) => `<circle class="${c}" cx="36" cy="36" r="28" pathLength="1"/>`).join('')}</svg>`;
    Object.assign(ring.style, { left: `${x}px`, top: `${y}px` });
    ring.style.setProperty('--time', `${Math.max(0, began + HOLD - performance.now())}ms`);
    document.body.append(ring);
  });
  after(HOLD, () => {
    const closed = ring;
    ring = null;
    off();
    closed?.classList.add('closed');
    setTimeout(() => closed?.remove(), 260);
    held = true;
    document.body.classList.add('held');
    getSelection().removeAllRanges();
    // (A passage with a thread opens that one: the user's go-ahead, 2026-12-19. Its card has a button for another.)
    const had = threadAt(parts, chosen);
    openThread(had ? had.parts : parts, had?.id);
  });
}, true);
// What ends the press that picked it, a click, a menu or a drag of the words, does nothing more.
const letGo = () => { if (held) emitTo('main', 'passage-let-go', { view: VIEW }); return setTimeout(() => { held = false; document.body.classList.remove('held'); }); };
for (const kind of ['pointerup', 'pointercancel']) addEventListener(kind, letGo, true);
addEventListener('blur', (e) => { if (e.target === window) letGo(); });
for (const kind of ['click', 'contextmenu', 'dragstart', 'selectstart']) addEventListener(kind, (e) => { if (held) { e.preventDefault(); e.stopPropagation(); } }, true);

// --- The passages' threads -------------------------------------------------------------------------

// The threads about this document: each a line under its passage (filled in
// while a card shows the thread: the user's choice, 2026-12-19) and a button beside it, which opens
// it again. Found by place, and by its words if the place no longer holds them.
let threads = []; // [{ id, title, parts: [{ p, start, end }], suggestion }] (`suggestion`: its, if it's one of the AI's: suggest.rs)
let shownThreads = new Set(); // (those with a card in this tab)
async function findThreads() {
  const all = print && pages.length ? await invoke('threads_about', { doc: print }).catch(() => []) : [];
  const found = [];
  for (const t of all) {
    const parts = [];
    for (const { page, start, end, text } of t.parts) {
      const p = pages[page - 1];
      if (!p) continue;
      const words = textOf(await contentOf(p)), at = words.slice(start, end) === text ? start : words.indexOf(text);
      if (at >= 0) parts.push({ p, start: at, end: at + text.length });
    }
    if (parts.length) found.push({ id: t.id, title: t.title, parts, suggestion: t.suggestion ?? null });
  }
  threads = found;
  pages.forEach(markThreads);
  bar.suggest(threads.filter((t) => t.suggestion).sort((a, b) => a.parts[0].p.n - b.parts[0].p.n || a.parts[0].start - b.parts[0].start).map((t) => ({ id: t.id, title: t.title, page: t.parts[0].p.n, state: t.suggestion.state })));
}
const BUBBLE = '<svg viewBox="0 0 24 24"><path d="M20 12a8 8 0 0 1-11.6 7.1L4 20l1-4.2A8 8 0 1 1 20 12z"/></svg>';
function markThreads(p) {
  for (const old of p.el.querySelectorAll('.threaded, .to-thread')) old.remove();
  if (!p.model) return;
  const taken = [];
  // (The one used last nearest its passage.)
  for (const t of threads) for (const part of t.parts.filter((o) => o.p === p)) {
    const bars = barsOf(p, part.start, part.end);
    if (!bars.length) continue;
    const state = t.suggestion?.state, over = el('div', `marks threaded ${state ?? ''}`);
    over.dataset.thread = t.id;
    over.classList.toggle('shown', shownThreads.has(t.id));
    over.append(...bars.map((r) => boxOver(p, r, 'bar')));
    p.el.append(over);
    if (part !== t.parts[0]) continue;
    // At the end of its first line, as tall as the passage's mark there and level with it (the user's
    // choice, 2026-12-20: clear of the whole column's words, and its own size, it looked set down anywhere).
    const block = blocksIn(p).find((b) => part.start >= b.start && part.start < b.end), line = block?.lines.findLast((l) => part.start >= l.start), box = p.el.getBoundingClientRect();
    const mid = (bars[0].top + bars[0].bottom) / 2, size = Math.min(28, Math.max(16, bars[0].bottom - bars[0].top));
    const spot = { left: Math.max(bars[0].right, box.left + (line ? line.x1 * p.scale : 0)) + size * 0.3, top: mid - size / 2 };
    while (taken.some((o) => Math.abs(o.left - spot.left) < size + 2 && Math.abs(o.top - spot.top) < size - 2)) spot.left += size + 4;
    spot.left = Math.min(spot.left, box.right - size - 4);
    taken.push(spot);
    const button = boxOver(p, { ...spot, right: spot.left + size, bottom: spot.top + size }, 'to-thread'), open = el('button', 'to-thread');
    Object.assign(open, { innerHTML: state ? SUGGESTION[state].icon : BUBBLE, title: state ? `${state === 'open' ? 'Suggestion' : `${SUGGESTION[state].name} suggestion`}: ${t.title}` : `Open the thread: ${t.title}` });
    if (state) open.classList.add('suggested', state);
    open.classList.toggle('shown', shownThreads.has(t.id));
    open.dataset.thread = t.id;
    for (const k of ['left', 'top', 'width', 'height']) open.style[k] = button.style[k];
    open.addEventListener('click', () => { openThread(t.parts, t.id); emitTo('main', 'passage-let-go', { view: VIEW }); });
    p.el.append(open);
  }
}
const blocksIn = (p) => (p.blocks ??= blocksOf(p.items, p.page.getViewport({ scale: 1 }).transform));
// The thread a press on a passage means: one about just that, or, with nothing highlighted, one
// whose passage was pressed.
const threadAt = (parts, chosen) => threads.find((t) => t.parts.length === parts.length && t.parts.every((o, i) => o.p === parts[i].p && o.start === parts[i].start && o.end === parts[i].end))
  ?? (chosen ? null : threads.find((t) => t.parts.some((o) => o.p === parts[0].p && parts[0].at >= o.start && parts[0].at < o.end)));
listen('thread-gone', ({ payload }) => { if (threads.some((t) => t.id === payload)) findThreads(); });
listen('thread', ({ payload }) => {
  if (!print || payload.about?.doc !== print) return;
  const had = threads.find((t) => t.id === payload.id);
  if (!had || had.suggestion?.state !== payload.suggestion?.state) soonFind();
});
// (Several may come at once, as suggestions do.)
let finding = 0;
const soonFind = () => { clearTimeout(finding); finding = setTimeout(findThreads, 60); };
listen('threads-shown', ({ payload }) => {
  shownThreads = new Set(payload.threads);
  for (const b of document.querySelectorAll('[data-thread]')) b.classList.toggle('shown', shownThreads.has(b.dataset.thread));
});
emitTo('main', 'threads-shown-ask', {});
async function showSpot(p, start, end, behavior = 'smooth') {
  await layText(p);
  const r = barsOf(p, start, end)[0], view = holder.getBoundingClientRect();
  if (r && (r.top < view.top + PAD || r.bottom > view.bottom - 80)) holder.scrollBy({ top: r.top - view.top - 0.25 * view.height, behavior });
}

// A thread about a passage, in a card of its own beside it, pinned (bar.html; the user's choice,
// 2026-12-19): the one it has, or a new one, given the page's words too, so there the passage can be
// changed among them (thread.js), its highlight here following.
const aboutOf = (parts) => ({ doc: print, title: document.title, parts: parts.map(({ p, start, end }) => ({ page: p.n, start, end, text: p.model.text.slice(start, end) })) });
let asked = null; // what was last opened: { parts, thread }
async function openThread(parts, thread = null) {
  for (const { p } of parts) await layText(p);
  asked = { parts, thread };
  if (!thread) showPassage(parts);
  const bars = barsOf(parts[0].p, parts[0].start, parts[0].end), [one] = parts;
  if (!bars.length) return;
  const on = { left: Math.min(...bars.map((r) => r.left)), right: Math.max(...bars.map((r) => r.right)), top: bars[0].top, bottom: Math.max(...bars.map((r) => r.bottom)) };
  emitTo('main', 'passage-open', { suggestion: threads.find((t) => t.id === thread)?.suggestion ? print : null, view: VIEW, wide: innerWidth, on, thread, title: threads.find((t) => t.id === thread)?.title,
    take: thread ? { thread } : { from: VIEW, about: aboutOf(parts), among: parts.length === 1 ? { text: one.p.model.text, breaks: breaksOf(one.p.model.text, blocksIn(one.p)) } : null } });
}
// (The card has moved to make room for the thread's: said again, from where the passage is now.)
listen('passage-again', ({ payload }) => { if (payload.view === VIEW && asked) openThread(asked.parts, asked.thread); });
listen('passage-moved', ({ payload }) => {
  if (payload.view !== VIEW) return;
  const parts = payload.parts.map(({ page, start, end }) => ({ p: pages[page - 1], start, end }));
  if (parts.every((o) => o.p?.model)) showPassage(parts);
});
// Asked about, or its card closed: the thread's mark takes the highlight's place, or nothing does.
listen('passage-done', ({ payload }) => { if (payload.view === VIEW) showPassage(null); });
// From a thread's card: its passage shown, or another thread begun on it.
listen('passage-show', async ({ payload }) => {
  const parts = payload.doc === print ? payload.parts.map((o) => ({ ...o, p: pages[o.page - 1] })) : [];
  if (!parts.length || parts.some((o) => !o.p)) return;
  emit('passage-here', { card: payload.card });
  if (payload.another) return openThread(parts).then(() => emitTo('main', 'passage-let-go', { view: VIEW }));
  emitTo('main', 'card-front', { view: VIEW });
  if (comparing) showCompare(null);
  await showSpot(parts[0].p, parts[0].start, parts[0].end, payload.thread ? 'instant' : 'smooth');
  if (payload.thread) openSuggestion(payload.thread);
});
// A page a link to this document names: the last, if it has fewer now.
function showPage(n) { const p = pages[Math.min(n, pages.length) - 1]; if (p) holder.scrollTop = p.el.offsetTop - PAD; }
listen('page-show', ({ payload }) => {
  if (payload.view !== VIEW) return;
  if (comparing) showCompare(null);
  showPage(payload.page);
});
// What's waiting for the user here, from their tab's signal: a suggestion to decide, or the draft preview.
listen('show-waiting', ({ payload }) => {
  if (payload.view !== VIEW) return;
  if (payload.thread) openSuggestion(payload.thread); else if (!$('to-preview').hidden) $('to-preview').click();
});
// A suggestion from a list: its place on the page, then its card beside it.
async function openSuggestion(id) {
  const t = threads.find((o) => o.id === id);
  if (!t) return;
  if (comparing) showCompare(null);
  await showSpot(t.parts[0].p, t.parts[0].start, t.parts[0].end, 'instant');
  await openThread(t.parts, id);
  emitTo('main', 'passage-let-go', { view: VIEW });
}

// Where Find floats: in shares of the room there is for it, so it stays put as the card's resized;
// where the user last dragged it, in any PDF, else the top right (under the note, if it shows).
const EDGE = 12;
let findAt = kept('pdf-find-at', null);
const findRoom = () => holder.clientHeight; // (over the pages, clear of the row under them)
function placeFind() {
  if ($('find').hidden) return;
  const r = $('find').getBoundingClientRect(), w = Math.max(0, innerWidth - r.width - 2 * EDGE), h = Math.max(0, findRoom() - r.height - 2 * EDGE);
  const under = $('notes').hidden ? 0 : $('notes').getBoundingClientRect().bottom - 4;
  $('find').style.left = `${EDGE + (findAt?.x ?? 1) * w}px`;
  $('find').style.top = `${EDGE + (findAt ? findAt.y * h : Math.min(under, h))}px`;
}
addEventListener('resize', placeFind);
$('find').addEventListener('pointerdown', (e) => {
  if (e.button !== 0 || e.target.closest('input, button')) return;
  e.preventDefault(); // (the field keeps the typing)
  const box = $('find'), r = box.getBoundingClientRect(), dx = e.clientX - r.left, dy = e.clientY - r.top;
  box.setPointerCapture(e.pointerId);
  const move = (m) => {
    const w = innerWidth - r.width - 2 * EDGE, h = findRoom() - r.height - 2 * EDGE;
    findAt = { x: w > 0 ? clamp((m.clientX - dx - EDGE) / w, 0, 1) : 1, y: h > 0 ? clamp((m.clientY - dy - EDGE) / h, 0, 1) : 0 };
    placeFind();
  };
  const end = () => {
    box.removeEventListener('pointermove', move);
    for (const type of ['pointerup', 'pointercancel']) box.removeEventListener(type, end);
    if (findAt) keep('pdf-find-at', findAt);
  };
  box.addEventListener('pointermove', move);
  for (const type of ['pointerup', 'pointercancel']) box.addEventListener(type, end);
});

function openFind() {
  if (!pages.length) return;
  const picked = getSelection().toString().trim().replace(/\s+/g, ' ');
  $('find').hidden = false;
  placeFind();
  if (picked && document.activeElement !== $('find-text')) $('find-text').value = picked;
  // (Let go of first, in case it was left with the focus while the card hadn't the keys.)
  if (document.activeElement === $('find-text')) $('find-text').blur();
  $('find-text').focus();
  $('find-text').select();
  if ($('find-text').value.trim() !== query) find($('find-text').value);
}
function closeFind() {
  $('find').hidden = true;
  clearTimeout(typing);
  find('');
  holder.focus({ preventScroll: true });
}
let typing = 0;
$('find-text').addEventListener('input', () => { clearTimeout(typing); typing = setTimeout(() => find($('find-text').value), 120); });
$('find').addEventListener('submit', (e) => e.preventDefault());
$('find-text').addEventListener('keydown', (e) => {
  if (e.key !== 'Enter' || e.isComposing) return;
  e.preventDefault();
  clearTimeout(typing);
  if (e.target.value.trim() !== query) find(e.target.value); else step(e.shiftKey ? -1 : 1);
});
$('find-back').addEventListener('click', () => step(-1));
$('find-on').addEventListener('click', () => step(1));
$('find-close').addEventListener('click', closeFind);

addEventListener('keydown', (e) => {
  if (document.querySelector('dialog[open]')) return;
  if (e.key === 'Escape' && !$('find').hidden) { e.preventDefault(); return closeFind(); }
  if (e.key === 'Escape' && comparing) { e.preventDefault(); return showCompare(null); }
  if (!e.metaKey || e.ctrlKey || e.altKey) return;
  const does = { f: () => act('find'), g: () => ($('find').hidden ? act('find') : step(e.shiftKey ? -1 : 1)), '=': () => act('zoom-in'), '+': () => act('zoom-in'), '-': () => act('zoom-out'), 0: () => act('zoom-reset') }[e.key.toLowerCase()];
  if (!does) return;
  e.preventDefault();
  does();
});

// --- For the tab's threads -----------------------------------------------------------------------

// What a thread's AI asks of this document (src/reading.rs, which has checked it may): how long it
// is, its words, where some are, and how a page looks. Nothing in view moves for it.
const MOST_TEXT = 40000, MOST_FOUND = 40, PICTURE = 1500;
const pageAt = (n) => { if (!pages[n - 1]) throw new Error(`there’s no page ${n}: it has ${pages.length}`); return pages[n - 1]; };
const forThreads = {
  async about({ links }) {
    const size = (n) => Math.round(n * 100) / 100;
    return { pages: pages.length, at: spotAt(holder.getBoundingClientRect().top + PAD)?.p.n ?? 1, w: size(pages[0].w), h: size(pages[0].h),
      links: links && (await withDraft(links, async (pdf) => { // (a draft's, by its id)
        const all = [];
        for (let n = 1; n <= pdf.numPages; n++) all.push(...(await (await pdf.getPage(n)).getLinks()));
        return all.map((l) => l.url).filter(Boolean);
      })) };
  },
  async read({ from, to }) {
    pageAt(from);
    const out = [];
    let size = 0, n = from;
    const last = Math.min(Math.max(from, to), pages.length);
    for (; n <= last; n++) {
      let text = textOf(await contentOf(pages[n - 1])).trim();
      if (size && size + text.length > MOST_TEXT) break;
      if (text.length > 2 * MOST_TEXT) text = `${text.slice(0, 2 * MOST_TEXT)} […]`;
      size += text.length;
      out.push(`--- Page ${n} of ${pages.length} ---\n${text || '(No text: it may be a picture, which see_page shows.)'}`);
    }
    if (n <= last) out.push(`(Not all of it: go on from page ${n}.)`);
    return { text: out.join('\n\n'), from, to: n - 1 };
  },
  // A passage as a suggestion gives it: where it is on its page, or on the one either side, and the
  // words there.
  async locate({ page, text }) {
    pageAt(page);
    const pattern = patternFor(text);
    for (const p of [pages[page - 1], pages[page], pages[page - 2]].filter(Boolean)) {
      const m = pattern && [...textOf(await contentOf(p)).matchAll(pattern)][0];
      if (m) return { print, page: p.n, start: m.index, end: m.index + m[0].length, text: m[0] };
    }
    throw new Error(`those words aren’t on page ${page} just so: copy them exactly, from one page`);
  },
  async find({ text }) {
    const pattern = patternFor(text), out = [];
    let count = 0;
    for (const p of pages) {
      const all = textOf(await contentOf(p));
      for (const m of all.matchAll(pattern)) {
        if (++count > MOST_FOUND) continue;
        const a = Math.max(0, m.index - 120), b = m.index + m[0].length + 120;
        out.push(`Page ${p.n}: ${a ? '…' : ''}${all.slice(a, b).replace(/\s+/g, ' ')}${b < all.length ? '…' : ''}`);
      }
    }
    return { text: count ? `Found ${count} time${count > 1 ? 's' : ''}${count > MOST_FOUND ? `, the first ${MOST_FOUND} here` : ''}.\n${out.join('\n')}` : 'Not found.' };
  },
  // (Or a page of the draft it has just written, `doc`, which needn't be open.)
  see: ({ page, doc }) => (doc ? withDraft(doc, async (pdf) => picture(await pageIn(pdf, page))) : picture(pageAt(page))),
};
async function withDraft(id, use) {
  const other = getDocument({ data: new Uint8Array(await invoke('doc_bytes', { id })), fonts });
  try { return await use(await other.promise); } finally { other.destroy(); }
}
async function pageIn(pdf, n) {
  if (n > pdf.numPages) throw new Error(`there’s no page ${n}: it has ${pdf.numPages}`);
  const page = await pdf.getPage(n), { width: w, height: h } = page.getViewport({ scale: 1 });
  return { page, w, h };
}
async function picture(p) {
  const viewport = p.page.getViewport({ scale: PICTURE / Math.max(p.w, p.h) });
  const canvas = Object.assign(document.createElement('canvas'), { width: Math.max(1, Math.floor(viewport.width)), height: Math.max(1, Math.floor(viewport.height)) });
  const c = canvas.getContext('2d');
  c.fillStyle = '#fff';
  c.fillRect(0, 0, canvas.width, canvas.height);
  await p.page.render({ canvas, viewport }).promise;
  return { picture: canvas.toDataURL('image/jpeg', 0.85) };
}
listen('card-ask', async ({ payload }) => {
  if (payload.view !== VIEW) return;
  let said;
  try {
    await opened;
    if (!pages.length) throw new Error('it couldn’t be opened');
    said = await forThreads[payload.what](payload);
  } catch (error) { said = { problem: error?.message ?? `${error}` }; }
  invoke('card_answer', { id: payload.id, said });
});

tellState();
// (Gone back to, as it was left: the window's page is told again.)
addEventListener('pageshow', (event) => { if (event.persisted) tellState(); });
const opened = open().then(tellState);

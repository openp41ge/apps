// A diagram card's page: see diagram.html. The diagram is one of the library's documents
// (src/diagram.rs), drawn by diagram-draw.js. It's read here, not changed: the AI writes its next
// draft, and the row along the bottom has its drafts, as Markdown's and tables' do. A draft preview
// is drawn with what it changed marked where it is, not beside the draft before it: each marked part
// has its own switch, and the row has Before and After for all of them at once (the user's choices,
// 2026-12-22).
import { ask } from './ask.js';
import { createDocBar } from './doc-bar.js';
import { compareDiagrams } from './diagram-diff.js';
import { drawDiagram, isEmpty } from './diagram-draw.js';
import { pinches, ZOOMS, zoomIn, zoomOut } from './zoom.js';

const { invoke } = window.__TAURI__.core;
const { emitTo, listen } = window.__TAURI__.event;
const VIEW = window.__TAURI__.webview.getCurrentWebview().label;
const at = new URLSearchParams(location.search), DOC = at.get('doc');
const scroll = document.getElementById('scroll'), page = document.getElementById('page'), keyEl = document.getElementById('key');
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const kept = (key, usual) => { try { return JSON.parse(localStorage.getItem(key)) ?? usual; } catch { return usual; } };

let diagram = null, docId = null;
// Compared with the draft it was written from, if it's a preview: { was, now, order, marks, views, wasName }.
let cmp = null;
const views = new Map(); // (each marked part's view, by its id: before, after or changed)

// --- Drawn --------------------------------------------------------------------------------------------

// A tree's points folded, kept for the diagram on this Mac, whichever draft shows.
const folds = () => new Set((docId && kept('diagram-folds', {})[docId]) || []);
function fold(id) {
  const now = folds();
  if (now.has(id)) now.delete(id); else now.add(id);
  const all = kept('diagram-folds', {});
  all[docId ?? DOC] = [...now];
  try { localStorage.setItem('diagram-folds', JSON.stringify(all)); } catch {}
  draw();
}
// A marked part's view, and those that go with it: a flow's links with their node, a sequence's
// messages and bars with their participant, a branch's points, a tree point's own.
function attached(id) {
  if (!cmp) return [];
  const now = cmp.now, was = cmp.was, both = (list) => [...(now[list] ?? []), ...(was[list] ?? [])];
  switch (now.kind) {
    case 'flow': return both('links').filter((l) => l.from === id || l.to === id).map((l) => l.id);
    case 'sequence': return [...both('messages').filter((m) => m.from === id || m.to === id).map((m) => m.id), ...both('activations').filter((a) => a.participant === id || a.from === id || a.to === id).map((a) => a.id)];
    case 'mindmap': return both('points').filter((p) => p.branch === id).map((p) => p.id);
    case 'tree': {
      const under = (p) => both('nodes').filter((n) => n.parent === p).flatMap((n) => [n.id, ...under(n.id)]);
      return under(id);
    }
    default: return [];
  }
}
function setView(id, view) {
  views.set(id, view);
  // (Changed is only some parts': those that go with it are shown After then.)
  for (const other of attached(id)) if (cmp.marks.has(other)) views.set(other, view === 'changed' ? 'after' : view);
  draw();
}
function setAll(view) {
  for (const id of cmp?.marks.keys() ?? []) views.set(id, view);
  draw();
}
function draw() {
  if (!diagram) return;
  try {
    const drawn = drawDiagram(diagram, { cmp: cmp && { ...cmp, views }, onView: setView, folded: folds(), onFold: fold });
    page.replaceChildren(drawn.el);
    showKey(drawn.key);
  } catch (error) {
    said(`This can’t be drawn: ${error?.message ?? error}`);
    keyEl.hidden = true;
    return;
  }
  // (Where it was, kept in bounds as it's drawn now: a fold, say, makes it shorter.)
  if (spot) moveTo(spot.x, spot.y); else startAt();
  allViews();
}
// Minimised or not, kept for every diagram (the user's choice, 2026-12-22: a button in its corner
// leaves only its title and the button to open it).
const ICON_SMALL = '<svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M2.5 6h7"/></svg>';
const ICON_BIG = '<svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7.5 6 4.5l3 3"/></svg>';
let keySmall = kept('diagram-key-small', false) === true;
const keyList = el('div', 'list');
function showKey(items) {
  const size = el('button', 'size');
  size.type = 'button';
  const dress = () => {
    keyEl.classList.toggle('small', keySmall);
    size.innerHTML = keySmall ? ICON_BIG : ICON_SMALL;
    size.title = keySmall ? 'Open the key' : 'Minimise the key';
    size.setAttribute('aria-label', size.title);
  };
  size.addEventListener('click', () => {
    keySmall = !keySmall;
    try { localStorage.setItem('diagram-key-small', JSON.stringify(keySmall)); } catch {}
    dress();
    fade();
    if (spot) moveTo(spot.x, spot.y); // (the room kept under the drawing for it changes)
  });
  const top = el('div', 'top');
  top.append(el('h2', '', 'Key'), size);
  keyList.replaceChildren(...items.map(([kind, words]) => {
    const row = el('div', 'item'), sw = el('span', `sw k-${kind}`), i = el('i');
    if (kind === 'words') i.append(el('del', '', 'was'), ' ', el('ins', '', 'now'));
    sw.append(i);
    row.append(sw, el('span', '', words));
    return row;
  }));
  keyEl.replaceChildren(top, keyList);
  dress();
  keyEl.hidden = !items.length;
  fade();
}
// (A fade where there's more to scroll down to.)
const fade = () => keyList.classList.toggle('more', keyList.scrollHeight > keyList.clientHeight + 1 && keyList.scrollTop + keyList.clientHeight < keyList.scrollHeight - 1);
keyList.addEventListener('scroll', fade, { passive: true });
new ResizeObserver(fade).observe(keyEl);

// --- Zoom and drafts -------------------------------------------------------------------------------------

let zoom = 1;
function tellState() {
  bar.update({ zoom, pages: 1, layout: 'single' });
  emitTo('main', 'pdf-state', { view: VIEW, zoom, pages: 1, layout: 'single' });
}
// What's at the point (or the middle) stays there.
function zoomTo(next, point = null) {
  next = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], next));
  if (Math.abs(next - zoom) < 1e-3) return;
  const box = scroll.getBoundingClientRect(), px = (point?.x ?? box.left + box.width / 2) - box.left, py = (point?.y ?? box.top + box.height / 2) - box.top;
  const ratio = next / zoom;
  zoom = next;
  if (spot) moveTo(px - (px - spot.x) * ratio, py - (py - spot.y) * ratio);
  tellState();
}

// --- The canvas ----------------------------------------------------------------------------------------
// The drawing moves in any direction, dragged or scrolled, as on a canvas (the user's choice,
// 2026-12-22), but never further past an edge than a little empty room, so it can't be lost: a
// drawing smaller than the card moves anywhere in it, a bigger one until its edge is that far in.
let spot = null; // (where the drawing's top left is, in the card)
const drawing = () => page.firstElementChild;
function bounded(x, y) {
  const d = drawing(), w = (d?.offsetWidth ?? 0) * zoom, h = (d?.offsetHeight ?? 0) * zoom, vw = scroll.clientWidth, vh = scroll.clientHeight;
  const room = Math.max(24, Math.min(160, vw * 0.2, vh * 0.2)), under = keyEl.hidden ? 0 : keyEl.offsetHeight + 14;
  const range = (view, size, more) => { const a = room, b = view - size - room - more; return [Math.min(a, b), Math.max(a, b)]; };
  const [x0, x1] = range(vw, w, 0), [y0, y1] = range(vh, h, under);
  return { x: Math.min(x1, Math.max(x0, x)), y: Math.min(y1, Math.max(y0, y)) };
}
function moveTo(x, y) {
  spot = bounded(x, y);
  page.style.transform = `translate(${spot.x}px, ${spot.y}px) scale(${zoom})`;
  keepPlace();
}
// At first: where it was left, or in the middle across if it fits, at the top.
function startAt(place = null) {
  const d = drawing(), w = (d?.offsetWidth ?? 0) * zoom;
  if (place && Number.isFinite(place.x) && Number.isFinite(place.y)) return moveTo(place.x, place.y);
  moveTo(w < scroll.clientWidth ? (scroll.clientWidth - w) / 2 : 24, 24);
}
scroll.addEventListener('wheel', (e) => {
  if (e.ctrlKey || e.metaKey || !spot) return; // (a pinch: zoom.js)
  e.preventDefault();
  moveTo(spot.x - e.deltaX, spot.y - e.deltaY);
}, { passive: false });
scroll.addEventListener('pointerdown', (down) => {
  if (down.button !== 0 || !spot || down.target.closest('button, .seg')) return;
  down.preventDefault();
  scroll.focus({ preventScroll: true });
  const from = { ...spot };
  scroll.setPointerCapture(down.pointerId);
  scroll.classList.add('moving');
  const move = (e) => moveTo(from.x + e.clientX - down.clientX, from.y + e.clientY - down.clientY);
  const up = () => { scroll.classList.remove('moving'); scroll.removeEventListener('pointermove', move); scroll.removeEventListener('pointerup', up); scroll.removeEventListener('pointercancel', up); };
  scroll.addEventListener('pointermove', move);
  scroll.addEventListener('pointerup', up);
  scroll.addEventListener('pointercancel', up);
});
// (The arrow keys move it too, as they'd scroll a page.)
scroll.addEventListener('keydown', (e) => {
  const by = { ArrowLeft: [60, 0], ArrowRight: [-60, 0], ArrowUp: [0, 60], ArrowDown: [0, -60], PageUp: [0, scroll.clientHeight * 0.8], PageDown: [0, -scroll.clientHeight * 0.8] }[e.key];
  if (!by || !spot || e.metaKey || e.ctrlKey || e.altKey) return;
  e.preventDefault();
  moveTo(spot.x + by[0], spot.y + by[1]);
});
new ResizeObserver(() => { if (spot) moveTo(spot.x, spot.y); }).observe(scroll);
const acts = { 'zoom-in': () => zoomTo(zoomIn(zoom)), 'zoom-out': () => zoomTo(zoomOut(zoom)), 'zoom-reset': () => zoomTo(1) };
const act = (name) => acts[name]?.();
pinches(scroll, () => zoom, zoomTo);
// (Compared in place, not beside: the row's own Compare is hidden, diagram.html.)
const bar = createDocBar({ draft: DOC, variation: at.get('variation'), act, goTo: goToDraft, compare: () => {}, comparing: () => false, ask, openSuggestion: () => {} });
function goToDraft({ name, doc, variation }) {
  const places = kept('pdf-places', {});
  if (places[DOC] && !places[doc]) localStorage.setItem('pdf-places', JSON.stringify({ ...places, [doc]: { ...places[DOC], at: Date.now() } }));
  location.replace(`diagram.html?${new URLSearchParams({ name, doc, variation })}`);
}
listen('pdf-act', ({ payload }) => { if (payload.view === VIEW) act(payload.action); });
addEventListener('keydown', (e) => {
  if (document.querySelector('dialog[open]') || !e.metaKey || e.ctrlKey || e.altKey) return;
  const does = { '=': () => act('zoom-in'), '+': () => act('zoom-in'), '-': () => act('zoom-out'), 0: () => act('zoom-reset') }[e.key.toLowerCase()];
  if (!does) return;
  e.preventDefault();
  does();
});
listen('show-waiting', async ({ payload }) => {
  if (payload.view !== VIEW) return;
  await opened;
  if (!document.getElementById('to-preview').hidden) document.getElementById('to-preview').click();
});

// Before or After, for every marked part at once, in the preview's capsule beside Discard and Accept.
const all = el('span', 'seg');
all.id = 'all-views';
all.setAttribute('role', 'group');
all.setAttribute('aria-label', 'Every change');
for (const view of ['before', 'after']) {
  const b = el('button', '', view === 'before' ? 'Before' : 'After');
  b.type = 'button';
  b.dataset.view = view;
  b.title = view === 'before' ? 'Every change as it was before' : 'Every change as it is in the draft preview';
  b.addEventListener('click', () => setAll(view));
  all.append(b);
}
document.getElementById('preview-controls').prepend(all);
function allViews() {
  all.hidden = !cmp?.marks.size;
  const shown = new Set([...(cmp?.marks.keys() ?? [])].map((id) => views.get(id) ?? 'after'));
  for (const b of all.children) b.setAttribute('aria-pressed', String(shown.size === 1 && shown.has(b.dataset.view)));
}

// What it's compared with: if it's a preview, the draft it was written from.
async function compareWith(library) {
  let from = null, wasName = '';
  for (const d of library?.documents ?? []) for (const v of d.variations) {
    if (v.drafts.some((x) => x.id === DOC) || v.preview?.id === DOC) docId = d.id;
    if (v.preview?.id === DOC) { from = v.preview.from; const n = v.drafts.findIndex((x) => x.id === from); wasName = n > 0 ? `Draft ${n}` : 'the original'; }
  }
  if (!from) { if (cmp) { cmp = null; views.clear(); draw(); } return; }
  if (cmp?.from === from) return;
  try {
    const was = await invoke('diagram_read', { id: from });
    cmp = { ...compareDiagrams(was, diagram), was, now: diagram, wasName, from };
    views.clear();
  } catch (error) {
    console.log(`not compared: ${error?.message ?? error}`);
    cmp = null;
  }
  draw();
}
listen('library-changed', ({ payload }) => { if (diagram) compareWith(payload.library); });

// --- For the tab's threads ---------------------------------------------------------------------------------

// (Suggestions on passages aren't for diagrams: src/reading.rs says so before asking.)
listen('card-ask', ({ payload }) => {
  if (payload.view !== VIEW) return;
  invoke('card_answer', { id: payload.id, said: { problem: 'suggestions aren’t for diagrams' } });
});

// Where it was looked at, kept with the documents', by which they're sorted: pdf.js.
let placing = 0;
function keepPlace() {
  clearTimeout(placing);
  placing = setTimeout(() => {
    const places = { ...kept('pdf-places', {}), [DOC]: { zoom, x: spot?.x, y: spot?.y, at: Date.now() } };
    try { localStorage.setItem('pdf-places', JSON.stringify(Object.fromEntries(Object.entries(places).sort((a, b) => b[1].at - a[1].at).slice(0, 100)))); } catch {}
  }, 400);
}

// Words in place of a drawing, at the top left.
function said(words) {
  page.replaceChildren(el('p', 'empty', words));
  page.style.transform = 'translate(24px, 24px)';
}
async function open() {
  try {
    diagram = await invoke('diagram_read', { id: DOC });
    const place = kept('pdf-places', {})[DOC];
    if (place?.zoom) zoom = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], place.zoom));
    if (isEmpty(diagram)) return said('There’s nothing in this one yet: ask your AI, in a thread, to draw it.');
    // (Drawn once, where it was left.)
    spot = null;
    page.style.visibility = 'hidden';
    await compareWith(await invoke('library').catch(() => null));
    if (!cmp) draw();
    startAt(place);
    page.style.visibility = '';
    scroll.focus({ preventScroll: true });
  } catch (error) {
    said(`This can’t be shown: ${error?.message ?? error}`);
  }
}
tellState();
addEventListener('pageshow', (event) => { if (event.persisted) tellState(); });
const opened = open().then(tellState);

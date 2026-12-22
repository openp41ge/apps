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
  const { left, top } = { left: scroll.scrollLeft, top: scroll.scrollTop };
  try {
    const drawn = drawDiagram(diagram, { cmp: cmp && { ...cmp, views }, onView: setView, folded: folds(), onFold: fold });
    page.replaceChildren(drawn.el);
    showKey(drawn.key);
  } catch (error) {
    page.replaceChildren(el('p', 'empty', `This can’t be drawn: ${error?.message ?? error}`));
    keyEl.hidden = true;
  }
  scroll.scrollLeft = left;
  scroll.scrollTop = top;
  allViews();
}
function showKey(items) {
  keyEl.replaceChildren(el('h2', '', 'Key'), ...items.map(([kind, words]) => {
    const row = el('div', 'item'), sw = el('span', `sw k-${kind}`), i = el('i');
    if (kind === 'words') i.append(el('del', '', 'was'), ' ', el('ins', '', 'now'));
    sw.append(i);
    row.append(sw, el('span', '', words));
    return row;
  }));
  keyEl.hidden = !items.length;
  // (Room under the drawing, so it can be scrolled clear of the key.)
  page.style.setProperty('--below', `${keyEl.hidden ? 40 : keyEl.offsetHeight + 28}px`);
  fade();
}
const fade = () => keyEl.classList.toggle('more', keyEl.scrollHeight > keyEl.clientHeight + 1 && keyEl.scrollTop + keyEl.clientHeight < keyEl.scrollHeight - 1);
keyEl.addEventListener('scroll', fade, { passive: true });
new ResizeObserver(fade).observe(keyEl);

// --- Zoom and drafts -------------------------------------------------------------------------------------

let zoom = 1;
function tellState() {
  bar.update({ zoom, pages: 1, layout: 'single' });
  emitTo('main', 'pdf-state', { view: VIEW, zoom, pages: 1, layout: 'single' });
}
function zoomTo(next) {
  next = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], next));
  if (Math.abs(next - zoom) < 1e-3) return;
  // (What's in the middle stays there.)
  const ratio = next / zoom, mx = scroll.scrollLeft + scroll.clientWidth / 2, my = scroll.scrollTop + scroll.clientHeight / 2;
  zoom = next;
  document.documentElement.style.setProperty('--zoom', zoom);
  scroll.scrollLeft = mx * ratio - scroll.clientWidth / 2;
  scroll.scrollTop = my * ratio - scroll.clientHeight / 2;
  tellState();
  keepPlace();
}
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
    const places = { ...kept('pdf-places', {}), [DOC]: { zoom, top: scroll.scrollTop, left: scroll.scrollLeft, at: Date.now() } };
    try { localStorage.setItem('pdf-places', JSON.stringify(Object.fromEntries(Object.entries(places).sort((a, b) => b[1].at - a[1].at).slice(0, 100)))); } catch {}
  }, 400);
}
scroll.addEventListener('scroll', keepPlace, { passive: true });

async function open() {
  try {
    diagram = await invoke('diagram_read', { id: DOC });
    const place = kept('pdf-places', {})[DOC];
    if (place?.zoom) { zoom = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], place.zoom)); document.documentElement.style.setProperty('--zoom', zoom); }
    if (isEmpty(diagram)) { page.replaceChildren(el('p', 'empty', 'There’s nothing in this one yet: ask your AI, in a thread, to draw it.')); return; }
    await compareWith(await invoke('library').catch(() => null));
    if (!cmp) draw();
    scroll.focus({ preventScroll: true });
    scroll.scrollTop = place?.top ?? 0;
    scroll.scrollLeft = place?.left ?? 0;
  } catch (error) {
    page.replaceChildren(el('p', 'empty', `This can’t be shown: ${error?.message ?? error}`));
  }
}
tellState();
addEventListener('pageshow', (event) => { if (event.persisted) tellState(); });
const opened = open().then(tellState);

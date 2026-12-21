// A table card's page: see table.html. The table is one of the library's documents (src/table.rs),
// drawn by table-draw.js. It's read here, not changed: the AI writes its next draft, and the row along
// the bottom has its drafts, as Markdown's does (the user's choice, 2026-12-20).
import { ask } from './ask.js';
import { createDocBar } from './doc-bar.js';
import { createFind, patternFor } from './find.js';
import { createSteps } from './compare-steps.js';
import { drawCompared, drawTable } from './table-draw.js';
import { pinches, ZOOMS, zoomIn, zoomOut } from './zoom.js';

const { invoke } = window.__TAURI__.core;
const { emitTo, listen } = window.__TAURI__.event;
const VIEW = window.__TAURI__.webview.getCurrentWebview().label;
const at = new URLSearchParams(location.search), DOC = at.get('doc');
const scroll = document.getElementById('scroll'), page = document.getElementById('page');
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const kept = (key, usual) => { try { return JSON.parse(localStorage.getItem(key)) ?? usual; } catch { return usual; } };

// --- Its tables ------------------------------------------------------------------------------------------

// The rows' names of the tables a table's link columns go to, by the tables' ids: each its newest
// draft the user's accepted (as src/library.rs's table_of reads it).
async function namesFor(t) {
  const tables = [...new Set((t.columns ?? []).filter((c) => c.type === 'link' && c.table).map((c) => c.table))];
  if (!tables.length) return new Map();
  const library = await invoke('library').catch(() => null);
  return new Map(await Promise.all(tables.map(async (id) => {
    const doc = library?.documents.find((d) => d.id === id && d.kind === 'table'), last = doc?.variations[0].drafts.at(-1)?.id;
    const other = last && await invoke('table_read', { id: last }).catch(() => null);
    const first = other?.columns?.[0]?.id;
    return [id, other ? new Map(other.rows.map((r) => [r.id, r.cells?.[first] == null ? '' : `${r.cells[first]}`])) : null];
  })));
}
// A row a link goes to: its table, opened (`openp41ge://card/…`, as a link in the AI's replies).
const goTo = (table) => emitTo('main', 'address-open', { url: `openp41ge://card/${table}`, card: null });

// --- Find ------------------------------------------------------------------------------------------------

let cells = []; // [td], in order
let query = '', found = [], current = -1;
function find(words) {
  query = words.trim();
  const pattern = patternFor(query);
  for (const td of page.querySelectorAll('.found')) td.classList.remove('found', 'current');
  found = pattern ? cells.filter((td) => { pattern.lastIndex = 0; return pattern.test(td.textContent); }) : [];
  for (const td of found) td.classList.add('found');
  const top = scroll.getBoundingClientRect().top;
  if (found.length) showFound(Math.max(0, found.findIndex((td) => td.getBoundingClientRect().bottom > top))); else { current = -1; finder.count(query, 0, -1, true); }
}
function showFound(i) {
  found[current]?.classList.remove('current');
  current = i;
  found[i].classList.add('current');
  finder.count(query, found.length, current, true);
  found[i].scrollIntoView({ block: 'center', inline: 'nearest' });
}
const step = (by) => { if (found.length) showFound((current + by + found.length) % found.length); };
const finder = createFind({ room: () => scroll.clientHeight, find, query: () => query, step, done: () => scroll.focus({ preventScroll: true }) });

// --- Zoom and drafts -------------------------------------------------------------------------------------

let zoom = 1, comparing = false;
function tellState() {
  bar.update({ zoom, pages: 1, layout: 'single' });
  emitTo('main', 'pdf-state', { view: VIEW, zoom, pages: 1, layout: 'single' });
}
function zoomTo(next) {
  next = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], next));
  if (Math.abs(next - zoom) < 1e-3) return;
  // (What's at the top left stays there.)
  const on = comparing ? compareEl : scroll, ratio = next / zoom;
  zoom = next;
  document.documentElement.style.setProperty('--zoom', zoom);
  on.scrollTop *= ratio;
  on.scrollLeft *= ratio;
  steps.draw();
  tellState();
  keepPlace();
}
const acts = { 'zoom-in': () => zoomTo(zoomIn(zoom)), 'zoom-out': () => zoomTo(zoomOut(zoom)), 'zoom-reset': () => zoomTo(1), find: () => { if (comparing) showCompare(null); finder.open(); } };
const act = (name) => acts[name]?.();
const compareEl = document.getElementById('compare');
for (const on of [scroll, compareEl]) pinches(on, () => zoom, zoomTo);

// A draft preview, compared with the draft it was written from, in one table.
const steps = createSteps({ el: compareEl, track: document.getElementById('changes') });
new ResizeObserver(() => steps.draw()).observe(compareEl);
let ticket = 0;
async function compareDrafts(before, after) {
  const mine = ++ticket, sheet = el('div', 'grid-page'), head = steps.begin(before.name, after.name);
  steps.clear();
  compareEl.replaceChildren(sheet, head);
  compareEl.scrollTop = 0;
  try {
    const [was, now] = await Promise.all([before.id, after.id].map((id) => invoke('table_read', { id })));
    const names = await namesFor({ columns: [...(was.columns ?? []), ...(now.columns ?? [])] });
    if (mine !== ticket) return;
    const { table, changes } = drawCompared(was, now, names);
    sheet.append(table);
    steps.found(changes, 'No changes');
  } catch (error) {
    if (mine === ticket) steps.failed();
    console.log(`not compared: ${error?.message ?? error}`);
  }
}
function showCompare(both) {
  comparing = !!both;
  if (both) finder.close();
  document.body.classList.toggle('comparing', comparing);
  if (both) { compareDrafts(...both); compareEl.focus({ preventScroll: true }); } else { ticket++; steps.clear(); compareEl.replaceChildren(); scroll.focus({ preventScroll: true }); }
  bar.update({ zoom, pages: 1, layout: 'single' });
}
const bar = createDocBar({ draft: DOC, variation: at.get('variation'), act, goTo: goToDraft, compare: (before, after) => showCompare(comparing ? null : [before, after]), comparing: () => comparing, ask, openSuggestion: () => {} });
// Another draft, in this one's place: note.js's does the same.
function goToDraft({ name, doc, variation }, same = false) {
  const places = kept('pdf-places', {});
  if (places[DOC] && !places[doc]) localStorage.setItem('pdf-places', JSON.stringify({ ...places, [doc]: { ...places[DOC], at: Date.now() } }));
  location.replace(`table.html?${new URLSearchParams({ name, doc, variation, ...(same && comparing && { compare: 1 }) })}`);
}
listen('pdf-act', ({ payload }) => { if (payload.view === VIEW) act(payload.action); });
addEventListener('keydown', (e) => {
  if (document.querySelector('dialog[open]')) return;
  if (e.key === 'Escape' && !finder.el.hidden) { e.preventDefault(); return finder.close(); }
  if (e.key === 'Escape' && comparing) { e.preventDefault(); return showCompare(null); }
  if (!e.metaKey || e.ctrlKey || e.altKey) return;
  const does = { f: () => act('find'), g: () => (finder.el.hidden ? act('find') : step(e.shiftKey ? -1 : 1)), '=': () => act('zoom-in'), '+': () => act('zoom-in'), '-': () => act('zoom-out'), 0: () => act('zoom-reset') }[e.key.toLowerCase()];
  if (!does) return;
  e.preventDefault();
  does();
});
// What's waiting for the user here, from their tab's signal: the draft preview.
listen('show-waiting', async ({ payload }) => {
  if (payload.view !== VIEW) return;
  await opened;
  if (!document.getElementById('to-preview').hidden) document.getElementById('to-preview').click();
});

// --- For the tab's threads ---------------------------------------------------------------------------------

// (Suggestions on passages aren't for tables: src/reading.rs says so before asking.)
listen('card-ask', async ({ payload }) => {
  if (payload.view !== VIEW) return;
  invoke('card_answer', { id: payload.id, said: { problem: 'suggestions aren’t for tables yet' } });
});

// Where it was read to, kept with the documents', by which they're sorted: pdf.js.
let placing = 0;
function keepPlace() {
  clearTimeout(placing);
  placing = setTimeout(() => {
    const all = { ...kept('pdf-places', {}), [DOC]: { zoom, top: scroll.scrollTop, left: scroll.scrollLeft, at: Date.now() } };
    try { localStorage.setItem('pdf-places', JSON.stringify(Object.fromEntries(Object.entries(all).sort((a, b) => b[1].at - a[1].at).slice(0, 100)))); } catch {}
  }, 400);
}
scroll.addEventListener('scroll', keepPlace, { passive: true });
scroll.tabIndex = -1; // (for the keys that scroll)

async function open() {
  try {
    const t = await invoke('table_read', { id: DOC });
    if (!t.columns.length) page.append(el('p', 'empty', 'There’s nothing in this one yet.'));
    else {
      page.append(drawTable(t, await namesFor(t), goTo));
      cells = [...page.querySelectorAll('td')];
    }
    const place = kept('pdf-places', {})[DOC];
    if (place?.zoom) { zoom = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], place.zoom)); document.documentElement.style.setProperty('--zoom', zoom); }
    scroll.focus({ preventScroll: true });
    scroll.scrollTop = place?.top ?? 0;
    scroll.scrollLeft = place?.left ?? 0;
    keepPlace();
  } catch (error) {
    page.append(el('p', 'empty', `This can’t be shown: ${error}`));
  }
}
tellState();
// (Gone back to, as it was left: the window's page is told again.)
addEventListener('pageshow', (event) => { if (event.persisted) tellState(); });
const opened = open().then(tellState);

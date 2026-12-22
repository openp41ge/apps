// A table card's page: see table.html. The table is one of the library's documents (src/table.rs),
// drawn by table-draw.js. It's read here, not changed: the AI writes its next draft, and the row along
// the bottom has its drafts, as Markdown's does (the user's choice, 2026-12-20).
import { ask } from './ask.js';
import { createDocBar } from './doc-bar.js';
import { createFind, patternFor } from './find.js';
import { createSteps } from './compare-steps.js';
import { BUBBLE, CARD, longPress } from './press.js';
import { asWords, boardMove, cellWords, drawBoard, drawCompared, inOrder, outlineOf, sortedRows } from './table-draw.js';
import { editCell } from './table-edit.js';
import { gridOf } from './table-grid.js';
import { pinches, ZOOMS, zoomIn, zoomOut } from './zoom.js';

const { invoke } = window.__TAURI__.core;
const { emit, emitTo, listen } = window.__TAURI__.event;
const VIEW = window.__TAURI__.webview.getCurrentWebview().label;
const at = new URLSearchParams(location.search), NAME = at.get('name') || 'Table';
let DOC = at.get('doc'); // (another, once it's changed by hand: switchTo)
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

// Found in the table's words, not what's drawn, as only the rows in sight are (table-grid.js); marked as
// they're drawn. (On the board, only what its cards show.)
let query = '', found = [], current = -1, foundKeys = new Set(); // found: [{ row, column }], in order
let tableWords = null; // the whole table as words, once Find needs them
const keyOf = ({ row, column }) => `${row}\n${column}`;
function find(words) {
  query = words.trim();
  const pattern = patternFor(query);
  if (pattern && table && !tableWords) tableWords = asWords(seen, names);
  found = [];
  if (pattern && tableWords) for (const r of tableWords.rows) for (const c of tableWords.columns) { pattern.lastIndex = 0; if (r.cells[c.id] && pattern.test(r.cells[c.id])) found.push({ row: r.id, column: c.id }); }
  if (!grid) found = found.filter(tdOf);
  foundKeys = new Set(found.map(keyOf));
  current = -1;
  paintFound();
  if (!found.length) return finder.count(query, 0, -1, true);
  // (The first in sight, or after it.)
  const top = scroll.getBoundingClientRect().top, first = grid?.firstInSight();
  const next = grid ? found.findIndex((p) => grid.placeOf(p.row) >= first) : found.findIndex((p) => tdOf(p).getBoundingClientRect().bottom > top);
  showFound(Math.max(0, next));
}
function paintFound() {
  const now = found[current] && keyOf(found[current]);
  for (const td of page.querySelectorAll('[data-row][data-col]')) {
    const key = keyOf({ row: td.dataset.row, column: td.dataset.col });
    td.classList.toggle('found', foundKeys.has(key));
    td.classList.toggle('current', key === now);
  }
}
function showFound(i) {
  current = i;
  finder.count(query, found.length, current, true);
  reveal(found[i]);
  paintFound();
}
const step = (by) => { if (found.length) showFound((current + by + found.length) % found.length); };
const finder = createFind({ room: () => scroll.clientHeight, find, query: () => query, step, done: () => scroll.focus({ preventScroll: true }) });

// --- Zoom and drafts -------------------------------------------------------------------------------------

let zoom = 1, comparing = false;
// As a table, or a board grouped by one of its choice columns (`by`): which, kept in its address, so its
// other drafts open the same way; the column its lanes are, kept for the table on this Mac (as its
// sort and its columns' widths are), whichever card shows it (the user's choice, 2026-12-22).
let layout = at.get('layout') === 'board' ? 'board' : 'single', by = at.get('by');
// Sorted by a column, as a table (not on the board), as it's shown only: the user's, by its head's
// menu (the user's choice, 2026-12-22).
let sort = at.get('sort'), dir = at.get('dir') === 'desc' ? 'desc' : 'asc';
let seen = null; // the table as it's shown: sorted, if it is
const choices = () => (table?.columns ?? []).filter((c) => c.type === 'choice');
function tellState() {
  bar.update({ zoom, pages: 1, layout, board: choices().length > 0 });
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
  if (!comparing) grid?.render(true);
  steps.draw();
  tellState();
  keepPlace();
}
const acts = { 'layout-board': () => showLayout('board'), 'layout-single': () => showLayout('single'), 'zoom-in': () => zoomTo(zoomIn(zoom)), 'zoom-out': () => zoomTo(zoomOut(zoom)), 'zoom-reset': () => zoomTo(1), find: () => { if (comparing) showCompare(null); finder.open(); } };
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
  tellState();
}
const bar = createDocBar({ draft: DOC, variation: at.get('variation'), act, goTo: goToDraft, compare: (before, after) => showCompare(comparing ? null : [before, after]), comparing: () => comparing, ask, openSuggestion: () => {} });
// Another draft, in this one's place: note.js's does the same.
function goToDraft({ name, doc, variation }, same = false) {
  // (The draft the user's change went into: this page shows it as it is.)
  if (same && (saving || mine.has(doc))) return switchTo(doc);
  const places = kept('pdf-places', {});
  if (places[DOC] && !places[doc]) localStorage.setItem('pdf-places', JSON.stringify({ ...places, [doc]: { ...places[DOC], at: Date.now() } }));
  location.replace(`table.html?${new URLSearchParams({ name, doc, variation, ...(layout === 'board' && { layout }), ...(same && comparing && { compare: 1 }) })}`);
}
listen('pdf-act', ({ payload }) => { if (payload.view === VIEW) act(payload.action); });
addEventListener('keydown', (e) => {
  if (document.querySelector('dialog[open]')) return;
  if (e.key === 'Escape' && !finder.el.hidden) { e.preventDefault(); return finder.close(); }
  if (e.key === 'Escape' && comparing) { e.preventDefault(); return showCompare(null); }
  if (e.key === 'Escape' && selected.length) { e.preventDefault(); return select([]); }
  if (e.metaKey && e.key.toLowerCase() === 'c' && selected.length && !e.target.closest?.('input, textarea') && !getSelection().toString()) { e.preventDefault(); return copySelected(); }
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

// --- Threads on cells -----------------------------------------------------------------------------------
// A long press on a cell begins a thread about it, as on a PDF's words (the user's choice, 2026-12-21,
// as SmartSpec's); its card, while its first message is written, adds cells or takes them out
// (cells.js). Cells with threads are tinted, with a button at the first that opens it.

const NS = 'http://www.w3.org/2000/svg';
let ABOUT = `table:${DOC}`;
let table = null, names = null; // the table drawn, and its links' rows' names
let picked = null; // the cells picked, until they're asked about: [{ row, column }]
let threads = [], shown = new Set(); // [{ id, title, parts }], and those with a card in this tab
let asked = null; // what was last opened: { parts, thread }
const marks = el('div', 'marks');
// (A cell: in the table, its td; on the board, its place in its row's card, if it's shown there.)
const tdOf = ({ row, column }) => page.querySelector(`[data-row="${CSS.escape(row)}"][data-col="${CSS.escape(column)}"]`);
// A cell brought into sight: in the table, its row drawn first if it isn't.
function reveal(part, behavior = 'auto') {
  if (grid && !tdOf(part)) grid.reveal(part.row);
  tdOf(part)?.scrollIntoView({ block: 'center', inline: 'nearest', behavior });
}
// The rows round some cells, as words, for the thread's card to show them among (no more than some, of a long table).
const AROUND = 40;
function wordsRound(parts) {
  const places = parts.map((p) => seen.rows.findIndex((r) => r.id === p.row)).filter((i) => i >= 0);
  return asWords(seen, names, Math.min(...places) - AROUND, Math.max(...places) + AROUND + 1);
}
let outlined = new Set(); // (what was last outlined)
function mark() {
  const grid = page.querySelector('table');
  for (const td of page.querySelectorAll('.threaded, .picked')) td.classList.remove('threaded', 'picked', 'shown');
  if (!table) return marks.replaceChildren();
  const box = page.getBoundingClientRect(), all = [], taken = [];
  // (On the board, the cells are filled in, with no line round them: they're apart.)
  const outline = (tds, className) => {
    if (!grid) return '';
    const on = new Set(tds), svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('class', `outline ${className}`);
    svg.setAttribute('width', String(box.width));
    svg.setAttribute('height', String(box.height));
    svg.innerHTML = `<path d="${outlineOf(grid, (td) => on.has(td), box)}"/>`;
    return svg;
  };
  for (const t of threads) {
    const tds = t.parts.map(tdOf).filter(Boolean);
    if (!tds.length) continue;
    const open = shown.has(t.id);
    for (const td of tds) td.classList.add('threaded', ...(open ? ['shown'] : []));
    if (open) all.push(outline(tds, 'shown'));
    // On its first cell's top right corner, in the cells' padding, clear of any other there.
    const r = tdOf(t.parts[0])?.getBoundingClientRect() ?? tds[0].getBoundingClientRect(), size = 16;
    // (Kept inside the page, which would otherwise scroll further for it.)
    const spot = { left: Math.min(r.right - box.left - size / 2, box.width - size - 1), top: Math.max(0, r.top - box.top - size / 2) };
    while (taken.some((o) => Math.abs(o.left - spot.left) < size && Math.abs(o.top - spot.top) < size)) spot.top += size + 3;
    taken.push(spot);
    const button = el('button', `to-thread${open ? ' shown' : ''}`);
    Object.assign(button, { type: 'button', innerHTML: BUBBLE, title: `Open the thread: ${t.title}` });
    Object.assign(button.style, { left: `${spot.left}px`, top: `${spot.top}px`, width: `${size}px`, height: `${size}px` });
    button.addEventListener('click', () => { openThread(t.parts, t.id); emitTo('main', 'passage-let-go', { view: VIEW }); });
    all.push(button);
    // The cards made from it, under it, each opening its own.
    for (const c of t.cards) {
      spot.top += size + 3;
      taken.push({ ...spot });
      const card = el('button', 'to-card');
      Object.assign(card, { type: 'button', innerHTML: CARD, title: `Open the card: ${c.title}` });
      Object.assign(card.style, { left: `${spot.left}px`, top: `${spot.top}px`, width: `${size}px`, height: `${size}px` });
      card.addEventListener('click', () => emitTo('main', 'draft-open', { doc: c.doc }));
      all.push(card);
    }
  }
  // (Faded in when they change, not each time they're drawn again, as it scrolls.)
  for (const these of [picked, selected.length && selected]) {
    if (!these) continue;
    const tds = these.map(tdOf).filter(Boolean);
    for (const td of tds) td.classList.add('picked');
    all.push(outline(tds, outlined.has(these) ? 'picked still' : 'picked'));
  }
  outlined = new Set([picked, selected]);
  marks.replaceChildren(...all.filter(Boolean));
}
new ResizeObserver(mark).observe(page);
const showPicked = (parts) => { picked = parts; mark(); };

// Cells picked by hand, as a spreadsheet's (the user's choices, 2026-12-22): a click picks one, ⌘-click
// adds one or takes it out, dragging picks those it goes over (with ⌘, adds or takes them out, as the
// first was). A long press on them begins a thread about them all, as on words highlighted on a PDF;
// Escape lets them go; ⌘C copies them, a row a line; Delete empties them. One picked is typed in: by
// typing, which takes the place of what's there, or Enter, a double click or a click on it again, which
// change it; the arrows and Tab pick another.
let selected = []; // [{ row, column }], in the order they're read
const keyIn = (list, { row, column }) => list.some((p) => p.row === row && p.column === column);
function select(parts) { selected = parts.length ? inOrder(parts, seen) : []; mark(); } // (inOrder needs only their ids)
function copySelected() {
  const words = asWords({ ...seen, rows: seen.rows.filter((r) => selected.some((p) => p.row === r.id)) }, names);
  const columns = words.columns.filter((c) => selected.some((p) => p.column === c.id));
  const lines = words.rows.map((r) => columns.map((c) => (keyIn(selected, { row: r.id, column: c.id }) ? r.cells[c.id].replace(/[\t\n]+/g, ' ') : '')).join('\t'));
  navigator.clipboard.writeText(lines.join('\n')).catch(() => {});
}
const cellAt = (x, y) => document.elementFromPoint(x, y)?.closest?.('td[data-row][data-col]');
const partOf = (td) => ({ row: td.dataset.row, column: td.dataset.col });
scroll.addEventListener('pointerdown', (down) => {
  if (!grid || comparing || down.button !== 0 || down.shiftKey || down.altKey || down.ctrlKey || down.target.closest?.('button, a, .cell-editor, .cell-menu')) return;
  const first = down.target.closest?.('td[data-row][data-col]');
  if (!first) return;
  down.preventDefault(); // (not selecting its words)
  const toggling = down.metaKey, was = selected;
  let adding = null;
  const apply = (td) => {
    if (!td) return;
    const part = partOf(td), has = keyIn(selected, part);
    if (adding && !has) select([...selected, part]);
    if (!adding && has) select(selected.filter((p) => p.row !== part.row || p.column !== part.column));
  };
  const move = (e) => {
    if (adding === null) {
      if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < 5) return;
      if (toggling) adding = !keyIn(selected, partOf(first)); else { adding = true; select([]); }
      apply(first);
    }
    apply(cellAt(e.clientX, e.clientY));
    const box = scroll.getBoundingClientRect();
    scroll.scrollBy(e.clientX > box.right - 30 ? 10 : e.clientX < box.left + 30 ? -10 : 0, e.clientY > box.bottom - 30 ? 10 : e.clientY < box.top + 50 ? -10 : 0);
  };
  const up = (e) => {
    removeEventListener('pointermove', move, true);
    removeEventListener('pointerup', up, true);
    removeEventListener('pointercancel', up, true);
    // (A click, not a press held for a thread.)
    if (adding !== null || pressHeld() || e.type === 'pointercancel') return;
    const part = partOf(first);
    if (toggling) { adding = !keyIn(selected, part); return apply(first); }
    const again = was.length === 1 && keyIn(was, part);
    select([part]);
    if (down.target.closest?.('.box')) return toggleCheck(part);
    if (again) startEdit(part);
  };
  addEventListener('pointermove', move, true);
  addEventListener('pointerup', up, true);
  addEventListener('pointercancel', up, true);
});
// (A click anywhere else on the card lets them go, as Notion's do: a head too, and the row along the
// bottom.)
addEventListener('pointerdown', (e) => {
  if (selected.length && !e.target.closest?.('td[data-row][data-col], .cell-editor, .cell-menu, .to-thread')) select([]);
}, true);
scroll.addEventListener('dblclick', (e) => {
  const td = grid && e.target.closest?.('td[data-row][data-col]');
  if (td && !e.target.closest?.('.box, button')) { select([partOf(td)]); startEdit(partOf(td)); }
});
// The keys, for the cells picked (the editor has its own).
addEventListener('keydown', (e) => {
  if (!grid || comparing || editing || !selected.length || e.ctrlKey || e.altKey || e.target.closest?.('input, textarea, select, dialog')) return;
  const [one] = selected;
  const go = (dr, dc) => {
    const r = seen.rows.findIndex((x) => x.id === one.row) + dr, c = seen.columns.findIndex((x) => x.id === one.column) + dc;
    const row = seen.rows[Math.max(0, Math.min(seen.rows.length - 1, r))], column = seen.columns[Math.max(0, Math.min(seen.columns.length - 1, c))];
    const part = { row: row.id, column: column.id };
    select([part]);
    reveal(part);
  };
  if (e.metaKey) return;
  const moves = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1], Tab: [0, e.shiftKey ? -1 : 1] };
  if (moves[e.key]) { e.preventDefault(); return go(...moves[e.key]); }
  if (e.key === 'Backspace' || e.key === 'Delete') { e.preventDefault(); return empty(selected); }
  if (selected.length !== 1) return;
  if (e.key === 'Enter') { e.preventDefault(); return startEdit(one); }
  if (e.key.length === 1 && e.key !== ' ') { e.preventDefault(); return startEdit(one, e.key); }
  if (e.key === ' ' && columnOf(one)?.type === 'check') { e.preventDefault(); toggleCheck(one); }
});

// --- Typed in by hand ----------------------------------------------------------------------------------
// (The user's choice, 2026-12-22: "i am expecting to be able to manually edit these if needed", in
// place of 2026-12-20's, that only the AI changes a table.) Each change is made to the newest draft as
// soon as it's made, as a board's moves are (library.rs's table_by_hand), changes one soon after
// another going into the same draft; a new one is shown here without opening the page again.

let editing = null, saving = 0;
const mine = new Set(); // (drafts the user's changes went into)
const columnOf = ({ column }) => table?.columns.find((c) => c.id === column);
const rowOf = ({ row }) => table?.rows.find((r) => r.id === row);
const nameOf = (row) => `${row?.cells?.[table.columns[0].id] ?? ''}`.trim() || 'Untitled';
async function byHand(changes, summary) {
  if (!newest) { say('Only the newest draft can be changed: switch to it first.'); return false; }
  saving++;
  try {
    const id = await invoke('table_by_hand', { draft: DOC, variation: at.get('variation'), changes, summary });
    mine.add(id);
    switchTo(id);
    return true;
  } catch (error) { say(`${error}`); return false; } finally { saving--; }
}
function switchTo(id) {
  if (id === DOC) return;
  const places = kept('pdf-places', {});
  if (places[DOC]) localStorage.setItem('pdf-places', JSON.stringify({ ...places, [id]: { ...places[DOC], at: Date.now() } }));
  DOC = id;
  ABOUT = `table:${id}`;
  const next = new URLSearchParams(location.search);
  next.set('doc', id);
  history.replaceState(null, '', `table.html?${next}`);
  bar.moveTo(id);
  findThreads();
}
// What's typed, as the table keeps it (table.rs checks it again).
function valueOf(column, typed) {
  const v = `${typed ?? ''}`.trim();
  if (!v) return null;
  if (column.type === 'number') { const n = Number(v.replace(/,/g, '')); return Number.isFinite(n) ? n : v; }
  return column.type === 'text' ? `${typed}` : v;
}
// Changes to cells, made: kept here once they're saved, and drawn again.
async function setCells(sets, summary) {
  const changes = sets.map(({ row, column, value }) => ({ do: 'set', row, column, value }));
  if (!(await byHand(changes, summary))) return false;
  for (const { row, column, value } of sets) {
    const r = rowOf({ row });
    if (!r) continue;
    r.cells ??= {};
    if (value == null) delete r.cells[column]; else r.cells[column] = value;
  }
  tableWords = null;
  if (grid) grid.refresh(); else draw();
  return true;
}
function startEdit(part, typed = null) {
  const column = columnOf(part), row = rowOf(part);
  if (!column || !row || editing) return;
  if (column.type === 'check') return toggleCheck(part);
  if (column.type === 'link') return say('Links to other tables are your AI’s to set.');
  if (!newest) return say('Only the newest draft can be changed: switch to it first.');
  reveal(part);
  const td = tdOf(part);
  if (!td) return;
  const was = row.cells?.[column.id] ?? null;
  editing = editCell({
    td, column, value: was, page, typed,
    done: async (typedNow, how) => {
      editing = null;
      if (typedNow !== undefined) {
        const value = valueOf(column, typedNow);
        if (column.type === 'number' && typeof value === 'string') return say(`“${value}” isn’t a number, so ${column.name} wasn’t changed.`);
        if (value !== was && !(value == null && was == null)) await setCells([{ ...part, value }], `Changed “${nameOf(row)}”: ${column.name}`);
      }
      if (how === 'enter' || how === 'tab' || how === 'back') {
        const r = seen.rows.findIndex((x) => x.id === part.row) + (how === 'enter' ? 1 : 0), c = seen.columns.findIndex((x) => x.id === part.column) + (how === 'tab' ? 1 : how === 'back' ? -1 : 0);
        const next = seen.rows[r] && seen.columns[c] ? { row: seen.rows[r].id, column: seen.columns[c].id } : part;
        select([next]);
        reveal(next);
      }
      if (how !== 'away') scroll.focus({ preventScroll: true });
    },
  });
}
function toggleCheck(part) {
  const row = rowOf(part), column = columnOf(part);
  if (!row || column?.type !== 'check') return;
  const value = !row.cells?.[column.id];
  setCells([{ ...part, value: value || null }], `${value ? 'Ticked' : 'Unticked'} “${nameOf(row)}”: ${column.name}`);
}
function empty(parts) {
  const sets = parts.filter((p) => { const v = rowOf(p)?.cells?.[p.column]; return v != null && v !== '' && v !== false; }).map((p) => ({ ...p, value: null }));
  if (!sets.length) return;
  setCells(sets, sets.length === 1 ? `Emptied “${nameOf(rowOf(sets[0]))}”: ${columnOf(sets[0]).name}` : `Emptied ${sets.length} cells`);
}

// A column's head, clicked: sorted by it, then the other way, then as the table has them. Its right
// edge, dragged: the column made wider or narrower, kept for the table (not a draft's: the user's own
// view of it).
let tableId = null; // (the table's own id, its drafts' widths kept by)
const kept_widths = () => (tableId && kept('table-widths', {})[tableId]) || {};
let resized = false;
scroll.addEventListener('pointerdown', (down) => {
  const grip = grid && down.button === 0 && down.target.closest?.('.grip');
  if (!grip) return;
  down.preventDefault();
  down.stopPropagation();
  const th = grip.parentElement, i = th.cellIndex, em = parseFloat(getComputedStyle(grid.table).fontSize), from = grid.widthOf(i);
  document.body.classList.add('resizing');
  const move = (e) => { resized = true; grid.setWidth(i, from + (e.clientX - down.clientX) / em); };
  const up = () => {
    removeEventListener('pointermove', move, true);
    removeEventListener('pointerup', up, true);
    document.body.classList.remove('resizing');
    setTimeout(() => { resized = false; });
    if (!tableId) return;
    const all = kept('table-widths', {});
    all[tableId] = { ...(all[tableId] ?? {}), [th.dataset.col]: +grid.widthOf(i).toFixed(2) };
    try { localStorage.setItem('table-widths', JSON.stringify(all)); } catch {}
    grid.refresh();
  };
  addEventListener('pointermove', move, true);
  addEventListener('pointerup', up, true);
}, true);
scroll.addEventListener('click', (e) => {
  const th = grid && !resized && !e.target.closest?.('.grip') && e.target.closest?.('th[data-col]');
  if (th) columnMenu(th);
});

// A column's menu, as Notion's (the user's choice, 2026-12-22): its sort; for a choice column, the
// board's lanes; and what it is (its name, type or options) asked of the AI, in a thread about it, as
// changing that's the AI's.
const SORTS = {
  number: ['1 → 9', '9 → 1'], date: ['Oldest first', 'Newest first'], check: ['Unticked first', 'Ticked first'],
  choice: ['In the options’ order', 'The options’ order, backwards'],
};
const COLUMN_AROUND = 200; // (the column's cells a thread's about, of a long table: its first so many)
let menu = null;
function columnMenu(th) {
  const column = columnOf({ column: th.dataset.col });
  if (!column) return;
  const was = menu;
  closeMenu();
  if (was?.dataset.col === column.id) return; // (clicked again: closed)
  menu = el('div', 'cell-menu column-menu');
  menu.dataset.col = column.id;
  menu.setAttribute('role', 'menu');
  const item = (words, does, on = false, className = '') => {
    const it = el('button', `cell-option${on ? ' on-now' : ''}${className ? ` ${className}` : ''}`, words);
    it.type = 'button';
    it.setAttribute('role', on ? 'menuitemradio' : 'menuitem');
    if (on) it.setAttribute('aria-checked', 'true');
    it.addEventListener('click', () => { closeMenu(); does(); });
    menu.append(it);
  };
  const [up, down] = SORTS[column.type] ?? ['A → Z', 'Z → A'];
  const sortBy = (to) => { sort = to && column.id; dir = to || 'asc'; draw(); remember(); };
  menu.append(el('div', 'menu-label', `Sort by ${column.name}`));
  item(up, () => sortBy('asc'), sort === column.id && dir === 'asc');
  item(down, () => sortBy('desc'), sort === column.id && dir === 'desc');
  if (sort) item('The table’s own order', () => sortBy(null), false, 'plain');
  if (column.type === 'choice') {
    menu.append(el('hr'));
    item('Board lanes by this column', () => { by = column.id; remember(); showLayout('board'); }, (choices().some((c) => c.id === by) ? by : choices()[0]?.id) === column.id);
  }
  menu.append(el('hr'));
  item('Ask your AI to change this column…', () => {
    // (Its cells, in the order shown, as a thread's about cells; of a long table, its first.)
    const parts = seen.rows.slice(0, COLUMN_AROUND).map((r) => ({ row: r.id, column: column.id }));
    if (parts.length) openThread(parts);
  });
  const r = th.getBoundingClientRect();
  menu.style.left = `${Math.max(4, Math.min(r.left, innerWidth - 240))}px`;
  menu.style.top = `${r.bottom + 2}px`;
  document.body.append(menu);
  menu.querySelector('button')?.focus({ preventScroll: true });
}
function closeMenu() { menu?.remove(); menu = null; }
addEventListener('pointerdown', (e) => { if (menu && !menu.contains(e.target) && !e.target.closest?.('th[data-col]')) closeMenu(); }, true);
addEventListener('keydown', (e) => {
  if (!menu) return;
  const items = [...menu.querySelectorAll('button')], at_ = items.indexOf(document.activeElement);
  if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); closeMenu(); scroll.focus({ preventScroll: true }); }
  else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); e.stopImmediatePropagation(); items[(at_ + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length]?.focus(); }
}, true);
scroll.addEventListener('scroll', closeMenu, { passive: true });
// (Clicked outside the page, as on the card's head above it, which is a view of its own: it's let go.)
addEventListener('blur', (e) => { if (e.target === window) closeMenu(); });
listen('head-touched', ({ payload }) => { if (payload.view !== VIEW) return; closeMenu(); editing?.close(); });

async function findThreads() {
  const all = await invoke('threads_about', { doc: ABOUT }).catch(() => []);
  threads = all.map((t) => ({ id: t.id, title: t.title, parts: (t.parts ?? []).filter((p) => p.row && p.column).map(({ row, column }) => ({ row, column })), cards: t.cards ?? [] })).filter((t) => t.parts.length);
  mark();
}
let finding = 0;
listen('thread', ({ payload }) => {
  if (payload.about?.doc !== ABOUT) return;
  const had = threads.find((t) => t.id === payload.id);
  if (!had || had.title !== payload.title) { clearTimeout(finding); finding = setTimeout(findThreads, 60); }
});
listen('thread-gone', ({ payload }) => { if (threads.some((t) => t.id === payload)) findThreads(); });
listen('threads-shown', ({ payload }) => { shown = new Set(payload.threads); mark(); });

// A thread about cells, in a card of its own beside them: the one they have, or a new one, given the
// rows round them so there they can be changed.
function openThread(parts, thread = null) {
  asked = { parts, thread };
  if (!thread) showPicked(parts);
  const places = parts.map(tdOf).filter(Boolean).map((td) => td.getBoundingClientRect());
  if (!places.length) return;
  const on = { left: Math.min(...places.map((r) => r.left)), right: Math.max(...places.map((r) => r.right)), top: Math.min(...places.map((r) => r.top)), bottom: Math.max(...places.map((r) => r.bottom)) };
  const words = !thread && wordsRound(parts);
  emitTo('main', 'passage-open', { suggestion: null, view: VIEW, wide: innerWidth, on, thread, title: threads.find((t) => t.id === thread)?.title,
    take: thread ? { thread } : { from: VIEW, about: { doc: ABOUT, kind: 'table', title: NAME, parts: parts.map(({ row, column }) => ({ row, column, text: cellWords(words, row, column) })) }, among: { cells: words } } });
}
const pressHeld = longPress({
  view: VIEW, on: scroll,
  can: (down) => !comparing && !!table && !editing && !down.target.closest?.('.to-thread, button, .grip, .box, .cell-editor, .cell-menu'),
  // (The cells picked, if it's on one of them.)
  highlighted: (x, y) => { const td = cellAt(x, y); return td && keyIn(selected, { row: td.dataset.row, column: td.dataset.col }) ? selected : null; },
  // (On a card of the board, what's pressed, or its name.)
  guess: (x, y, target) => {
    const td = target.closest?.('[data-row][data-col]') ?? target.closest?.('.row-card')?.querySelector('[data-col]');
    return td ? [{ row: td.dataset.row, column: td.dataset.col }] : null;
  },
  // (Cells picked begin a new thread; a cell with a thread opens that, the latest used.)
  picked: (parts, chosen) => {
    select([]);
    if (chosen) return openThread(parts);
    const [one] = parts, had = threads.find((t) => t.parts.some((p) => p.row === one.row && p.column === one.column));
    openThread(had ? had.parts : [one], had?.id);
  },
});
listen('passage-again', ({ payload }) => {
  if (payload.view !== VIEW || !asked) return;
  if (!asked.parts.some(tdOf)) reveal(asked.parts[0]);
  openThread(asked.parts, asked.thread);
});
listen('passage-moved', ({ payload }) => { if (payload.view === VIEW) showPicked(payload.parts.map(({ row, column }) => ({ row, column }))); });
listen('passage-done', ({ payload }) => { if (payload.view === VIEW) showPicked(null); });
// Asked from a thread's card: its cells shown, or another thread begun about them.
listen('passage-show', async ({ payload }) => {
  if (payload.doc !== ABOUT) return;
  await opened;
  const parts = threads.find((t) => t.id === payload.thread)?.parts ?? (payload.parts ?? []).map(({ row, column }) => ({ row, column })).filter((p) => table?.rows.some((r) => r.id === p.row) && table.columns.some((c) => c.id === p.column));
  if (!parts.length) return;
  emit('passage-here', { card: payload.card });
  if (comparing) showCompare(null);
  const [first] = inOrder(parts, seen);
  if (payload.another) { reveal(first); openThread(parts); return emitTo('main', 'passage-let-go', { view: VIEW }); }
  emitTo('main', 'card-front', { view: VIEW });
  reveal(first, 'smooth');
});

// --- The board ------------------------------------------------------------------------------------------
// Its cards can be dragged to another lane, or another place in theirs, by hand, as that's convenient,
// though moving them is mostly the AI's (the user's choice, 2026-12-21). A move is the next draft
// straight away (library.rs's table_by_hand), made to the newest draft only.

let newest = false; // whether this is its variation's newest draft, which changes by hand are made to
async function isNewest() {
  const library = await invoke('library').catch(() => null), variation = at.get('variation');
  tableId = library?.documents.find((d) => d.variations.some((v) => v.drafts.some((x) => x.id === DOC) || v.preview?.id === DOC))?.id ?? null;
  return !!library?.documents.some((d) => d.variations.some((v) => (!variation || v.id === variation) && v.drafts.at(-1)?.id === DOC));
}
// As a table, in a box the card's width at least, scrolled inside its edges, as Notion's (the user's
// choice, 2026-12-21), only its rows in sight drawn (table-grid.js).
let grid = null;
function draw() {
  if (layout === 'board' && !choices().some((c) => c.id === by)) by = choices()[0]?.id ?? null;
  if (!by) layout = 'single';
  const board = layout === 'board';
  page.classList.toggle('as-board', board);
  if (sort && !table.columns.some((c) => c.id === sort)) sort = null;
  seen = !board && sort ? { ...table, rows: sortedRows(table, sort, dir, names) } : table;
  tableWords = null;
  if (board) {
    // (Which column, said: another's picked in its head's menu, in the table.)
    const head = el('div', 'board-head');
    if (choices().length > 1) {
      head.append('Lanes by ', el('strong', '', choices().find((c) => c.id === by)?.name ?? ''));
      head.title = 'Another column can be picked in its menu, in the table: click its name';
    }
    grid = null;
    document.body.classList.remove('as-table');
    page.replaceChildren(...(head.childElementCount ? [head] : []), drawBoard(table, by, names, goTo), marks);
    mark();
  } else {
    grid = gridOf(seen, names, goTo, scroll, { zoom: () => zoom, drawn: () => { paintFound(); mark(); framed(); }, widths: kept_widths() });
    for (const th of grid.table.tHead.rows[0].cells) {
      const on = th.dataset.col === sort, name = th.querySelector('.name')?.textContent;
      th.classList.add('sorts');
      const grip = el('span', 'grip');
      grip.title = 'Drag to make the column wider or narrower';
      th.append(grip);
      th.title = `${name}: click for its menu`;
      if (on) { th.classList.add('sorted'); th.append(Object.assign(el('span', `arrow ${dir}`), { innerHTML: '<svg viewBox="0 0 12 12" aria-hidden="true"><path d="M6 2.5v7M3 6.5l3 3 3-3"/></svg>' })); }
    }
    document.body.classList.add('as-table');
    page.replaceChildren(grid.table, marks);
    grid.size();
    grid.render(true);
  }
  if (query) find(query);
}
// (Its layout in its address, for its next draft and the window's session; its lanes and sort for the
// table, on this Mac.)
function remember() {
  const next = new URLSearchParams(location.search);
  for (const key of ['layout', 'by', 'sort', 'dir']) next.delete(key);
  if (layout === 'board') next.set('layout', 'board');
  history.replaceState(null, '', `table.html?${next}`);
  if (!tableId) return;
  const all = kept('table-views', {});
  all[tableId] = { by, sort, dir };
  try { localStorage.setItem('table-views', JSON.stringify(all)); } catch {}
}
function recall() {
  const view = tableId && kept('table-views', {})[tableId];
  if (!view) return;
  if (view.by) by = view.by;
  sort = view.sort ?? null;
  dir = view.dir === 'desc' ? 'desc' : 'asc';
}
function showLayout(to) {
  if (!table || to === layout) return;
  if (comparing) showCompare(null);
  layout = to;
  draw();
  remember();
  tellState();
  scroll.scrollTo(0, 0);
}

// A card dragged: lifted once it's moved a little (a press held still is a thread's), a gap opening
// where it'd go.
const MOVE_AFTER = 5;
scroll.addEventListener('pointerdown', (down) => {
  const card = layout === 'board' && down.button === 0 && !down.target.closest?.('button, select') && down.target.closest?.('.row-card');
  if (!card) return;
  down.preventDefault(); // (not selecting its words)
  let lifted = null, gap = null, to = null;
  const move = (e) => {
    if (!lifted) {
      if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < MOVE_AFTER) return;
      if (!newest) return stop(), say('Only the newest draft can be changed by hand: switch to it first.');
      const r = card.getBoundingClientRect();
      lifted = card.cloneNode(true);
      lifted.classList.add('lifted');
      Object.assign(lifted.style, { width: `${r.width}px`, left: `${r.left}px`, top: `${r.top}px` });
      lifted.dataset.dx = down.clientX - r.left;
      lifted.dataset.dy = down.clientY - r.top;
      page.append(lifted); // (fixed, but among the page's styles)
      gap = el('div', 'gap');
      gap.style.height = `${r.height}px`;
      card.replaceWith(gap);
      document.body.classList.add('moving');
    }
    lifted.style.left = `${e.clientX - lifted.dataset.dx}px`;
    lifted.style.top = `${e.clientY - lifted.dataset.dy}px`;
    const lane = document.elementFromPoint(e.clientX, e.clientY)?.closest?.('.lane');
    if (!lane) return;
    const list = lane.querySelector('.cards'), others = [...list.querySelectorAll('.row-card')];
    const next = others.find((o) => { const r = o.getBoundingClientRect(); return e.clientY < r.top + r.height / 2; });
    if (next) list.insertBefore(gap, next); else list.append(gap);
    to = lane;
    // Near the edges, it scrolls.
    const box = scroll.getBoundingClientRect();
    scroll.scrollBy(e.clientX > box.right - 40 ? 12 : e.clientX < box.left + 40 ? -12 : 0, e.clientY > box.bottom - 40 ? 12 : e.clientY < box.top + 40 ? -12 : 0);
  };
  const stop = () => {
    removeEventListener('pointermove', move, true);
    removeEventListener('pointerup', up, true);
    removeEventListener('pointercancel', cancel, true);
  };
  const cancel = () => { stop(); if (lifted) { lifted.remove(); gap.replaceWith(card); document.body.classList.remove('moving'); } };
  const up = () => {
    stop();
    if (!lifted) return;
    lifted.remove();
    document.body.classList.remove('moving');
    const above = gap.previousElementSibling?.dataset.row ?? null, below = gap.nextElementSibling?.dataset.row ?? null;
    gap.replaceWith(card);
    const lane = to?.dataset.value ?? null;
    if (lane === null) return;
    const changes = boardMove(table, by, card.dataset.row, lane, above, below);
    if (!changes.length) return;
    // (Where it was put at once, then the new draft, which this card goes to.)
    for (const one of page.querySelectorAll('.lane')) one.querySelector('.count').textContent = one.querySelectorAll('.row-card').length;
    const name = card.querySelector('.title')?.textContent.trim() || 'Untitled', column = choices().find((c) => c.id === by);
    const summary = changes.some((c) => c.do === 'set') ? `Moved “${name}” to ${lane || `no ${column.name}`}` : `Moved “${name}”`;
    // (Read again once it's saved, rows having moved.)
    byHand(changes, summary).then(async (made) => {
      if (made) { table = await invoke('table_read', { id: DOC }).catch(() => table); tableWords = null; }
      draw();
    });
  };
  addEventListener('pointermove', move, true);
  addEventListener('pointerup', up, true);
  addEventListener('pointercancel', cancel, true);
});
// Something said for a moment, over the bottom of the page.
let saying = 0;
function say(words) {
  let note = document.getElementById('note');
  if (!note) { note = el('div'); note.id = 'note'; note.setAttribute('role', 'status'); document.body.append(note); }
  note.textContent = words;
  note.hidden = false;
  clearTimeout(saying);
  saying = setTimeout(() => { note.hidden = true; }, 4000);
}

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
scroll.addEventListener('scroll', () => { grid?.render(); if (grid) framed(); keepPlace(); }, { passive: true });
new ResizeObserver(() => { grid?.render(true); framed(); }).observe(scroll);
// The scrollbars' room, which the frame round the table stops short of (table.html).
function framed() {
  const box = document.getElementById('table-box');
  box.style.setProperty('--across', `${scroll.offsetHeight - scroll.clientHeight}px`);
  box.style.setProperty('--down', `${scroll.offsetWidth - scroll.clientWidth}px`);
  const { scrollLeft: x, scrollTop: y, scrollWidth: w, scrollHeight: h, clientWidth: cw, clientHeight: ch } = scroll;
  box.classList.toggle('cut-left', x > 1);
  box.classList.toggle('cut-right', x + cw < w - 1);
  box.classList.toggle('cut-top', y > 1);
  box.classList.toggle('cut-bottom', y + ch < h - 1);
}
scroll.tabIndex = -1; // (for the keys that scroll)

async function open() {
  try {
    const t = await invoke('table_read', { id: DOC });
    if (!t.columns.length) page.append(el('p', 'empty', 'There’s nothing in this one yet.'));
    else {
      names = await namesFor(t);
      table = t;
      newest = await isNewest();
      recall();
      draw();
      findThreads();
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

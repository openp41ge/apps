// The PDFs kept, or the Markdown (`?of=note`): see documents.html. Each has a card of its own, and
// folders of their own (the user's choice, 2026-12-21, in place of one document card for both). Nothing is chosen but by the user: each column waits
// for a click to show the next. What's kept, and every change to it, is library.rs's.
import { ask } from './ask.js';
import { createColumnBrowser } from './columns.js';
import { sortPicker } from './menu-picker.js';
import { watchDrag } from './row-drag.js';

const { invoke } = window.__TAURI__.core;
const { listen, emitTo } = window.__TAURI__.event;
const VIEW = window.__TAURI__.webview.getCurrentWebview().label;
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
// (The Electron app's own icons.)
const line = (size, paths, width = 2) => `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;
const solid = (path) => `<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><path d="${path}"/></svg>`;
const FOLDER = '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/>';
const PAGE = '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8Z"/><path d="M14 3v5h5"/>';
const ICONS = {
  folder: line(15, FOLDER),
  document: line(15, '<path d="M5 12.5V4.5a2 2 0 0 1 2-2h7l5 5v5"/><path d="M14 2.5v5h5"/><path d="M4 21.5v-6h1.9a1.6 1.6 0 0 1 0 3.2H4"/><path d="M10.25 15.5v6h.9a2.6 3 0 0 0 0-6Z"/><path d="M16.5 21.5v-6h3.5M16.5 18.5h2.8"/>'), // (as its card's icon)
  note: line(15, '<path d="M3 18V6.5l5 6 5-6V18M19 7v10.5M15.8 14.4 19 17.6l3.2-3.2"/>'),
  newFolder: line(16, `${FOLDER}<path d="M12 11v5M9.5 13.5h5"/>`),
  newDocument: line(16, `${PAGE}<path d="M12 11.5v6M9 14.5h6"/>`),
  newVariation: line(16, '<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M4 16a2 2 0 0 1-1-1.7V5a2 2 0 0 1 2-2h9.3a2 2 0 0 1 1.7 1M14.5 11.5v6M11.5 14.5h6"/>'),
  chevron: line(12, '<path d="M6 9l6 6 6-6"/>', 2.4),
  arrow: solid('M16.18,13H4V11H16.18l-5.6-5.6L12,4l8,8l-8,8l-1.42-1.4l5.6-5.6Z'),
  open: solid('M5,21q-0.83,0-1.41-0.59T3,19V5Q3,4.17 3.59,3.59T5,3h7V5H5V19H19V12h2v7q0,0.82-0.59,1.41T19,21H5Zm4.7-5.3L8.3,14.3L17.6,5H14V3h7v7H19V6.4L9.7,15.7Z'),
};
const icon = (name) => {
  const holder = el('div');
  holder.innerHTML = ICONS[name];
  return holder.firstChild;
};

// (`?of=table`, the tables: the user's choice, 2026-12-21, a card of their own; `?of=diagram`, the
// diagrams, 2026-12-22.)
// (And each installed extension's kind, its list: `?of=<kind>`, the diagram's the first.)
const EXTS = await invoke('extensions').catch(() => []);
const wanted = new URLSearchParams(location.search).get('of'), EXT = EXTS.find((e) => e.kind === wanted);
const OF = { note: 'note', table: 'table' }[wanted] ?? EXT?.kind ?? 'pdf', TABLES = OF === 'table', NOTES = OF !== 'pdf';
// (The card says which it is, in its head: the first column is all of them, by that name.)
document.title = { note: 'Markdown', table: 'Tables', pdf: 'PDFs' }[OF] ?? EXT.plural;
const LIST = 'All';
// (A topic's own aren't listed: only in it, the user's choice, 2026-12-22.)
const kindOf = (x) => (x.kind === 'note' || x.kind === 'table' || x.kind === 'code' || EXTS.some((e) => e.kind === x.kind) ? x.kind : 'pdf'), ours = (d) => kindOf(d) === OF && !d.topic, ourFolder = (f) => kindOf(f) === OF;
// (Only this kind's, as if there were no others.)
const only = (all) => all && { ...all, documents: all.documents.filter(ours), folders: all.folders.filter(ourFolder) };
let library = null;
let chosen = { folder: null, doc: null, variation: null };
let naming = null; // { folder } or { doc } being renamed, or { parent, document? } a new folder or document goes in
const TOP = 'top';
// Each column's sorts, the first the default.
const byName = (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true });
const SORTS = {
  documents: [
    ['recent', 'Recently opened', (list) => [...list].sort((a, b) => b.opened - a.opened || byName(a, b))],
    ['added', 'Date added', (list) => [...list].sort((a, b) => b.added - a.added || byName(a, b))],
    ['name', 'Name', (list) => [...list].sort(byName)],
  ],
  variations: [
    ['created', 'Date created', (list) => list],
    ['updated', 'Recently updated', (list) => [...list].sort((a, b) => b.drafts.at(-1).at - a.drafts.at(-1).at)],
    ['name', 'Name', (list) => [...list].sort(byName)],
  ],
  drafts: [
    ['newest', 'Newest first', (list) => [...list].reverse()],
    ['oldest', 'Oldest first', (list) => list],
  ],
};

const folderOf = (id) => library.folders.find((f) => f.id === id) ?? null;
const docOf = (id) => library.documents.find((d) => d.id === id) ?? null;
// The folders from the top down to one. (Each once, should a damaged file go round in a ring.)
function pathTo(id) {
  const path = [];
  for (let f = folderOf(id); f && !path.includes(f); f = folderOf(f.parent)) path.unshift(f);
  return path;
}
const when = (ms) => {
  const day = new Date(ms), now = new Date();
  const time = day.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  if (day.toDateString() === now.toDateString()) return `Today, ${time}`;
  return day.toLocaleDateString([], { day: 'numeric', month: 'short', ...(day.getFullYear() !== now.getFullYear() && { year: 'numeric' }) });
};
// When a document was last opened: the latest any draft of it was read (pdf.js keeps when, with each
// one's place), or when it was added.
let places = {};
const readPlaces = () => { try { places = JSON.parse(localStorage.getItem('pdf-places')) ?? {}; } catch { places = {}; } };
const openedAt = (doc) => Math.max(doc.added, ...doc.variations.flatMap((v) => v.drafts.map((d) => places[d.id]?.at ?? 0)));
// A folder comes where its most recent document, at any depth, would; an empty one last.
const within = (id) => library.documents.filter((d) => pathTo(d.folder).some((f) => f.id === id));

// --- What waits for the user ---
// A draft preview, to accept or discard, or suggestions to decide on, of a variation's newest: said
// on its row, and on those it's in, down to the folders (the Electron app's, and the user's choice).
let undecided = new Set(); // the newest drafts with suggestions still to decide
const newest = (v) => v.preview ?? v.drafts.at(-1);
const waitsOn = (variations) => (variations.some((v) => v.preview) ? 'Draft preview' : variations.some((v) => undecided.has(newest(v).id)) ? 'Decide' : null);
const waitsIn = (id) => waitsOn(within(id).flatMap((d) => d.variations));
let looking = 0;
function lookUndecided() {
  clearTimeout(looking);
  looking = setTimeout(async () => {
    const found = new Set(await invoke('suggestions_open', { drafts: [...new Set(library.documents.flatMap((d) => d.variations.map((v) => newest(v).id)))] }).catch(() => []));
    const same = found.size === undecided.size && [...found].every((id) => undecided.has(id));
    undecided = found;
    if (!same && !naming) draw();
  }, 60);
}

// Where it was, for coming back to it from a document: kept in the page's address.
function remember() {
  const at = new URLSearchParams([['of', OF], ...Object.entries(chosen).filter(([, v]) => v)]);
  history.replaceState(null, '', `?${at}`);
}
function choose(next) {
  chosen = { folder: null, doc: null, variation: null, ...next };
  naming = null;
  remember();
  draw();
}
async function change(what) {
  try { library = only(await invoke('library_change', { what })); settle(); draw(); } catch (error) { ask(`${error}`); }
}
// What's chosen that's no longer there, let go; and a document moved, followed to its folder.
function settle() {
  const doc = docOf(chosen.doc);
  if (doc) chosen.folder = doc.folder ?? null;
  if (!doc || kindOf(doc) !== 'pdf') chosen.doc = chosen.variation = null;
  if (!folderOf(chosen.folder)) chosen.folder = null;
  if (!doc?.variations.some((v) => v.id === chosen.variation)) chosen.variation = null;
  remember();
}
// A draft in this card, in place of this screen. (Back, in the card's head, or a swipe, comes back.)
// Its variation's in the address too, as a draft can be in several: they share those they began from.
const openDraft = (doc, variation, draft) => { location.href = `pdf.html?${new URLSearchParams({ name: doc.name, doc: draft.id, variation: variation.id })}`; };

// --- The columns ---------------------------------------------------------------------------------

const home = document.getElementById('home');
home.style.height = '100%';
const browser = createColumnBrowser({
  el: home,
  chooses: (row) => row.dataset.leads === 'true',
  // A column under the others clicked: back to it.
  onCrumb: (key) => {
    const [kind, id] = key.split(':');
    if (kind === 'folder') choose({ folder: id === TOP ? null : id });
    else choose({ folder: chosen.folder, doc: chosen.doc });
  },
});
// Each column is one element for as long as it's there, so it stays scrolled where it was.
const columns = new Map();
// Its name and sort, its buttons under them, its list. The documents' sort is every folder's, each
// column with its own button, all kept alike.
function column(key, title, sorts, fill, { tools = [] } = {}) {
  let c = columns.get(key);
  if (!c) {
    c = { el: el('section', 'column'), title: el('h2'), list: el('ul', 'list'), head: el('div', 'head'), tools: el('div', 'tools') };
    // (The sorts are kept under the name this had.)
    c.sort = sortPicker({ key: `smartdoc-sort-${sorts}`, sorts: SORTS[sorts], onChange: (id) => {
      if (sorts === 'documents') for (const other of columns.values()) if (other.sorts === sorts) other.sort.set(id);
      draw();
    } });
    c.sorts = sorts;
    c.name = el('span', 'name');
    c.title.append(c.name);
    c.head.append(c.title, c.sort.el);
    c.tools.append(...tools);
    c.el.append(c.head, c.tools, c.list);
    columns.set(key, c);
  }
  c.name.textContent = title;
  c.el.setAttribute('aria-label', title);
  const at = c.list.scrollTop;
  c.list.replaceChildren();
  fill(c.list, c.sort.order);
  c.list.scrollTop = at;
  return { key, el: c.el };
}
function tool(name, label, act) {
  const b = el('button', 'tool');
  b.setAttribute('aria-label', label);
  b.append(icon(name));
  b.addEventListener('click', act);
  return b;
}
function row(list, { glyph, title, pill, meta, summary, pressed = false, leads = true, act, menu, drag, drop }) {
  const item = el('li', 'item'), r = el('button', 'row'), head = el('div', 'title');
  if (glyph) head.append(icon(glyph));
  head.append(el('span', '', title));
  if (pill) head.append(el('i', 'pill', pill));
  r.append(head, el('div', 'meta', meta));
  if (summary) r.append(el('div', 'summary', summary));
  const arrow = icon(leads ? 'arrow' : 'open');
  arrow.classList.add('arrow');
  r.append(arrow);
  r.dataset.leads = leads;
  r.setAttribute('aria-pressed', pressed);
  r.addEventListener('click', act);
  if (menu) item.addEventListener('contextmenu', (e) => { e.preventDefault(); e.stopPropagation(); openMenu(e, menu); });
  if (drag) item.dataset.drag = drag;
  if (drop) { item.dataset.drop = drop; item.dataset.dropOpens = ''; }
  item.append(r);
  list.append(item);
}
// A row to type a name in: Enter or leaving it keeps the name; Escape, or nothing typed, leaves
// things as they were.
function nameRow(list, glyph, value, label, save) {
  const item = el('li', 'naming'), input = el('input');
  Object.assign(input, { value, placeholder: label, spellcheck: false });
  input.setAttribute('aria-label', label);
  let done = false;
  const finish = (keep) => {
    if (done) return;
    done = true;
    naming = null;
    const name = input.value.trim();
    if (keep && name && name !== value) save(name); else draw();
  };
  input.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter' && !e.isComposing) finish(true);
    if (e.key === 'Escape') finish(false);
  });
  input.addEventListener('blur', () => { if (document.hasFocus()) finish(true); });
  const title = el('div', 'title');
  title.append(...(glyph ? [icon(glyph)] : []), input);
  item.append(title, el('i'));
  list.append(item);
  requestAnimationFrame(() => { input.focus(); input.select(); });
}

// Markdown, tables and diagrams have only the one line of drafts: the newest opens, in this card, with
// the rest in the row along its bottom.
const openNote = (doc) => { location.href = `${doc.kind === 'table' || EXTS.some((e) => e.kind === doc.kind) ? doc.kind : 'note'}.html?${new URLSearchParams({ name: doc.name, doc: doc.variations[0].drafts.at(-1).id })}`; };
// An empty document, chosen once it's made.
async function newDocument(name, place) {
  const had = new Set(library.documents.map((d) => d.id));
  try { library = only(await invoke('library_change', { what: { do: 'new', name, to: place } })); } catch (error) { draw(); ask(`${error}`); return; }
  const made = library.documents.find((d) => !had.has(d.id));
  choose({ folder: place, doc: made?.id ?? null });
}
function fillFolder(list, sorted, place, open) {
  const latest = (docs, at) => Math.max(0, ...docs.map(at));
  const inside = sorted([
    ...library.folders.filter((f) => (f.parent ?? null) === place).map((folder) => ({ folder, name: folder.name, opened: latest(within(folder.id), openedAt), added: latest(within(folder.id), (d) => d.added) })),
    ...library.documents.filter((d) => (d.folder ?? null) === place).map((doc) => ({ doc, name: doc.name, opened: openedAt(doc), added: doc.added })),
  ]);
  list.dataset.drop = place ?? TOP;
  list.oncontextmenu = (e) => { e.preventDefault(); openMenu(e, [...(NOTES ? [] : [['New Document', () => startNaming({ parent: place, document: true })]]), ['New Folder', () => startNaming({ parent: place })]]); };
  if (naming && 'parent' in naming && naming.parent === place) {
    if (naming.document) nameRow(list, null, '', 'Document name', (name) => newDocument(name, place));
    else nameRow(list, 'folder', '', 'Folder name', (name) => change({ do: 'folder-new', name, to: place, kind: OF }));
  }
  else if (!inside.length) list.append(el('li', 'empty', place ? `Nothing in here yet. To move ${NOTES ? 'one' : 'a document'} in, hold it and drag it onto the folder.` : TABLES ? 'No tables yet. Ask your AI in a thread to make one, and it’s kept here.' : EXT ? `No ${EXT.plural.toLowerCase()} yet. Ask your AI in a thread to make one, and it’s kept here.` : NOTES ? 'No Markdown yet. Drop a .md file on openp41ge, or ask your AI to write one, and it’s kept here.' : 'No PDFs yet. Drop a PDF, or a Word, Excel or PowerPoint file, on openp41ge and it opens, and is kept here.'));
  for (const { folder, doc } of inside) {
    if (folder) {
      if (naming?.folder === folder.id) { nameRow(list, 'folder', folder.name, 'Folder name', (name) => change({ do: 'folder-rename', id: folder.id, name })); continue; }
      const count = library.folders.filter((f) => f.parent === folder.id).length + library.documents.filter((d) => d.folder === folder.id).length;
      row(list, { glyph: 'folder', title: folder.name, pill: waitsIn(folder.id), meta: count ? `${count} item${count === 1 ? '' : 's'}` : 'Empty', pressed: folder.id === open, act: () => choose({ folder: folder.id }), drag: `folder:${folder.id}`, drop: folder.id,
        menu: [['Rename', () => startNaming({ folder: folder.id })], null, ['Delete Folder', () => deleteFolder(folder), true]] });
    } else {
      const note = kindOf(doc) !== 'pdf';
      if (naming?.doc === doc.id) { nameRow(list, null, doc.name, note ? 'Name' : 'Document name', (name) => change({ do: 'rename', id: doc.id, name })); continue; }
      row(list, { title: doc.name, leads: !note, pill: waitsOn(doc.variations), meta: `Added ${new Date(doc.added).toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' })}`, pressed: doc.id === chosen.doc, act: () => (note ? openNote(doc) : choose({ folder: place, doc: doc.id })), drag: `document:${doc.id}`,
        menu: [['Rename', () => startNaming({ doc: doc.id })], null, ['Delete…', () => deleteDocument(doc), true]] });
    }
  }
}
function fillVariations(list, sorted, doc) {
  for (const v of sorted(doc.variations)) {
    if (naming?.variation === v.id) { nameRow(list, null, v.name, 'Variation name', (name) => change({ do: 'variation-rename', id: doc.id, variation: v.id, name })); continue; }
    const count = v.drafts.length - 1; // (the first is what it was drafted from)
    row(list, { title: v.name, meta: count ? `${count} draft${count === 1 ? '' : 's'}` : 'No drafts yet', summary: v.purpose === v.name ? '' : v.purpose?.slice(0, 300), pill: waitsOn([v]), pressed: v.id === chosen.variation, act: () => choose({ ...chosen, variation: v.id }),
      menu: [['New Variation from Latest Draft…', () => newVariation(doc, v)], ...(v.id === 'original' ? [] : [['Rename', () => startNaming({ variation: v.id })], null, ['Delete Variation…', () => deleteVariation(doc, v), true]])] });
  }
}
function fillDrafts(list, sorted, doc, variation) {
  // (What's waiting for the user first, however the rest are sorted.)
  const { preview } = variation;
  if (preview) row(list, { title: 'Draft preview', pill: 'Decide', meta: when(preview.at), summary: preview.summary || 'Your AI’s next draft, for you to accept or discard', leads: false, act: () => openDraft(doc, variation, preview) });
  sorted(variation.drafts.map((d, n) => ({ d, n }))).forEach(({ d, n }) => {
    row(list, { title: n ? `Draft ${n}` : 'Original', meta: when(d.at), summary: d.summary, pill: d === newest(variation) ? waitsOn([variation]) : null, leads: false, act: () => openDraft(doc, variation, d), menu: [['New Variation…', () => newVariation(doc, variation, n)]] });
  });
}
// A variation of a document, for a purpose: a line of drafts of its own, from one of another's (its
// newest, or the `n`th). The user says what it's for, and goes straight to a thread writing its first
// draft beside it (the user's choice, 2026-12-19).
function newVariation(doc, from, n = from.drafts.length - 1) {
  const draft = from.drafts[n], which = `${n ? `Draft ${n}` : 'the original'}${from.id === 'original' ? '' : ` in “${from.name}”`}`;
  ask('New variation', `Your AI writes it from ${which} of “${doc.name}”, in a thread beside it, for you to accept or discard. Everything else stays as it is.`, ['Start', async (purpose) => {
    const had = new Set(doc.variations.map((v) => v.id));
    try { library = only(await invoke('library_change', { what: { do: 'variation-new', id: doc.id, variation: from.id, draft: draft.id, purpose } })); } catch (error) { ask('It couldn’t be made', `${error}`); return; }
    const made = docOf(doc.id)?.variations.find((v) => !had.has(v.id));
    if (!made) return;
    choose({ ...chosen, doc: doc.id, variation: made.id }); // (where Back comes to)
    const words = `Write the next draft of “${doc.name}” in its new variation, “${made.name}”, tailored for this:\n\n${made.purpose}`;
    await emitTo('main', 'variation-begun', { view: VIEW, doc: draft.id, variation: made.id, words });
    openDraft(docOf(doc.id), made, draft);
  }, 'go'], { label: 'What’s it for?', hint: 'For example: the product lead role at Acme. Paste the job spec here.' });
}
const startNaming = (what) => { naming = what; draw(); };

function draw() {
  if (!library) return;
  readPlaces();
  const path = [null, ...pathTo(chosen.folder)];
  // With room for only one column, every one is stacked as folders are, so the titles along the top
  // are always the way back.
  const narrow = innerWidth < 600;
  const shown = path.map((folder, i) => {
    const place = folder?.id ?? null;
    return { ...column(`folder:${place ?? TOP}`, folder?.name ?? LIST, 'documents', (list, sorted) => fillFolder(list, sorted, place, path[i + 1]?.id), {
      tools: [tool('newFolder', 'New folder', () => startNaming({ parent: place })), ...(NOTES ? [] : [tool('newDocument', 'New document', () => startNaming({ parent: place, document: true }))])],
    }), stack: i > 0 };
  });
  const doc = docOf(chosen.doc);
  if (doc) {
    shown.push({ ...column(`variations:${doc.id}`, 'Variations', 'variations', (list, sorted) => fillVariations(list, sorted, doc), {
      tools: [tool('newVariation', 'New variation', () => { const now = docOf(doc.id); if (now) newVariation(now, now.variations.find((v) => v.id === chosen.variation) ?? now.variations[0]); })],
    }), stack: narrow, tint: !narrow });
    const variation = doc.variations.find((v) => v.id === chosen.variation);
    if (variation) shown.push({ ...column(`drafts:${doc.id}/${variation.id}`, 'Drafts', 'drafts', (list, sorted) => fillDrafts(list, sorted, doc, variation)), stack: narrow });
  }
  // (A narrow card's columns leave room for the title of the one before, to go back by.)
  home.style.setProperty('--column-width', narrow ? `${shown.length > 1 ? Math.max(200, innerWidth - 28 - 106) : innerWidth - 28}px` : '300px');
  home.classList.toggle('tight', narrow && shown.length > 1);
  home.style.setProperty('--crumb-max', narrow ? '100px' : '160px');
  for (const key of columns.keys()) if (!shown.some((c) => c.key === key)) columns.delete(key);
  browser.show(shown);
}
let wasNarrow = innerWidth < 600;
addEventListener('resize', () => {
  if (naming || (!wasNarrow && innerWidth >= 600)) return;
  wasNarrow = innerWidth < 600;
  draw();
  browser.reveal();
});

// --- Moving, menus and questions -----------------------------------------------------------------

const placeOf = (target) => (target === TOP ? null : target);
watchDrag(home, {
  canDrop: ({ kind, id }, target) => {
    const to = placeOf(target);
    if (kind === 'document') return (docOf(id)?.folder ?? null) !== to;
    return (folderOf(id)?.parent ?? null) !== to && !pathTo(to).some((f) => f.id === id);
  },
  drop: ({ kind, id }, target) => change({ do: kind === 'folder' ? 'folder-move' : 'move', id, to: placeOf(target) }),
  open: (target) => choose({ folder: placeOf(target) }),
});

let menu = null;
function closeMenu() { menu?.remove(); menu = null; }
function openMenu(event, items) {
  closeMenu();
  menu = el('div', 'menu');
  for (const it of items) {
    if (!it) { menu.append(el('hr')); continue; }
    const b = el('button', it[2] ? 'danger' : '', it[0]);
    b.addEventListener('click', () => { closeMenu(); it[1](); });
    menu.append(b);
  }
  document.body.append(menu);
  menu.style.left = `${Math.max(8, Math.min(event.clientX, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(event.clientY, innerHeight - menu.offsetHeight - 8))}px`;
  menu.querySelector('button')?.focus({ focusVisible: false });
}
addEventListener('pointerdown', (e) => { if (menu && !menu.contains(e.target)) closeMenu(); }, true);
addEventListener('blur', closeMenu);
addEventListener('keydown', (e) => {
  if (!menu) return;
  if (e.key === 'Escape') closeMenu();
  else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    const all = [...menu.querySelectorAll('button')];
    all[(all.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length].focus({ focusVisible: true });
  } else return;
  e.preventDefault();
  e.stopPropagation();
}, true);

const deleteFolder = (folder) => change({ do: 'folder-delete', id: folder.id }); // (what's in it moves up)
const deleteDocument = (doc) => ask(`Delete “${doc.name}”?`, kindOf(doc) !== 'pdf' ? 'Every draft of it goes too, and any card showing it closes. This can’t be undone. A file you opened it from isn’t touched.' : 'Every variation and draft of it goes too, and any card showing it closes. This can’t be undone. The file you opened it from isn’t touched.', ['Delete', () => change({ do: 'delete', id: doc.id })]);

function deleteVariation(doc, v) {
  const others = new Set(doc.variations.filter((o) => o !== v).flatMap((o) => o.drafts.map((d) => d.id))), own = v.drafts.filter((d) => !others.has(d.id)).length;
  const goes = own ? `${own === 1 ? 'The draft' : `The ${own} drafts`} only it has${v.preview ? ', and its draft preview,' : ''} ${own === 1 && !v.preview ? 'goes' : 'go'} too.` : v.preview ? 'Its draft preview goes too.' : 'It has no drafts of its own.';
  ask(`Delete “${v.name}”?`, `${goes} The drafts it shares with others stay, and any card showing it closes. This can’t be undone.`, ['Delete', () => change({ do: 'variation-delete', id: doc.id, variation: v.id })]);
}

// --- Starting --------------------------------------------------------------------------------------

// Something the AI made, put in this card while it's empty (reading.rs, the user's choice, 2026-12-23):
// opened here, as if picked from the list.
listen('fill-card', ({ payload }) => {
  if (payload?.view !== VIEW || !(['note', 'table'].includes(payload.kind) || EXTS.some((e) => e.kind === payload.kind))) return;
  location.href = `${payload.kind}.html?${new URLSearchParams({ name: payload.name, doc: payload.doc })}`;
});
// (Read again, not taken from what's said: what's said is every tab's, and a tab's own are listed only in it.)
listen('library-changed', async () => {
  library = only(await invoke('library').catch(() => library));
  settle();
  if (!naming) draw();
  lookUndecided();
});
listen('thread', ({ payload }) => { if (payload.suggestion && library) lookUndecided(); });
listen('thread-gone', () => { if (library && undecided.size) lookUndecided(); });
try {
  library = only(await invoke('library'));
  const at = new URLSearchParams(location.search);
  for (const key of Object.keys(chosen)) chosen[key] = at.get(key);
  // (Back from a draft reopened after a restart: the document it's one of, its drafts showing.)
  if (at.get('draft')) for (const d of library.documents) for (const v of d.variations) if (v.preview?.id === at.get('draft') || v.drafts.some((x) => x.id === at.get('draft'))) chosen = { folder: d.folder ?? null, doc: d.id, variation: v.id };
  settle();
  draw();
  lookUndecided();
} catch (error) {
  home.append(el('p', 'empty', `Your documents can’t be shown: ${error}`));
}
// (Come back to from a document: it's the last opened now.)
addEventListener('pageshow', (e) => { if (e.persisted && !naming) draw(); });

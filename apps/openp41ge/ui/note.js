// A Markdown card's page: see note.html. The text is one of the library's documents (library.rs),
// drawn by written.js. It's read here, not changed: a long press, on words highlighted or not, begins a
// thread about them, as on a PDF (the user's choice, 2026-12-20, in place of typing in it). The AI writes its next draft, and the
// row along the bottom has its drafts, as a PDF's does (the user's choice, the same day).
import { ask } from './ask.js';
import { createDocBar } from './doc-bar.js';
import { createFind, patternFor } from './find.js';
import { createNoteCompare } from './note-compare.js';
import { sentencesOf } from './passages.js';
import { barsFrom, BUBBLE, CARD, longPress } from './press.js';
import { SUGGESTION } from './suggest-icons.js';
import { drawn, plain } from './written.js';
import { pinches, ZOOMS, zoomIn, zoomOut } from './zoom.js';

const { invoke } = window.__TAURI__.core;
const { emit, emitTo, listen } = window.__TAURI__.event;
const VIEW = window.__TAURI__.webview.getCurrentWebview().label;
const at = new URLSearchParams(location.search), DOC = at.get('doc'), NAME = at.get('name') || 'Markdown';
const scroll = document.getElementById('scroll'), page = document.getElementById('page');
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const kept = (key, usual) => { try { return JSON.parse(localStorage.getItem(key)) ?? usual; } catch { return usual; } };
const marks = Object.assign(el('div'), { id: 'marks' }), under = Object.assign(el('div'), { id: 'under' }); // (over the words, and under them)

// --- Its words ---------------------------------------------------------------------------------------

// What words are in, each with where its own are in the page's text: all of them, a line break after
// each. (As a PDF's page has its text, so a passage is kept the same way: all of this is its page 1.)
const LEAF = 'p, h1, h2, h3, h4, h5, h6, .words, th, td, pre > code';
let leaves = [], text = '';
function wordsOf(root) {
  const leaves = [];
  let text = '';
  for (const it of root.querySelectorAll(LEAF)) {
    const nodes = [], start = text.length, walk = document.createTreeWalker(it, NodeFilter.SHOW_TEXT);
    for (let node = walk.nextNode(); node; node = walk.nextNode()) { nodes.push({ node, start: text.length }); text += node.data; }
    if (nodes.length) { leaves.push({ el: it, nodes, start, end: text.length }); text += '\n'; }
  }
  return { leaves, text };
}
// The pieces of words from `start` to `end`: [{ node, from, to }].
const piecesOf = (start, end) => leaves.filter((l) => l.end > start && l.start < end).flatMap((l) => l.nodes)
  .map(({ node, start: s }) => ({ node, from: Math.max(0, start - s), to: Math.min(node.length, end - s) })).filter((o) => o.to > o.from);
// A bar for each line of them, in the window; none past the edge of a table or code that scrolls.
function barsOf(start, end) {
  const places = [], range = document.createRange();
  for (const { node, from, to } of piecesOf(start, end)) {
    range.setStart(node, from);
    range.setEnd(node, to);
    const box = node.parentElement.closest('.table, pre')?.getBoundingClientRect();
    for (const r of range.getClientRects()) {
      const left = Math.max(r.left, box?.left ?? r.left), right = Math.min(r.right, box?.right ?? r.right);
      if (right - left >= 0.5) places.push({ left, right, top: r.top, bottom: r.bottom, height: r.height });
    }
  }
  return barsFrom(places);
}

// The words highlighted, if the point's on them.
function highlightAt(x, y) {
  const chosen = getSelection();
  if (!chosen.rangeCount || chosen.isCollapsed) return null;
  const range = chosen.getRangeAt(0);
  if (![...range.getClientRects()].some((r) => x >= r.left - 2 && x <= r.right + 2 && y >= r.top - 2 && y <= r.bottom + 2)) return null;
  let start = Infinity, end = -1;
  for (const { nodes } of leaves) for (const { node, start: s } of nodes) {
    if (!range.intersectsNode(node)) continue;
    const a = s + (range.startContainer === node ? range.startOffset : 0), b = s + (range.endContainer === node ? range.endOffset : node.length);
    if (b > a) { start = Math.min(start, a); end = Math.max(end, b); }
  }
  const words = text.slice(start, end);
  return words.trim() ? [{ start: start + words.length - words.trimStart().length, end: start + words.trimEnd().length }] : null;
}
// The sentence there, or the whole of a heading, item or cell that's only one; of code, all of it.
function guessAt(x, y) {
  let best = null;
  for (const leaf of leaves) {
    const r = leaf.el.getBoundingClientRect(), off = Math.hypot(Math.max(r.top - y, y - r.bottom, 0), Math.max(r.left - x, x - r.right, 0) * 0.5);
    if (off < 24 && (!best || off < best.off)) best = { off, leaf, r };
  }
  if (!best) return null;
  const { leaf, r } = best, spot = document.caretRangeFromPoint(Math.min(Math.max(x, r.left + 1), r.right - 1), Math.min(Math.max(y, r.top + 1), r.bottom - 1));
  const on = leaf.nodes.find((o) => o.node === spot?.startContainer), place = on ? on.start + spot.startOffset : leaf.start;
  const all = leaf.el.matches('pre > code') ? [[leaf.start + text.slice(leaf.start, leaf.end).search(/\S/), leaf.start + text.slice(leaf.start, leaf.end).trimEnd().length]] : sentencesOf(text, leaf);
  if (!all.length || all[0][1] <= all[0][0]) return null;
  const [start, end] = all.findLast(([from]) => from <= place) ?? all[0];
  return [{ start, end, at: place }];
}

// --- The passages' threads -----------------------------------------------------------------------------
// (As a PDF's: pdf.js.)

const ABOUT = `note:${DOC}`;
let picked = null; // the passage picked, until it's asked about: [{ start, end }]
let threads = [], shown = new Set(); // [{ id, title, parts, suggestion }] (`suggestion`: its, if it's one of the AI's: suggest.rs), and those with a card in this tab
let asked = null; // what was last opened: { parts, thread }
function mark() {
  const box = page.getBoundingClientRect();
  const over = (r, className) => { const one = el('div', className); Object.assign(one.style, { left: `${r.left - box.left}px`, top: `${r.top - box.top}px`, width: `${r.right - r.left}px`, height: `${r.bottom - r.top}px` }); return one; };
  const all = [], taken = [];
  for (const t of threads) for (const part of t.parts) {
    const bars = barsOf(part.start, part.end);
    if (!bars.length) continue;
    const state = t.suggestion?.state, line = el('div', `threaded ${state ?? ''}${shown.has(t.id) ? ' shown' : ''}`);
    line.append(...bars.map((r) => over(r, 'bar')));
    all.push(line);
    if (part !== t.parts[0]) continue;
    // At the end of its first line, as tall as its mark there and level with it, clear of the words
    // after it on that line.
    const leaf = leaves.find((l) => part.start >= l.start && part.start < l.end), middle = (bars[0].top + bars[0].bottom) / 2;
    const whole = leaf && barsOf(leaf.start, leaf.end).find((r) => r.top <= middle && r.bottom >= middle), size = Math.min(26, Math.max(16, bars[0].bottom - bars[0].top));
    const spot = { left: Math.max(bars[0].right, whole?.right ?? 0) + size * 0.3, top: middle - size / 2 };
    while (taken.some((o) => Math.abs(o.left - spot.left) < size + 2 && Math.abs(o.top - spot.top) < size - 2)) spot.left += size + 4;
    spot.left = Math.min(spot.left, box.right - size - 2);
    taken.push(spot);
    const open = el('button', `to-thread ${state ? `suggested ${state}` : ''}${shown.has(t.id) ? ' shown' : ''}`);
    open.style.cssText = over({ ...spot, right: spot.left + size, bottom: spot.top + size }, '').style.cssText;
    Object.assign(open, { innerHTML: state ? SUGGESTION[state].icon : BUBBLE, ariaLabel: state ? `${state === 'open' ? 'Suggestion' : `${SUGGESTION[state].name} suggestion`}: ${t.title}` : `Open the thread: ${t.title}` });
    open.addEventListener('click', () => { openThread(t.parts, t.id); emitTo('main', 'passage-let-go', { view: VIEW }); });
    all.push(open);
    // The cards made from it, beside it, each opening its own.
    let next = spot.left;
    for (const c of t.cards) {
      next += size + 4;
      const at = { left: Math.min(next, box.right - size - 2), top: spot.top };
      taken.push(at);
      const card = el('button', 'to-card');
      card.style.cssText = over({ ...at, right: at.left + size, bottom: at.top + size }, '').style.cssText;
      Object.assign(card, { type: 'button', innerHTML: CARD, ariaLabel: `Open the card: ${c.title}` });
      card.addEventListener('click', () => emitTo('main', 'draft-open', { doc: c.doc }));
      all.push(card);
    }
  }
  // What's found (near the one gone to, if there are very many).
  under.replaceChildren(...found.slice(Math.max(0, current - MOST_FOUND), Math.max(0, current) + MOST_FOUND).flatMap((m) => barsOf(m.start, m.end).map((r) => over(r, `mark${m === found[current] ? ' current' : ''}`))));
  if (picked) { const one = el('div', 'passage'); for (const { start, end } of picked) one.append(...barsOf(start, end).map((r) => over(r, 'bar'))); all.push(one); }
  marks.replaceChildren(...all);
}
new ResizeObserver(mark).observe(page);
page.addEventListener('scroll', mark, { capture: true, passive: true }); // (a wide table, or code)
const showPassage = (parts) => { picked = parts; mark(); };

// (Found by place, or by its words if they've moved.)
async function findThreads() {
  const all = await invoke('threads_about', { doc: ABOUT }).catch(() => []);
  threads = all.map((t) => ({ id: t.id, title: t.title, parts: t.parts.map(({ start, end, text: words }) => {
    const place = text.slice(start, end) === words ? start : text.indexOf(words);
    return place >= 0 && { start: place, end: place + words.length };
  }).filter(Boolean), suggestion: t.suggestion ?? null, cards: t.cards ?? [] })).filter((t) => t.parts.length);
  bar.suggest(threads.filter((t) => t.suggestion).sort((a, b) => a.parts[0].start - b.parts[0].start).map((t) => ({ id: t.id, title: t.title, state: t.suggestion.state })));
  mark();
}
let finding = 0;
listen('thread', ({ payload }) => {
  if (payload.about?.doc !== ABOUT) return;
  const had = threads.find((t) => t.id === payload.id);
  if (!had || had.title !== payload.title || had.suggestion?.state !== payload.suggestion?.state) { clearTimeout(finding); finding = setTimeout(findThreads, 60); }
});
listen('thread-gone', ({ payload }) => { if (threads.some((t) => t.id === payload)) findThreads(); });
listen('threads-shown', ({ payload }) => { shown = new Set(payload.threads); mark(); });

// A thread about a passage, in a card of its own beside it: the one it has, or a new one, given the
// words round it, so there it can be changed among them (no more than some, of a long text).
const AROUND = 6000;
function openThread(parts, thread = null) {
  asked = { parts, thread };
  if (!thread) showPassage(parts);
  const bars = parts.flatMap(({ start, end }) => barsOf(start, end));
  if (!bars.length) return;
  const on = { left: Math.min(...bars.map((r) => r.left)), right: Math.max(...bars.map((r) => r.right)), top: bars[0].top, bottom: Math.max(...bars.map((r) => r.bottom)) };
  const from = leaves.find((l) => l.end > parts[0].start - AROUND)?.start ?? 0, to = leaves.findLast((l) => l.start < parts.at(-1).end + AROUND)?.end ?? text.length;
  emitTo('main', 'passage-open', { suggestion: threads.find((t) => t.id === thread)?.suggestion ? ABOUT : null, view: VIEW, wide: innerWidth, on, thread, title: threads.find((t) => t.id === thread)?.title,
    take: thread ? { thread } : { from: VIEW, about: { doc: ABOUT, kind: 'note', title: NAME, parts: parts.map(({ start, end }) => ({ page: 1, start, end, text: text.slice(start, end) })) },
      among: { text: text.slice(from, to), at: from, breaks: leaves.filter((l) => l.end >= from && l.end < to).map((l) => l.end - from) } } });
}
const isHeld = longPress({
  view: VIEW, on: scroll,
  can: (down) => !down.target.closest?.('.to-thread'),
  highlighted: highlightAt,
  guess: guessAt,
  // (One with a thread opens that: one about just those words, or, with none highlighted, about those pressed.)
  picked: (parts, chosen) => {
    const [one] = parts, had = threads.find((t) => t.parts.length === 1 && t.parts[0].start === one.start && t.parts[0].end === one.end)
      ?? (chosen ? null : threads.find((t) => t.parts.some((o) => one.at >= o.start && one.at < o.end)));
    openThread(had ? had.parts : parts.map(({ start, end }) => ({ start, end })), had?.id);
  },
});
listen('passage-again', ({ payload }) => { if (payload.view === VIEW && asked) openThread(asked.parts, asked.thread); });
listen('passage-moved', ({ payload }) => { if (payload.view === VIEW) showPassage(payload.parts.map(({ start, end }) => ({ start, end }))); });
listen('passage-done', ({ payload }) => { if (payload.view === VIEW) showPassage(null); });
listen('passage-show', ({ payload }) => {
  if (payload.doc !== ABOUT) return;
  const parts = threads.find((t) => t.id === payload.thread)?.parts ?? payload.parts.map(({ start, end, text: words }) => {
    const place = text.slice(start, end) === words ? start : text.indexOf(words);
    return place >= 0 && { start: place, end: place + words.length };
  }).filter(Boolean);
  if (!parts.length) return;
  emit('passage-here', { card: payload.card });
  if (comparing) showCompare(null);
  if (payload.another) { openThread(parts); return emitTo('main', 'passage-let-go', { view: VIEW }); }
  emitTo('main', 'card-front', { view: VIEW });
  showSpot(parts[0], payload.thread ? 'instant' : 'smooth');
  if (payload.thread) openSuggestion(payload.thread);
});
function showSpot({ start, end }, behavior = 'instant') {
  const r = barsOf(start, end)[0], view = scroll.getBoundingClientRect();
  if (r && (r.top < view.top + 12 || r.bottom > view.bottom - 40)) scroll.scrollBy({ top: r.top - view.top - 0.25 * view.height, behavior });
}
// A suggestion from a list: its place, then its card beside it.
function openSuggestion(id) {
  const t = threads.find((o) => o.id === id);
  if (!t) return;
  if (comparing) showCompare(null);
  showSpot(t.parts[0]);
  openThread(t.parts, id);
  emitTo('main', 'passage-let-go', { view: VIEW });
}
// What's waiting for the user here, from their tab's signal: a suggestion to decide, or the draft preview.
listen('show-waiting', async ({ payload }) => {
  if (payload.view !== VIEW) return;
  await opened;
  if (payload.thread) openSuggestion(payload.thread); else if (!document.getElementById('to-preview').hidden) document.getElementById('to-preview').click();
});

// --- Going to places -----------------------------------------------------------------------------------

// A heading, from a link to it: brought to the top, and shown for a moment.
function showPart(part) {
  let name = part;
  try { name = decodeURIComponent(part); } catch { /* as it is */ }
  const it = [...page.querySelectorAll('[data-part]')].find((h) => h.dataset.part === name.toLowerCase());
  if (!it) return;
  if (comparing) showCompare(null);
  it.scrollIntoView({ block: 'start' });
  scroll.scrollTop -= 12;
  it.classList.remove('reached');
  void it.offsetWidth; // (so it's shown again, if it just was)
  it.classList.add('reached');
  it.addEventListener('animationend', () => it.classList.remove('reached'), { once: true });
}
listen('part-show', ({ payload }) => { if (payload.view === VIEW && payload.part) showPart(payload.part); });
page.addEventListener('click', (e) => {
  const link = e.target.closest('a');
  if (!link || isHeld() || !getSelection().isCollapsed) return;
  const { to } = link.dataset;
  if (/^#./.test(to)) showPart(to.slice(1));
  else if (/^(https?|openp41ge):/.test(to)) emitTo('main', 'address-open', { url: to, card: null });
});

// --- Find ------------------------------------------------------------------------------------------------

const MOST_FOUND = 250;
let query = '', found = [], current = -1; // found: [{ start, end }]
function find(words) {
  query = words.trim();
  const pattern = patternFor(query), top = scroll.getBoundingClientRect().top;
  found = pattern ? [...text.matchAll(pattern)].map((m) => ({ start: m.index, end: m.index + m[0].length })) : [];
  // (From what's in view on.)
  const from = found.length ? leaves.find((l) => l.el.getBoundingClientRect().bottom > top)?.start ?? 0 : 0;
  current = -1;
  if (found.length) goTo(Math.max(0, found.findIndex((m) => m.start >= from))); else { finder.count(query, 0, -1, true); mark(); }
}
function goTo(i) {
  current = i;
  finder.count(query, found.length, current, true);
  // Brought to the middle, unless it's in view already, and out from under Find.
  const at = () => barsOf(found[i].start, found[i].end)[0], view = scroll.getBoundingClientRect();
  // (In a wide table or code, into view there first.)
  if (!at()) { const leaf = leaves.find((l) => l.end > found[i].start); leaf?.el.scrollIntoView({ block: 'nearest', inline: 'center' }); }
  const r = at(), over = finder.el.getBoundingClientRect();
  if (r && (r.top < view.top + 24 || r.bottom > view.bottom - 24)) scroll.scrollTop += r.top - view.top - view.height / 2;
  const now = at();
  if (now && now.bottom > over.top && now.top < over.bottom && now.right > over.left && now.left < over.right) scroll.scrollTop += now.top - view.top - view.height * (over.top + over.height / 2 < view.top + view.height / 2 ? 0.7 : 0.3);
  mark();
}
const step = (by) => { if (found.length) goTo((current + by + found.length) % found.length); };
const finder = createFind({ room: () => scroll.clientHeight, find, query: () => query, step, done: () => scroll.focus({ preventScroll: true }) });

// --- Zoom and drafts -------------------------------------------------------------------------------------

// Its words bigger or smaller, the lines still as wide as the card: kept for each, as a PDF's is.
let zoom = 1, comparing = false;
function tellState() {
  bar.update({ zoom, pages: 1, layout: 'single' });
  emitTo('main', 'pdf-state', { view: VIEW, zoom, pages: 1, layout: 'single' });
}
function zoomTo(next, at = null) {
  next = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], next));
  if (Math.abs(next - zoom) < 1e-3) return;
  // (What's at the point, or else at the top, stays where it is.)
  const on = comparing ? document.getElementById('compare') : scroll, y = at?.y ?? on.getBoundingClientRect().top + 1;
  const it = [...on.querySelectorAll(LEAF)].find((l) => l.getBoundingClientRect().bottom > y), r = it?.getBoundingClientRect(), within = r && (y - r.top) / r.height;
  zoom = next;
  document.documentElement.style.setProperty('--zoom', zoom);
  if (r && on.scrollTop > 0) { const now = it.getBoundingClientRect(); on.scrollTop += within > 0 ? now.top + within * now.height - y : now.top - r.top; }
  compare.draw();
  mark();
  tellState();
  keepPlace();
}
const acts = { 'zoom-in': () => zoomTo(zoomIn(zoom)), 'zoom-out': () => zoomTo(zoomOut(zoom)), 'zoom-reset': () => zoomTo(1), find: () => { if (comparing) showCompare(null); finder.open(); } };
const act = (name) => acts[name]?.();
for (const on of [scroll, document.getElementById('compare')]) pinches(on, () => zoom, zoomTo);

const read = async (id) => {
  const lines = (await invoke('note_read', { id })).split('\n');
  while (lines.length && !lines.at(-1).trim()) lines.pop();
  return drawn(lines);
};
const compare = createNoteCompare({ el: document.getElementById('compare'), track: document.getElementById('changes'), read });
const bar = createDocBar({ draft: DOC, variation: at.get('variation'), act, goTo: goToDraft, compare: (before, after) => showCompare(comparing ? null : [before, after]), comparing: () => comparing, ask, openSuggestion });
// Another draft, in this one's place: pdf.js's does the same.
function goToDraft({ name, doc, variation }, same = false) {
  const places = kept('pdf-places', {});
  if (places[DOC] && !places[doc]) localStorage.setItem('pdf-places', JSON.stringify({ ...places, [doc]: { ...places[DOC], at: Date.now() } }));
  location.replace(`note.html?${new URLSearchParams({ name, doc, variation, ...(same && comparing && { compare: 1 }) })}`);
}
function showCompare(both) {
  comparing = !!both;
  if (both) finder.close();
  document.body.classList.toggle('comparing', comparing);
  if (both) { compare.show(...both); document.getElementById('compare').focus({ preventScroll: true }); } else { compare.close(); scroll.focus({ preventScroll: true }); mark(); }
  bar.update({ zoom, pages: 1, layout: 'single' });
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

// --- For the tab's threads ---------------------------------------------------------------------------------

// Where a suggestion's passage is, given as it reads or as it's written, and its wording without any
// marks (src/reading.rs, which reads the rest of it from its file).
const forThreads = {
  locate({ text: words, wording }) {
    const root = el('div');
    root.append(drawn(words.split('\n')));
    for (const one of [words, wordsOf(root).text]) {
      const pattern = patternFor(one), m = pattern && [...text.matchAll(pattern)][0];
      if (m) return { print: ABOUT, page: 1, start: m.index, end: m.index + m[0].length, text: m[0], wording: plain(wording ?? '') };
    }
    throw new Error('those words aren’t in the document just so: copy them exactly, from one place');
  },
};
listen('card-ask', async ({ payload }) => {
  if (payload.view !== VIEW) return;
  let said;
  try {
    await opened;
    if (!text) throw new Error('there’s nothing in it, or it couldn’t be opened');
    said = forThreads[payload.what](payload);
  } catch (error) { said = { problem: error?.message ?? `${error}` }; }
  invoke('card_answer', { id: payload.id, said });
});

// Where it was read to, kept with the documents', by which they're sorted: pdf.js.
let placing = 0;
function keepPlace() {
  clearTimeout(placing);
  placing = setTimeout(() => {
    const all = { ...kept('pdf-places', {}), [DOC]: { zoom, top: scroll.scrollTop, at: Date.now() } };
    try { localStorage.setItem('pdf-places', JSON.stringify(Object.fromEntries(Object.entries(all).sort((a, b) => b[1].at - a[1].at).slice(0, 100)))); } catch {}
  }, 400);
}
scroll.addEventListener('scroll', keepPlace, { passive: true });
scroll.tabIndex = -1; // (for the keys that scroll)

async function open() {
  try {
    page.append(await read(DOC), marks, under);
    if (page.firstElementChild === marks) page.append(el('p', 'empty', 'There’s nothing in this one yet.')); else ({ leaves, text } = wordsOf(page));
    const place = kept('pdf-places', {})[DOC];
    if (place?.zoom) { zoom = Math.min(ZOOMS.at(-1), Math.max(ZOOMS[0], place.zoom)); document.documentElement.style.setProperty('--zoom', zoom); }
    scroll.focus({ preventScroll: true });
    scroll.scrollTop = place?.top ?? 0;
    keepPlace();
    if (at.get('part')) showPart(at.get('part'));
    emitTo('main', 'threads-shown-ask', {});
    await findThreads();
  } catch (error) {
    page.append(el('p', 'empty', `This can’t be shown: ${error}`));
  }
}
tellState();
// (Gone back to, as it was left: the window's page is told again.)
addEventListener('pageshow', (event) => { if (event.persisted) tellState(); });
const opened = open().then(tellState);

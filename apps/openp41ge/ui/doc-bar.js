// The row along the bottom of a document, a PDF or Markdown, as the Electron app has (the user's choice, 2026-12-19), so
// the pages have the rest of the card: the draft showing at the left, opening a list of its
// variation's drafts; in the middle, zoom and how the pages are laid out, which are in the card's ⋯
// menu too, so they go where the card's too narrow for them. A draft preview, the next draft as the
// AI wrote it, has what can be done about it at the right: compared with the draft it was written
// from, discarded, or accepted, which only the user can do (library.rs). The other drafts have a
// way to it beside their name.
//
// `draft`: the id of the draft showing, and `variation` the one it's read in (a draft can be in several); `act(name)`: does one of its page's (pdf.js, note.js). Gives
// `update({ zoom, pages, layout, board })`, which shows the row once there are pages (`board`: a table
// that can be shown as one, layout `board`). `goTo({ name, doc,
// variation }, same)`: shows another draft; `compare(before, after)`: begins or ends a comparison of two
// ({ id, name }), and `comparing()` says if there's one; `ask`: a question (ask.js).
import { SUGGESTION } from './suggest-icons.js';
import { ZOOMS } from './zoom.js';
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const GAP = 12; // the least space between the draft's button and the middle

const ROW = `<div id="bar" role="toolbar" aria-label="Document" hidden>
  <div class="capsule"><button id="draft" aria-haspopup="menu" aria-expanded="false" aria-controls="drafts" hidden><span id="draft-label"></span><svg viewBox="0 0 24 24"><path d="m6 9 6 6 6-6"/></svg></button><button class="words" id="to-preview" hidden>Switch to draft preview</button></div>
  <div class="capsule" id="view-controls" role="group" aria-label="Zoom and pages">
    <button class="icon" id="zoom-out" title="Zoom out (⌘−)" aria-label="Zoom out"><svg viewBox="0 0 24 24"><path d="M6 12h12"/></svg></button>
    <button id="zoom-reset" title="Back to the fitted size (⌘0)">100%</button>
    <button class="icon" id="zoom-in" title="Zoom in (⌘+)" aria-label="Zoom in"><svg viewBox="0 0 24 24"><path d="M6 12h12M12 6v12"/></svg></button>
    <span id="layout-divider" hidden></span>
    <button class="icon" id="layout-two" title="Two pages side by side" aria-label="Two pages side by side" aria-pressed="false" hidden><svg viewBox="0 0 24 24"><rect x="3" y="5" width="7.5" height="14" rx="1.5"/><rect x="13.5" y="5" width="7.5" height="14" rx="1.5"/></svg></button>
    <button class="icon" id="layout-board" title="Board: the rows as cards, by a choice column" aria-label="Board" aria-pressed="false" hidden><svg viewBox="0 0 24 24"><rect x="3" y="4" width="5" height="16" rx="1.5"/><rect x="9.5" y="4" width="5" height="11" rx="1.5"/><rect x="16" y="4" width="5" height="7" rx="1.5"/></svg></button>
    <button class="icon" id="layout-book" title="Book: facing pages, as printed" aria-label="Book: facing pages, as printed" aria-pressed="false" hidden><svg viewBox="0 0 24 24"><path d="M12 7v13"/><path d="M3 18a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"/></svg></button>
  </div>
  <div class="capsule" id="deciding" hidden><button class="words" id="to-decide" aria-haspopup="menu" aria-expanded="false" aria-controls="suggestions"></button></div>
  <div class="capsule" id="preview-controls" role="group" aria-label="Draft preview" hidden>
    <button class="words" id="compare-with" aria-pressed="false"></button>
    <button class="words" id="discard">Discard</button>
    <button class="words" id="accept"></button>
  </div>
</div>
<div id="drafts" role="menu" aria-label="Drafts" hidden></div>
<div id="suggestions" class="rows" role="menu" aria-label="Suggestions" hidden></div>`;

export function createDocBar({ draft, variation: chosen, act, goTo, compare, comparing, ask, openSuggestion }) {
  document.body.insertAdjacentHTML('beforeend', ROW);
  const bar = $('bar'), button = $('draft'), label = $('draft-label'), card = $('drafts'), middle = $('view-controls');
  let shown = null; // { doc, variation, n, preview }: the draft showing, in the library (`preview`: it's that)
  let layout = 'single';

  // --- The draft ---
  const plain = (n) => (n ? `Draft ${n}` : 'Original'), nameOf = (n, total) => (n ? `Draft ${n} of ${total}` : 'Original');
  function find(library) {
    shown = null;
    for (const doc of library?.documents ?? []) for (const variation of doc.variations) {
      const preview = variation.preview?.id === draft, n = preview ? variation.drafts.length : variation.drafts.findIndex((d) => d.id === draft);
      if (n >= 0 && (!shown || variation.id === chosen)) shown = { doc, variation, n, preview };
    }
    button.hidden = !shown;
    if (shown) {
      const { doc, variation, n, preview } = shown, which = preview ? 'Draft preview' : nameOf(n, variation.drafts.length - 1);
      // (A variation other than the original is named before the draft.)
      label.textContent = variation.id === 'original' ? which : `${variation.name} · ${which}`;
      button.title = (preview ? variation.preview : variation.drafts[n]).summary || (n ? doc.name : `${doc.name}, as it was added`);
    }
    const preview = !!shown?.preview;
    $('to-preview').hidden = preview || !shown?.variation.preview;
    $('preview-controls').hidden = !preview;
    if (preview) {
      const from = plain(shown.n - 1);
      $('compare-with').textContent = comparing() ? 'Hide the comparison' : `Compare with ${from}`;
      $('compare-with').setAttribute('aria-pressed', String(comparing()));
      $('accept').textContent = `Accept as Draft ${shown.n}`;
    } else if (comparing()) compare();
    if (!card.hidden) fill();
    place();
  }
  function fill() {
    card.replaceChildren();
    if (!shown) return setOpen(false);
    const { doc, variation, n: now } = shown;
    if (variation.id !== 'original') card.append(el('p', 'heading', variation.name));
    const all = [...variation.drafts, ...(variation.preview ? [variation.preview] : [])];
    all.map((d, n) => ({ d, n })).reverse().forEach(({ d, n }) => {
      const preview = d === variation.preview;
      const option = el('button', 'draft-option');
      option.setAttribute('role', 'menuitemradio');
      option.setAttribute('aria-checked', String(n === now));
      const when = new Date(d.at).toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' });
      const name = el('strong', '', plain(n));
      if (preview) name.append(el('i', 'pill', 'Preview'));
      option.append(name, el('span', '', preview && !d.summary ? 'Your AI’s next draft, for you to accept or discard' : [when, d.summary].filter(Boolean).join(' · ')));
      option.addEventListener('click', () => {
        setOpen(false);
        if (n !== now) goTo({ name: doc.name, doc: d.id, variation: variation.id });
      });
      card.append(option);
    });
  }
  function setOpen(open) {
    card.hidden = !open;
    button.setAttribute('aria-expanded', String(open));
    if (!open) return;
    fill();
    (card.querySelector('[aria-checked="true"]') ?? card.querySelector('button'))?.focus({ focusVisible: false });
  }
  button.addEventListener('click', () => setOpen(card.hidden));
  addEventListener('pointerdown', (e) => { if (!card.hidden && !card.contains(e.target) && !button.contains(e.target)) setOpen(false); }, true);
  addEventListener('blur', () => setOpen(false)); // (another card pressed)
  addEventListener('keydown', (e) => {
    if (card.hidden) return;
    if (e.key === 'Escape') { setOpen(false); button.focus(); }
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const all = [...card.querySelectorAll('button')];
      all[(all.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length]?.focus({ focusVisible: true });
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }, true);

  // --- A preview ---
  $('to-preview').addEventListener('click', () => goTo({ name: shown.doc.name, doc: shown.variation.preview.id, variation: shown.variation.id }));
  const both = () => [{ id: shown.variation.preview.from, name: plain(shown.n - 1) }, { id: draft, name: 'Draft preview' }];
  $('compare-with').addEventListener('click', () => compare(...both()));
  async function decide(what) {
    try { await invoke('library_change', { what: { do: what, id: shown.doc.id, variation: shown.variation.id, preview: draft } }); } catch (error) { ask(what === 'draft-accept' ? 'It couldn’t be accepted' : 'It couldn’t be discarded', `${error}`); }
  }
  $('accept').addEventListener('click', () => {
    const { doc, variation, n } = shown;
    ask(`Accept as Draft ${n}?`, `It becomes draft ${n} of “${doc.name}”${variation.id === 'original' ? '' : `, in “${variation.name}”`}. ${n > 1 ? 'The drafts before it are' : 'The original is'} kept.`, ['Accept', () => decide('draft-accept'), 'go']);
  });
  $('discard').addEventListener('click', () => ask('Discard this draft preview?', `It’s deleted, and “${shown.doc.name}” stays as it is. This can’t be undone.`, ['Discard', () => decide('draft-discard')]));

  // --- The AI's suggestions: how many are still to decide, opening a list of them all ---
  const deciding = $('deciding'), toDecide = $('to-decide'), list = $('suggestions');
  let suggested = []; // [{ id, title, page, state }] (Markdown has no pages)
  function showList(open) {
    list.hidden = !open;
    toDecide.setAttribute('aria-expanded', String(open));
    if (!open) return;
    list.style.bottom = `${bar.offsetHeight - 2}px`;
    list.replaceChildren(...suggested.map((s) => {
      const b = el('button', s.state);
      b.setAttribute('role', 'menuitem');
      b.innerHTML = SUGGESTION[s.state].icon;
      b.append(el('span', '', s.title), el('small', '', [s.state !== 'open' && SUGGESTION[s.state].name, s.page && `Page ${s.page}`].filter(Boolean).join(' · ')));
      b.addEventListener('click', () => { showList(false); openSuggestion(s.id); });
      return b;
    }));
  }
  function suggest(all) {
    suggested = all;
    const left = all.filter((s) => s.state === 'open').length;
    deciding.hidden = !left;
    toDecide.textContent = `${left} to decide`;
    toDecide.title = 'Your AI’s suggestions still to accept or reject';
    showList(!list.hidden && !!left);
    place();
  }
  toDecide.addEventListener('click', () => showList(list.hidden));
  addEventListener('pointerdown', (e) => { if (!list.hidden && !list.contains(e.target) && !toDecide.contains(e.target)) showList(false); }, true);
  addEventListener('blur', () => showList(false));
  addEventListener('keydown', (e) => {
    if (list.hidden) return;
    if (e.key === 'Escape') { showList(false); toDecide.focus(); }
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const all = [...list.children];
      all[(all.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : all.length - (document.activeElement === toDecide ? 0 : 1))) % all.length]?.focus({ focusVisible: true });
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }, true);

  // --- Zoom and layout ---
  for (const name of ['zoom-out', 'zoom-reset', 'zoom-in']) $(name).addEventListener('click', () => act(name));
  // (Pressed again, back to one page under another.)
  for (const name of ['two', 'book', 'board']) $(`layout-${name}`).addEventListener('click', () => act(layout === name ? 'layout-single' : `layout-${name}`));

  // The middle shows only where it's clear of what's either side.
  function place() {
    if (bar.hidden) return;
    middle.style.visibility = '';
    const left = button.hidden ? bar.getBoundingClientRect().left : button.parentElement.getBoundingClientRect().right;
    const right = Math.min(bar.getBoundingClientRect().right, ...[deciding, $('preview-controls')].filter((o) => !o.hidden).map((o) => o.getBoundingClientRect().left));
    const { left: from, right: to } = middle.getBoundingClientRect();
    if (from < left + GAP || to > right - GAP) middle.style.visibility = 'hidden';
    card.style.bottom = `${bar.offsetHeight - 2}px`;
  }
  new ResizeObserver(place).observe(bar);

  let library = null;
  const know = (now) => { library = now; find(now); };
  listen('library-changed', ({ payload }) => {
    // This preview discarded, or written again since: the draft it was from, or the new one.
    const to = payload.moved?.[draft], was = shown;
    if (to && was) return goTo({ name: was.doc.name, doc: to, variation: was.variation.id }, true);
    know(payload.library);
  });
  invoke('library').then(know, () => know(null)).then(() => { if (shown?.preview && new URLSearchParams(location.search).has('compare')) compare(...both()); });
  return {
    suggest,
    // The draft showing is another, its page not opened again (a table's, changed by hand: table.js).
    moveTo(id) { draft = id; find(library); },
    update(state) {
      layout = state.layout;
      bar.hidden = !state.pages;
      find(library);
      $('zoom-reset').textContent = `${Math.round(state.zoom * 100)}%`;
      $('zoom-out').disabled = state.zoom <= ZOOMS[0] + 1e-3;
      $('zoom-in').disabled = state.zoom >= ZOOMS.at(-1) - 1e-3;
      $('layout-two').hidden = state.pages < 2;
      $('layout-book').hidden = state.pages < 3;
      // (A table's: as a board, if it has a choice column to group its rows by.)
      $('layout-board').hidden = !state.board;
      $('layout-divider').hidden = $('layout-two').hidden && $('layout-board').hidden;
      for (const name of ['two', 'book', 'board']) $(`layout-${name}`).setAttribute('aria-pressed', String(layout === name));
      place();
    },
  };
}

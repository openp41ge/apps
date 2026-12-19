// The row along the bottom of a document, as the Electron app has (the user's choice, 2026-12-19), so
// the pages have the rest of the card: the draft showing at the left, opening a list of its
// variation's drafts; in the middle, zoom and how the pages are laid out, which are in the card's ⋯
// menu too, so they go where the card's too narrow for them. (What can be done about a draft goes at
// the right, once the AI can write one.)
//
// `draft`: the id of the draft showing, and `variation` the one it's read in (a draft can be in several); `act(name)`: does one of pdf.js's `acts`. Gives
// `update({ zoom, pages, layout })`, which shows the row once there are pages.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const GAP = 12; // the least space between the draft's button and the middle

export function createDocBar({ draft, variation: chosen, act, least, most }) {
  const bar = $('bar'), button = $('draft'), label = $('draft-label'), card = $('drafts'), middle = $('view-controls');
  let shown = null; // { doc, variation, n }: the draft showing, in the library
  let layout = 'single';

  // --- The draft ---
  const nameOf = (n, total) => (n ? `Draft ${n} of ${total}` : 'Original');
  function find(library) {
    shown = null;
    for (const doc of library?.documents ?? []) for (const variation of doc.variations) {
      const n = variation.drafts.findIndex((d) => d.id === draft);
      if (n >= 0 && (!shown || variation.id === chosen)) shown = { doc, variation, n };
    }
    button.hidden = !shown;
    if (shown) {
      const { doc, variation, n } = shown, which = nameOf(n, variation.drafts.length - 1);
      // (A variation other than the original is named before the draft.)
      label.textContent = variation.id === 'original' ? which : `${variation.name} · ${which}`;
      button.title = variation.drafts[n].summary ?? (n ? doc.name : `${doc.name}, as it was added`);
    }
    if (!card.hidden) fill();
    place();
  }
  function fill() {
    card.replaceChildren();
    if (!shown) return setOpen(false);
    const { doc, variation, n: now } = shown;
    if (variation.id !== 'original') card.append(el('p', 'heading', variation.name));
    variation.drafts.map((d, n) => ({ d, n })).reverse().forEach(({ d, n }) => {
      const option = el('button', 'draft-option');
      option.setAttribute('role', 'menuitemradio');
      option.setAttribute('aria-checked', String(n === now));
      const when = new Date(d.at).toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' });
      option.append(el('strong', '', n ? `Draft ${n}` : 'Original'), el('span', '', [when, d.summary].filter(Boolean).join(' · ')));
      option.addEventListener('click', () => {
        setOpen(false);
        // (In this one's place, so going back leads to where the document was opened from.)
        if (n !== now) location.replace(`pdf.html?${new URLSearchParams({ name: doc.name, doc: d.id, variation: variation.id })}`);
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

  // --- Zoom and layout ---
  for (const name of ['zoom-out', 'zoom-reset', 'zoom-in']) $(name).addEventListener('click', () => act(name));
  // (Pressed again, back to one page under another.)
  for (const name of ['two', 'book']) $(`layout-${name}`).addEventListener('click', () => act(layout === name ? 'layout-single' : `layout-${name}`));

  // The middle shows only where it's clear of the draft's button.
  function place() {
    if (bar.hidden) return;
    middle.style.visibility = '';
    const left = button.hidden ? bar.getBoundingClientRect().left : button.getBoundingClientRect().right;
    if (middle.getBoundingClientRect().left < left + GAP) middle.style.visibility = 'hidden';
  }
  new ResizeObserver(place).observe(bar);

  listen('library-changed', ({ payload }) => find(payload.library));
  invoke('library').then(find, () => find(null));
  return {
    update(state) {
      layout = state.layout;
      bar.hidden = !state.pages;
      $('zoom-reset').textContent = `${Math.round(state.zoom * 100)}%`;
      $('zoom-out').disabled = state.zoom <= least + 1e-3;
      $('zoom-in').disabled = state.zoom >= most - 1e-3;
      $('layout-two').hidden = $('layout-divider').hidden = state.pages < 2;
      $('layout-book').hidden = state.pages < 3;
      for (const name of ['two', 'book']) $(`layout-${name}`).setAttribute('aria-pressed', String(layout === name));
      place();
    },
  };
}

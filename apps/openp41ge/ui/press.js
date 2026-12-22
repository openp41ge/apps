// The long press that picks a passage of a card's document, a PDF (pdf.js) or Markdown (note.js), to
// start a thread about, and the bars its words are marked with (passages.css).
const { emitTo } = window.__TAURI__.event;

// Held still for a moment, the pointer picks a passage (the user's design, plans/2026-12-18-threads.md):
// the words highlighted, if it's on them, else the sentence, heading, list item or cell there. A ring
// is drawn round the pointer as it's held, so it's clear something's about to happen; moving, which is
// selecting or dragging, or letting go before it closes, calls it off. No ring shows where there's
// nothing to pick.
const HOLD = 500, SHOW_AFTER = 130, STILL = 4;

// `highlighted(x, y)`: the words highlighted there, if any; `guess(x, y, target)`: what's there
// otherwise, in its own time; `picked(parts, chosen)`: given either, `chosen` the first. Gives whether
// one's been picked and the press that did it isn't over.
export function longPress({ view, on, can, highlighted, guess, picked }) {
  let held = false;
  on.addEventListener('pointerdown', async (down) => {
    if (down.button !== 0 || !down.isPrimary || down.shiftKey || down.metaKey || down.ctrlKey || down.altKey || !can(down)) return;
    const { clientX: x, clientY: y } = down, began = performance.now();
    // (Looked at before the press itself lets go of what was highlighted.)
    let parts = highlighted(x, y), chosen = !!parts, ring = null, over = false;
    const timers = [];
    const off = () => {
      over = true;
      timers.forEach(clearTimeout);
      ring?.remove();
      for (const [kind, f] of ends) removeEventListener(kind, f, true);
    };
    const ends = [['pointermove', (m) => { if (Math.hypot(m.clientX - x, m.clientY - y) > STILL) off(); }], ['pointerup', off], ['pointercancel', off], ['wheel', off], ['keydown', off], ['blur', (b) => { if (b.target === window) off(); }]]; // (not a field's blur, as the press takes the keys)
    for (const [kind, f] of ends) addEventListener(kind, f, true);
    try { parts ??= await guess(x, y, down.target); } catch { /* nothing there to pick */ }
    if (over) return;
    if (!parts) return off();
    const after = (ms, f) => timers.push(setTimeout(f, Math.max(0, began + ms - performance.now())));
    after(SHOW_AFTER, () => {
      ring = Object.assign(document.createElement('div'), { className: 'ring' });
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
      picked(parts, chosen);
    });
  }, true);
  // What ends the press that picked it, a click, a menu or a drag of the words, does nothing more.
  const letGo = () => { if (held) emitTo('main', 'passage-let-go', { view }); return setTimeout(() => { held = false; document.body.classList.remove('held'); }); };
  for (const kind of ['pointerup', 'pointercancel']) addEventListener(kind, letGo, true);
  addEventListener('blur', (e) => { if (e.target === window) letGo(); });
  for (const kind of ['click', 'contextmenu', 'dragstart', 'selectstart']) addEventListener(kind, (e) => { if (held) { e.preventDefault(); e.stopPropagation(); } }, true);
  return () => held;
}

// One bar a line, over the spaces between its pieces and whatever their sizes.
export function barsFrom(places) {
  const lines = [];
  for (const r of places) {
    const l = lines.findLast((o) => Math.min(o.bottom, r.bottom) - Math.max(o.top, r.top) > 0.4 * Math.min(o.bottom - o.top, r.height) && r.left - o.right < 3 * r.height && o.left - r.right < 3 * r.height);
    if (l) Object.assign(l, { left: Math.min(l.left, r.left), right: Math.max(l.right, r.right), top: Math.min(l.top, r.top), bottom: Math.max(l.bottom, r.bottom) });
    else lines.push({ left: r.left, right: r.right, top: r.top, bottom: r.bottom });
  }
  return lines.map((l) => ({ left: l.left - 2, right: l.right + 2, top: l.top - 1, bottom: l.bottom + 1 }));
}
// A card made from a passage's thread, in a topic: a button beside the thread's that opens it.
export const CARD = '<svg viewBox="0 0 24 24"><rect x="4" y="3.5" width="16" height="17" rx="2.5"/><path d="M8 9h8M8 13h8M8 17h5"/></svg>';
export const BUBBLE = '<svg viewBox="0 0 24 24"><path d="M20 12a8 8 0 0 1-11.6 7.1L4 20l1-4.2A8 8 0 1 1 20 12z"/></svg>';

// A passage among its page's words, to change: the page's, faded, the passage's strong, with a pin at
// each end to drag (the user's choice, 2026-12-19: SmartDoc's, margin-review.js's quoteCard, which
// worked well). `text` is the page's, `breaks` where a line break ends a block (the others are only
// lines', and run on); `moved(start, end)` is told as it changes.
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });

export function quoteCard({ text, breaks, start, end }, moved) {
  const card = el('div', 'among'), ends = new Set(breaks);
  const words = (from, to, into) => {
    for (const m of text.slice(from, to).matchAll(/\n|[^\S\n]+|\S+/g)) {
      const at = from + m.index;
      if (m[0] === '\n') into.append(ends.has(at) ? el('br') : ' ');
      else if (!m[0].trim()) into.append(m[0]);
      else {
        const w = el('span', 'word', m[0]);
        Object.assign(w.dataset, { s: at, e: at + m[0].length });
        into.append(w);
      }
    }
  };
  const pin = (edge) => {
    const p = Object.assign(el('span', `pin ${edge}`), { tabIndex: 0, ariaLabel: edge === 'start' ? 'Drag to change where it starts' : 'Drag to change where it ends' });
    p.dataset.edge = edge;
    p.setAttribute('role', 'slider');
    p.setAttribute('aria-label', edge === 'start' ? 'Where it starts' : 'Where it ends');
    return p;
  };
  const paint = () => {
    const scroll = card.scrollTop, keys = document.activeElement?.dataset?.edge;
    card.replaceChildren();
    words(0, start, card);
    const chosen = el('span', 'chosen');
    words(start, end, chosen);
    // Each pin inside the word it's at, so it wraps with it.
    const inside = chosen.querySelectorAll('.word');
    inside[0]?.prepend(pin('start'));
    inside[inside.length - 1]?.append(pin('end'));
    card.append(chosen);
    words(end, text.length, card);
    card.scrollTop = scroll;
    if (keys) card.querySelector(`.pin.${keys}`)?.focus({ preventScroll: true });
  };
  paint();
  // Opened at the passage, a third of the way down; again once it's first given its size, until the
  // user scrolls it or takes hold of a pin.
  let touched = false;
  const toPassage = () => { if (!touched) card.scrollTop = Math.max(0, card.querySelector('.chosen').offsetTop - card.clientHeight / 3); };
  new ResizeObserver(toPassage).observe(card);
  card.addEventListener('wheel', () => { touched = true; }, { passive: true });

  const change = (edge, w) => {
    const s = Number(w.dataset.s), e = Number(w.dataset.e);
    // (Never past the other pin: a word at least stays.)
    if (edge === 'start' && s < end && s !== start) start = s;
    else if (edge === 'end' && e > start && e !== end) end = e;
    else return;
    paint();
    moved(start, end);
  };
  // The word at a point: on the line at its height, however short that is, the nearest one along it
  // (the user's find, 2026-12-19: past the end of a short line, a word above or below was nearer).
  const nearest = (x, y) => {
    const all = [...card.querySelectorAll('.word')].map((w) => { const r = w.getBoundingClientRect(); return { w, r, middle: (r.top + r.bottom) / 2 }; });
    if (!all.length) return null;
    const line = all.reduce((a, b) => (Math.abs(b.middle - y) < Math.abs(a.middle - y) ? b : a));
    const off = ({ r }) => Math.max(r.left - x, x - r.right, 0);
    return all.filter((o) => Math.abs(o.middle - line.middle) < line.r.height / 2).reduce((a, b) => (off(b) < off(a) ? b : a)).w;
  };
  // (`lift`: how far from the middle of its line the pin was taken hold of, its knob being off it.)
  let dragging = null, at = null, lift = 0, frame = 0;
  const follow = () => { const w = dragging && at && nearest(at.x, at.y - lift); if (w) change(dragging, w); };
  // Near its top or bottom while dragging, it scrolls, faster the nearer.
  const edgeScroll = () => {
    frame = 0;
    if (!dragging) return;
    const r = card.getBoundingClientRect(), up = r.top + 28 - at.y, down = at.y - r.bottom + 28, was = card.scrollTop;
    card.scrollTop += up > 0 ? -Math.min(14, up / 2) : down > 0 ? Math.min(14, down / 2) : 0;
    if (card.scrollTop !== was) follow();
    frame = requestAnimationFrame(edgeScroll);
  };
  card.addEventListener('pointerdown', (e) => {
    const p = e.target.closest?.('.pin');
    if (!p || e.button !== 0) return;
    e.preventDefault();
    touched = true;
    dragging = p.dataset.edge;
    at = { x: e.clientX, y: e.clientY };
    const r = p.getBoundingClientRect();
    lift = e.clientY - (r.top + r.bottom) / 2;
    try { card.setPointerCapture(e.pointerId); } catch {}
    card.classList.add('dragging');
    frame ||= requestAnimationFrame(edgeScroll);
  });
  card.addEventListener('pointermove', (e) => { if (dragging) { at = { x: e.clientX, y: e.clientY }; follow(); } });
  const stop = () => { dragging = null; card.classList.remove('dragging'); cancelAnimationFrame(frame); frame = 0; };
  for (const kind of ['pointerup', 'pointercancel', 'lostpointercapture']) card.addEventListener(kind, stop);
  // With the keys, a word at a time.
  card.addEventListener('keydown', (e) => {
    const edge = e.target.dataset?.edge, by = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key];
    if (!edge || !by) return;
    e.preventDefault();
    touched = true;
    const all = [...card.querySelectorAll('.word')], i = all.findIndex((w) => (edge === 'start' ? Number(w.dataset.s) >= start : Number(w.dataset.e) >= end));
    if (all[i + by]) change(edge, all[i + by]);
    card.querySelector('.pin:focus')?.scrollIntoView({ block: 'nearest' });
  });
  return card;
}

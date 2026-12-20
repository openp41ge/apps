// A draft preview beside the draft it was written from, as in the Electron app (its compare.js): pages
// side by side scrolling together, what's gone marked red on the left, what's new green on the right,
// each change marked along the scrollbar too, and gone to one by one. Only the words are compared, so
// text that has just moved to another line or page isn't a change.
//
// `el`: where it's shown, and `track` the marks over its scrollbar; `open(id)` gives a draft's
// document; `words(p)` lays a page's text over it, and `bars(p, start, end)` and `boxOver` place a mark
// on it, as pdf.js does for its own pages.
import { createSteps } from './compare-steps.js';
import { readingOrder } from './passages.js';
import { diffPages } from './word-diff.js';
const node = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const GAP = 16, PAD = 24, MOST_PIXELS = 16e6;

export function createCompare({ el, track, open, words, bars, boxOver }) {
  let ticket = 0; // closing or opening again stops what's under way
  let pages = [], docs = [], seen = null;
  const steps = createSteps({ el, track });

  function fit() {
    const room = (el.clientWidth - GAP - 2 * PAD) / 2;
    if (!pages.length || room <= 0) return;
    const scale = room / Math.max(...pages.map((p) => p.w));
    for (const p of pages) {
      p.scale = scale;
      p.el.style.width = `${Math.floor(p.w * scale + 0.01)}px`;
      p.el.style.height = `${Math.round(p.h * scale)}px`;
      p.el.style.setProperty('--total-scale-factor', String(scale));
    }
    steps.draw();
    clearTimeout(settling);
    settling = setTimeout(() => pages.filter((p) => p.near).forEach(draw), 200);
  }
  let settling = 0;
  new ResizeObserver(fit).observe(el);

  async function draw(p) {
    const scale = Math.min(p.scale * (devicePixelRatio || 1), Math.sqrt(MOST_PIXELS / (p.w * p.h)));
    if (p.drawnAt === scale) return;
    p.drawnAt = scale;
    const viewport = p.page.getViewport({ scale });
    const canvas = Object.assign(node('canvas'), { width: Math.max(1, Math.floor(viewport.width)), height: Math.max(1, Math.floor(viewport.height)) });
    try { await p.page.render({ canvas, viewport }).promise; } catch { return; }
    if (p.drawnAt !== scale) return;
    p.canvas?.remove();
    p.el.prepend(canvas);
    p.canvas = canvas;
  }

  function close() {
    ticket++;
    seen?.disconnect();
    docs.forEach((d) => d.destroy());
    pages = [];
    docs = [];
    steps.clear();
    el.replaceChildren();
  }

  // `before` and `after`: { id, name }.
  async function show(before, after) {
    close();
    const mine = ++ticket;
    const rows = node('div', 'compare-pages'), head = steps.begin(before.name, after.name);
    el.replaceChildren(rows, head);
    el.scrollTop = 0;
    try {
      docs = [open(before.id), open(after.id)];
      const both = await Promise.all(docs.map((d) => d.promise));
      if (mine !== ticket) return;
      const sides = [[], []];
      seen = new IntersectionObserver((entries) => {
        for (const e of entries) {
          const p = pages.find((o) => o.el === e.target);
          if (!p) continue;
          p.near = e.isIntersecting;
          if (p.near) draw(p); else { p.canvas?.remove(); p.canvas = null; p.drawnAt = 0; }
        }
      }, { root: el, rootMargin: '100% 0px' });
      for (let n = 1; n <= Math.max(...both.map((d) => d.numPages)); n++) for (const [i, doc] of both.entries()) {
        if (n > doc.numPages) { rows.append(node('div')); continue; } // (keeps the one opposite in its column)
        const page = await doc.getPage(n), { width: w, height: h } = page.getViewport({ scale: 1 });
        if (mine !== ticket) return;
        const p = { n, page, w, h, el: node('div', 'page'), scale: 1, canvas: null, drawnAt: 0 };
        sides[i].push(p);
        pages.push(p);
        rows.append(p.el);
      }
      fit();
      for (const p of pages) { seen.observe(p.el); await words(p); if (mine !== ticket) return; }
      const found = diffPages(...sides.map((side) => side.map((p) => p.model.text)), sides.map((side) => side.map((p) => readingOrder(p.items, p.page.getViewport({ scale: 1 }).transform))));
      steps.found(found.map((change) => ['removed', 'added'].flatMap((kind, i) => change[kind].flatMap(({ page, start, end }) => {
        const p = sides[i][page - 1];
        return bars(p, start, end).map((r) => { const m = boxOver(p, r, `change ${kind}`); p.el.append(m); return m; });
      }))), 'No text changes');
    } catch (error) {
      if (mine === ticket) steps.failed();
      console.log(`not compared: ${error?.message ?? error}`);
    }
  }
  return { show, close };
}

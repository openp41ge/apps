// A draft preview beside the draft it was written from, as in the Electron app (its compare.js): pages
// side by side scrolling together, what's gone marked red on the left, what's new green on the right,
// each change marked along the scrollbar too, and gone to one by one. Only the words are compared, so
// text that has just moved to another line or page isn't a change.
//
// `el`: where it's shown, and `track` the marks over its scrollbar; `open(id)` gives a draft's
// document; `words(p)` lays a page's text over it, and `bars(p, start, end)` and `boxOver` place a mark
// on it, as pdf.js does for its own pages.
import { readingOrder } from './passages.js';
import { diffPages } from './word-diff.js';
const node = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const GAP = 16, PAD = 24, MOST_PIXELS = 16e6;

export function createCompare({ el, track, open, words, bars, boxOver }) {
  let ticket = 0; // closing or opening again stops what's under way
  let pages = [], docs = [], changes = [], at = -1, seen = null; // changes: each one's marks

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
    drawTrack();
    clearTimeout(settling);
    settling = setTimeout(() => pages.filter((p) => p.near).forEach(draw), 200);
  }
  let settling = 0;
  new ResizeObserver(fit).observe(el);

  // Where each change is along the scrollbar, what's gone on the left half of the strip and what's new
  // on the right, as the pages are: all bright, until they're gone through, then only the one gone to.
  function drawTrack() {
    const top = el.getBoundingClientRect().top - el.scrollTop, height = el.scrollHeight || 1;
    track.replaceChildren(...changes.flatMap((marks, i) => ['removed', 'added'].flatMap((kind) => {
      const first = marks.find((m) => m.classList.contains(kind));
      if (!first) return [];
      const tick = node('i', `${kind}${at < 0 || at === i ? '' : ' dim'}`);
      tick.style.top = `${((first.getBoundingClientRect().top - top) / height) * 100}%`;
      return [tick];
    })));
  }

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

  function step(by, status) {
    const total = changes.length;
    at = at < 0 ? (by > 0 ? 0 : total - 1) : (at + by + total) % total;
    el.classList.add('stepping'); // (the others fade)
    for (const m of el.querySelectorAll('.change.current')) m.classList.remove('current');
    changes[at].forEach((m) => m.classList.add('current'));
    const to = (changes[at].find((m) => m.classList.contains('added')) ?? changes[at][0])?.getBoundingClientRect();
    if (to) el.scrollTo({ top: el.scrollTop + to.top - el.getBoundingClientRect().top - el.clientHeight / 2, behavior: 'smooth' });
    status.textContent = `Change ${at + 1} of ${total}`;
    drawTrack();
  }

  function close() {
    ticket++;
    seen?.disconnect();
    docs.forEach((d) => d.destroy());
    pages = [];
    docs = [];
    changes = [];
    at = -1;
    el.classList.remove('stepping');
    el.replaceChildren();
    track.replaceChildren();
  }

  // `before` and `after`: { id, name }.
  async function show(before, after) {
    close();
    const mine = ++ticket;
    const status = node('span', 'status', 'Comparing…'), nav = node('div', 'capsule'), head = node('div', 'compare-head'), rows = node('div', 'compare-pages');
    const button = (name, path, by) => {
      const b = node('button', 'icon');
      b.innerHTML = `<svg viewBox="0 0 24 24"><path d="${path}"/></svg>`;
      Object.assign(b, { title: name, disabled: true });
      b.setAttribute('aria-label', name);
      b.addEventListener('click', () => step(by, status));
      return b;
    };
    const steps = [button('Previous change', 'M15 6l-6 6 6 6', -1), button('Next change', 'M9 6l6 6-6 6', 1)];
    status.setAttribute('role', 'status');
    nav.append(steps[0], status, steps[1]);
    head.append(node('div', 'capsule side removed', before.name), nav, node('div', 'capsule side added', after.name));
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
      changes = found.map((change) => ['removed', 'added'].flatMap((kind, i) => change[kind].flatMap(({ page, start, end }) => {
        const p = sides[i][page - 1];
        return bars(p, start, end).map((r) => { const m = boxOver(p, r, `change ${kind}`); p.el.append(m); return m; });
      })));
      status.textContent = !found.length ? 'No text changes' : found.length === 1 ? '1 change' : `${found.length} changes`;
      for (const b of steps) b.disabled = !found.length;
      drawTrack();
    } catch (error) {
      if (mine === ticket) status.textContent = 'Couldn’t compare';
      console.log(`not compared: ${error?.message ?? error}`);
    }
  }
  return { show, close };
}

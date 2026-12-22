// A table card's table (table.js), drawn only where it's in sight, with some rows more above and below,
// so a very big one is as quick as a small one (the user's choice, 2026-12-21: "some tables may get VERY
// big"). Rows it hasn't drawn are room of the height they're thought to have, made right once they're
// drawn; its columns' widths are worked out once, from some of its rows (all of a small one's), and
// kept, so they don't change as it scrolls. Each cell knows its row and column (`data-row`, `data-col`).
import { cellTd, head } from './table-draw.js';

const node = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const OVER = 800; // (px drawn beyond what's in sight, above and below)
const SAMPLE = 200; // (rows its columns are measured with)

// `scroller`: what it scrolls in; `zoom()`: the page's zoom; `drawn()`: told each time rows are drawn;
// `widths`: the columns' the user's set, in em, by id.
export function gridOf(t, names, go, scroller, { zoom, drawn, widths: set = {} }) {
  const columns = t.columns ?? [], rows = t.rows ?? [], n = rows.length, place = new Map(rows.map((r, i) => [r.id, i]));
  const table = node('table', 'virtual'), cols = node('colgroup'), top = node('thead'), body = node('tbody'), line = node('tr');
  line.append(...columns.map(head));
  top.append(line);
  const spacer = () => { const tr = node('tr', 'spacer'), td = node('td'); td.colSpan = Math.max(1, columns.length); tr.append(td); return tr; };
  const above = spacer(), below = spacer();
  body.append(above, below);
  table.append(cols, top, body);

  const rowTr = (i) => {
    const row = rows[i], tr = node('tr', i === n - 1 ? 'last' : '');
    tr.dataset.row = row.id;
    tr.append(...columns.map((c) => cellTd(c, row, row.cells?.[c.id], names?.get(c.table), go)));
    return tr;
  };

  // Its columns as wide as some of its rows need, or as the user's made them, in em, so they grow with
  // the zoom; and it as wide as the room it's in at least, the last column having what's left over.
  let widths = [];
  function apply() {
    cols.replaceChildren(...widths.map((w, i) => { const col = node('col'); if (i < widths.length - 1) col.style.width = `${w.toFixed(2)}em`; return col; }));
    table.style.width = `max(100%, ${widths.reduce((a, b) => a + b, 0).toFixed(2)}em)`;
  }
  function size() {
    const probe = node('table', 'probe'), probeHead = node('thead'), probeBody = node('tbody'), probeLine = node('tr');
    probeLine.append(...columns.map(head));
    probeHead.append(probeLine);
    const picked = n <= SAMPLE ? rows.map((_, i) => i) : [...Array(SAMPLE / 2).keys(), ...Array.from({ length: SAMPLE / 2 }, (_, k) => Math.floor(SAMPLE / 2 + (k * (n - SAMPLE / 2)) / (SAMPLE / 2)))];
    probeBody.append(...picked.map(rowTr));
    probe.append(probeHead, probeBody);
    // (In room wider than it'll ever be, so nothing's squeezed.)
    const room = node('div', 'probe-room');
    room.append(probe);
    table.after(room);
    const em = parseFloat(getComputedStyle(probe).fontSize) || 13.5;
    // (A couple of pixels over, so what just fits isn't wrapped by rounding.)
    widths = [...probeLine.children].map((th, i) => set[columns[i].id] ?? (Math.ceil(th.getBoundingClientRect().width) + 2) / em);
    room.remove();
    apply();
  }

  // Each row's height at zoom 1 once drawn (0 until then); the rest are thought to be as tall as the
  // first drawn were on average.
  const heights = new Float64Array(n);
  let usual = 0, from = 0, to = 0;
  const drawnRows = new Map(); // place -> tr
  function positions() {
    const z = zoom(), u = (usual || 36), at = new Float64Array(n + 1);
    for (let i = 0; i < n; i++) at[i + 1] = at[i] + (heights[i] || u) * z;
    return at;
  }
  // (The first row whose bottom is below `y`.)
  const rowAt = (at, y) => { let lo = 0, hi = n; while (lo < hi) { const mid = (lo + hi) >> 1; if (at[mid + 1] > y) hi = mid; else lo = mid + 1; } return lo; };
  // Where its rows begin, in what it scrolls in.
  const rowsTop = () => above.getBoundingClientRect().top - scroller.getBoundingClientRect().top - scroller.clientTop + scroller.scrollTop;

  function render(force = false) {
    if (!table.isConnected || !n) return;
    for (let pass = 0; pass < 4; pass++) {
      const at = positions(), view = scroller.scrollTop - rowsTop();
      const a = rowAt(at, view - OVER), b = Math.min(n, rowAt(at, view + scroller.clientHeight + OVER) + 1);
      if (!force && a === from && b === to) break;
      force = false;
      from = a; to = b;
      for (const i of drawnRows.keys()) if (i < a || i >= b) drawnRows.delete(i);
      const trs = [];
      for (let i = a; i < b; i++) { if (!drawnRows.has(i)) drawnRows.set(i, rowTr(i)); trs.push(drawnRows.get(i)); }
      above.firstChild.style.height = `${at[a]}px`;
      below.firstChild.style.height = `${at[n] - at[b]}px`;
      body.replaceChildren(above, ...trs, below);
      // Measured; what's in sight kept where it was, as rows above it turn out taller or shorter.
      const z = zoom(), first = rowAt(at, view);
      let shift = 0, changed = false, sum = 0;
      trs.forEach((tr, k) => {
        const i = a + k, h = tr.getBoundingClientRect().height / z;
        sum += h;
        if (Math.abs(h - heights[i]) < 0.5) return;
        if (i < first) shift += (h - (heights[i] || usual || 36)) * z;
        heights[i] = h;
        changed = true;
      });
      if (!usual && trs.length) { usual = sum / trs.length; changed = true; }
      if (shift) scroller.scrollTop += shift;
      if (!changed) break;
      force = true; // (drawn again with what was measured)
    }
    drawn();
  }

  return {
    table, size, render,
    // A column made wider or narrower, by hand (no narrower than 3em); and how wide each is.
    setWidth(i, em) { widths[i] = Math.max(3, em); apply(); },
    widthOf: (i) => widths[i],
    // Its rows drawn again, as what's in them has changed.
    refresh() { drawnRows.clear(); render(true); },
    // A row brought into sight, about the middle, and drawn.
    reveal(row) {
      const i = place.get(row);
      if (i === undefined) return;
      const at = positions();
      scroller.scrollTop = rowsTop() + at[i] - scroller.clientHeight / 2;
      render(true);
    },
    // Where a row is among them, and the first in sight.
    placeOf: (row) => place.get(row),
    firstInSight: () => rowAt(positions(), scroller.scrollTop - rowsTop() + top.getBoundingClientRect().height),
  };
}

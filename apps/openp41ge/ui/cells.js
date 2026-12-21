// Cells of a table among the rows round them, to change, in a thread's card while its first message is
// written: SmartSpec's (schemas.js's cellsCard; the user's choice, 2026-12-21: "be sure to include the
// table cell selection that was in the threads on the electron apps"). The cells chosen strong, the
// rest faded, one line round the shape they make together. A click on a cell adds it or takes it out,
// and dragging over cells does the same to each, as the first did; in any shape (SmartSpec's user's
// choice: corners made only rectangles). At least one stays.
import { inOrder, outlineOf } from './table-draw.js';

const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const key = (row, column) => `${row}\n${column}`;

// `words`: the rows as table-draw.js's asWords gives them; `cells`: [{ row, column }];
// `moved(cells)` is told as they change, in the order they're read.
export function cellsCard(words, cells, moved) {
  const card = el('div', 'among cells'), room = el('div', 'cells-room'), grid = el('table');
  const chosen = new Set(cells.map((c) => key(c.row, c.column)));
  const top = el('tr');
  top.append(...words.columns.map((c) => el('th', '', c.name)));
  const body = el('tbody');
  for (const row of words.rows) {
    const tr = el('tr');
    tr.append(...words.columns.map((c) => {
      const td = el('td', '', row.cells[c.id]);
      Object.assign(td.dataset, { row: row.id, col: c.id });
      return td;
    }));
    body.append(tr);
  }
  const head = el('thead');
  head.append(top);
  grid.append(head, body);
  const outline = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  outline.classList.add('cells-outline');
  room.append(grid, outline);
  card.append(room);

  const isOn = (td) => chosen.has(key(td.dataset.row, td.dataset.col));
  const paint = () => {
    for (const td of body.querySelectorAll('td')) td.classList.toggle('chosen', isOn(td));
    const box = grid.getBoundingClientRect();
    outline.setAttribute('width', String(box.width));
    outline.setAttribute('height', String(box.height));
    outline.innerHTML = `<path d="${outlineOf(grid, isOn, box)}"/>`;
  };
  paint();
  // Drawn again as the card's width changes, and opened at the cells, a third of the way down and
  // in sight beside the rows' names (kept at the left), until the user scrolls it or picks.
  let touched = false;
  new ResizeObserver(() => {
    paint();
    const first = body.querySelector('td.chosen');
    if (!touched && first) { card.scrollTop = Math.max(0, first.offsetTop - card.clientHeight / 3); card.scrollLeft = Math.max(0, first.offsetLeft + first.offsetWidth + 12 - card.clientWidth); }
  }).observe(grid);
  card.addEventListener('wheel', () => { touched = true; }, { passive: true });

  let adding = null;
  const apply = (td) => {
    if (!td || !body.contains(td)) return;
    const id = key(td.dataset.row, td.dataset.col);
    if (adding === chosen.has(id) || (!adding && chosen.size === 1)) return;
    if (adding) chosen.add(id); else chosen.delete(id);
    paint();
    moved(inOrder([...chosen].map((one) => { const [row, column] = one.split('\n'); return { row, column }; }), words));
  };
  const cellAt = (x, y) => document.elementFromPoint(x, y)?.closest?.('td[data-row]');
  card.addEventListener('pointerdown', (e) => {
    const td = e.target.closest?.('td[data-row]');
    if (!td || e.button !== 0) return;
    e.preventDefault();
    touched = true;
    adding = !td.classList.contains('chosen');
    try { card.setPointerCapture(e.pointerId); } catch {}
    apply(td);
  });
  card.addEventListener('pointermove', (e) => { if (adding !== null) apply(cellAt(e.clientX, e.clientY)); });
  for (const kind of ['pointerup', 'pointercancel', 'lostpointercapture']) card.addEventListener(kind, () => { adding = null; });
  return card;
}

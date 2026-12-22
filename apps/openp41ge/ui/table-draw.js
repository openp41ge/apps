// A table of the library's (src/table.rs) drawn, for its card (table.js), and two drafts of one
// compared: what's changed between them marked in one table, rows and columns gone or new in their
// places, and each cell changed with what it held struck through beside what it holds now.
const node = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });

// Each type's mark, at the head of its columns.
export const TYPE_ICONS = {
  text: '<path d="M5 7h14M5 12h14M5 17h9"/>',
  number: '<path d="M9 4 7 20M17 4l-2 16M4 9h16M3 15h16"/>',
  date: '<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M4 10h16M9 3v4M15 3v4"/>',
  choice: '<circle cx="12" cy="12" r="8"/><path d="m9 11 3 3 3-3"/>',
  check: '<rect x="4" y="4" width="16" height="16" rx="3"/><path d="m8.5 12 2.5 2.5 4.5-5"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
};
const list = (o, key) => (Array.isArray(o?.[key]) ? o[key] : []);
// A choice's colour, by where it is among its column's options.
const HUES = [210, 30, 140, 280, 0, 50, 180, 320, 100, 250];

// What's in a cell, drawn. `names`: for a link column, its table's rows' names by id (a Map), if
// it could be read; `go(table, row)` opens one.
export function cellOf(column, value, names, go) {
  const out = document.createDocumentFragment();
  // (A check's box is there empty too, for a click: table.html shows it as it's pointed at.)
  if ((value == null || value === '') && column.type !== 'check') return out;
  switch (column.type) {
    case 'number': out.append(typeof value === 'number' ? value.toLocaleString([], { maximumFractionDigits: 10 }) : `${value}`); break;
    case 'date': {
      const [day, time] = `${value}`.split('T'), at = new Date(`${day}T12:00`);
      out.append(Number.isNaN(at.getTime()) ? `${value}` : `${at.toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' })}${time ? `, ${time}` : ''}`);
      break;
    }
    case 'choice': {
      const at = list(column, 'options').indexOf(value), pill = node('span', at < 0 ? 'pill plain' : 'pill', `${value}`);
      if (at >= 0) pill.style.setProperty('--hue', HUES[at % HUES.length]);
      out.append(pill);
      break;
    }
    case 'check': { const box = node('span', value ? 'box on' : 'box'); box.setAttribute('role', 'checkbox'); box.setAttribute('aria-checked', String(!!value)); box.setAttribute('aria-label', value ? 'Yes' : 'No'); out.append(box); break; }
    case 'link': {
      const chips = node('span', 'chips');
      for (const id of Array.isArray(value) ? value : [value]) {
        const name = names?.get(id);
        if (name === undefined) { chips.append(node('span', 'pill plain gone-to', names ? 'Not there' : id)); continue; }
        const chip = node('button', 'pill', name || 'Untitled');
        chip.type = 'button';
        chip.title = `Open “${name || 'Untitled'}”`;
        chip.addEventListener('click', () => go?.(column.table, id));
        chips.append(chip);
      }
      out.append(chips);
      break;
    }
    default: out.append(node('span', 'text', `${value}`));
  }
  return out;
}
export function head(column) {
  const th = node('th');
  th.dataset.col = column.id;
  th.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${TYPE_ICONS[column.type] ?? TYPE_ICONS.text}</svg>`;
  th.append(node('span', 'name', column.name));
  return th;
}
export const cellTd = (column, row, value, names, go) => {
  const td = node('td', column.type);
  Object.assign(td.dataset, { row: row.id, col: column.id });
  td.append(cellOf(column, value, names, go));
  return td;
};

// Two lists of things with ids as one, in the second's order, each of the first's that's gone put
// after the one it came after: [{ it, was, state: same | added | removed }].
export function merged(before, after) {
  const now = new Map(after.map((x) => [x.id, x])), then = new Map(before.map((x) => [x.id, x]));
  const out = after.map((it) => ({ it, was: then.get(it.id), state: then.has(it.id) ? 'same' : 'added' }));
  before.forEach((it, i) => {
    if (now.has(it.id)) return;
    let at = 0;
    for (let j = i - 1; j >= 0; j--) { const k = out.findIndex((o) => o.it.id === before[j].id); if (k >= 0) { at = k + 1; break; } }
    // (Right after it, so what's gone comes before anything that took its place.)
    out.splice(at, 0, { it, was: it, state: 'removed' });
  });
  return out;
}
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

// What's changed between two drafts of a table, in the second's order: { columns, rows } as `merged`
// gives them, and each column's, and each cell's, change: `renamed`, `retyped`, and for a cell
// `changed`.
export function diffTables(before, after) {
  // (One whose type's changed holds other things now: it's shown as gone, and a new one after it.)
  const columns = merged(list(before, 'columns'), list(after, 'columns')).flatMap((c) => (c.state === 'same' && c.was.type !== c.it.type
    ? [{ it: c.was, was: c.was, state: 'removed' }, { it: c.it, was: undefined, state: 'added' }] : [c])).map((c) => ({
    ...c, renamed: c.state === 'same' && c.was.name !== c.it.name,
    retyped: c.state === 'same' && (!same(c.was.options, c.it.options) || c.was.table !== c.it.table),
  }));
  const rows = merged(list(before, 'rows'), list(after, 'rows')).map((r) => ({
    ...r, cells: columns.map((c) => {
      if (r.state !== 'same' || c.state !== 'same') return { changed: false };
      const was = r.was.cells?.[c.it.id], now = r.it.cells?.[c.it.id];
      return { changed: !same(was, now) };
    }),
  }));
  return { columns, rows };
}

// The two drafts as one table, its changes marked. Gives it, and each change's marks, in order
// (compare-steps.js): a column gone, new or renamed; then each row gone, new, or with cells changed.
export function drawCompared(before, after, names) {
  const { columns, rows } = diffTables(before, after);
  const changes = [], mark = (it, how) => { it.classList.add('change', how); return it; };
  const table = node('table'), top = node('thead'), body = node('tbody'), line = node('tr');
  const byColumn = columns.map(() => []);
  columns.forEach((c, i) => {
    const th = head(c.it);
    if (c.state !== 'same') byColumn[i].push(mark(th, c.state));
    else if (c.renamed || c.retyped) {
      const name = th.querySelector('.name');
      if (c.renamed) name.replaceChildren(mark(node('del', '', c.was.name), 'removed'), mark(node('ins', '', c.it.name), 'added'));
      else name.replaceWith(mark(node('ins', 'name', c.it.name), 'added'));
      th.title = c.retyped ? (c.it.type === 'choice' ? `Its options were ${list(c.was, 'options').join(', ')}` : 'It links to another table now') : '';
      byColumn[i].push(...th.querySelectorAll('.change'));
    }
    line.append(th);
  });
  top.append(line);
  for (const r of rows) {
    const tr = node('tr'), mine = [];
    tr.dataset.row = r.it.id;
    columns.forEach((c, i) => {
      const column = c.it, td = node('td', column.type), names_ = names?.get(column.table);
      // (What it held, in a row or column gone; else what it holds.)
      const value = c.state === 'removed' ? r.was?.cells?.[column.id] : c.state === 'added' && r.state === 'removed' ? undefined : r.it.cells?.[column.id];
      if (r.state !== 'same') { td.append(cellOf(column, value, names_)); mine.push(mark(td, r.state)); }
      else if (c.state !== 'same') { td.append(cellOf(column, value, names_)); byColumn[i].push(mark(td, c.state)); }
      else if (r.cells[i].changed) {
        const was = r.was.cells?.[column.id], now = r.it.cells?.[column.id];
        if (was != null && was !== '') { const d = node('del'); d.append(cellOf(c.was, was, names?.get(c.was.table))); td.append(mark(d, 'removed')); mine.push(d); }
        if (now != null && now !== '') { const n = node('ins'); n.append(cellOf(column, now, names_)); td.append(mark(n, 'added')); mine.push(n); }
      } else td.append(cellOf(column, value, names_));
      tr.append(td);
    });
    if (mine.length) changes.push(mine);
    body.append(tr);
  }
  table.append(top, body);
  return { table, changes: [...byColumn.filter((m) => m.length), ...changes] };
}

// --- Cells a thread's on ---------------------------------------------------------------------------------

// What's in a cell, as words: as it's drawn, a check's Yes or No, a link's rows by name.
export function wordsOf(column, value, names) {
  if (value == null || value === '') return '';
  if (column.type === 'check') return value ? 'Yes' : 'No';
  if (column.type === 'link') return (Array.isArray(value) ? value : [value]).map((id) => names?.get(id) || id).join(', ');
  return cellOf(column, value, names).textContent;
}
// Some of a table's rows (`from` to `to`, by place) as words, for a thread's card to show them round
// the cells it's on: { columns: [{ id, name }], rows: [{ id, cells: { [column]: words } }] }.
export function asWords(t, names, from = 0, to = Infinity) {
  const columns = list(t, 'columns');
  return {
    columns: columns.map(({ id, name }) => ({ id, name })),
    rows: list(t, 'rows').slice(Math.max(0, from), to).map((row) => ({ id: row.id, cells: Object.fromEntries(columns.map((c) => [c.id, wordsOf(c, row.cells?.[c.id], names?.get(c.table))])) })),
  };
}
// A cell as the thread keeps it: its row's name, its column's, and what's in it (src/manager.rs puts
// the row's id before it, for the AI).
export function cellWords(words, row, column) {
  const r = words.rows.find((o) => o.id === row), c = words.columns.find((o) => o.id === column);
  if (!r || !c) return '';
  const name = r.cells[words.columns[0].id] ?? '';
  return `“${name || 'Untitled'}”, ${c.name}: ${r.cells[column] || '(empty)'}`;
}
// Cells in the order they're read, a row at a time.
export function inOrder(cells, words) {
  const row = new Map(words.rows.map((r, i) => [r.id, i])), column = new Map(words.columns.map((c, i) => [c.id, i]));
  return [...cells].sort((a, b) => (row.get(a.row) ?? 1e9) - (row.get(b.row) ?? 1e9) || (column.get(a.column) ?? 1e9) - (column.get(b.column) ?? 1e9));
}
// The line round cells chosen together (`on(td)`), in any shape, as SmartSpec drew it: each side of a
// chosen cell whose neighbour isn't chosen, on the line between them, so the sides meet at every
// corner, in or out. Its places are from `origin`'s top left (a DOMRect); a side on the table's own
// edge is drawn a pixel in, so the line's all inside it.
export function outlineOf(table, on, origin) {
  const rows = [...(table.tBodies[0]?.rows ?? [])], is = (r, c) => { const td = rows[r]?.cells[c]; return !!td && on(td); };
  const edge = table.getBoundingClientRect(), sides = [];
  const x = (v) => (Math.min(Math.max(v, edge.left + 1), edge.right - 1) - origin.left).toFixed(1);
  const y = (v) => (Math.min(Math.max(v, edge.top + 1), edge.bottom - 1) - origin.top).toFixed(1);
  rows.forEach((tr, r) => [...tr.cells].forEach((td, c) => {
    if (!on(td)) return;
    const at = td.getBoundingClientRect();
    if (!is(r - 1, c)) sides.push(`M${x(at.left)} ${y(at.top)}H${x(at.right)}`);
    if (!is(r + 1, c)) sides.push(`M${x(at.left)} ${y(at.bottom)}H${x(at.right)}`);
    if (!is(r, c - 1)) sides.push(`M${x(at.left)} ${y(at.top)}V${y(at.bottom)}`);
    if (!is(r, c + 1)) sides.push(`M${x(at.right)} ${y(at.top)}V${y(at.bottom)}`);
  }));
  return sides.join('');
}

// --- Sorted ----------------------------------------------------------------------------------------------

// A table's rows in another order, by one of its columns (`dir`: asc or desc), only as it's shown: the
// order the AI keeps them in is the table's own. Empty cells go last either way; rows the same stay in
// their order. A choice sorts by its options' order, a link by its rows' names (`names`, by table).
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
export function sortedRows(t, by, dir, names) {
  const column = list(t, 'columns').find((c) => c.id === by), rows = list(t, 'rows');
  if (!column) return rows;
  const options = list(column, 'options'), sign = dir === 'desc' ? -1 : 1;
  const keyOf = (value) => {
    if (value == null || value === '' || (Array.isArray(value) && !value.length)) return null;
    switch (column.type) {
      case 'number': { const n = Number(value); return Number.isNaN(n) ? null : n; }
      case 'check': return value ? 1 : 0;
      case 'choice': { const i = options.indexOf(value); return i < 0 ? options.length : i; }
      case 'link': return wordsOf(column, value, names?.get(column.table));
      default: return `${value}`;
    }
  };
  const keyed = rows.map((row, i) => ({ row, i, key: keyOf(row.cells?.[by]) }));
  keyed.sort((a, b) => {
    if (a.key === null || b.key === null) return (a.key === null) - (b.key === null) || a.i - b.i;
    const by_ = typeof a.key === 'number' && typeof b.key === 'number' ? a.key - b.key : collator.compare(`${a.key}`, `${b.key}`);
    return sign * by_ || a.i - b.i;
  });
  return keyed.map((k) => k.row);
}

// --- The board -------------------------------------------------------------------------------------------

// A table as a board, as SmartPlan's were (the user's choice, 2026-12-21: a way of viewing a table, so
// boards need no card of their own): its rows as cards in lanes, one for each option of a choice
// column (`by`), in the table's order, and one for those with none, if there are. A card is its row's
// name, then what else it has, each knowing its row and column as a cell does (`data-row`, `data-col`).
export const laneOf = (column, value) => (list(column, 'options').includes(value) ? value : '');
export function drawBoard(t, by, names, go) {
  const columns = list(t, 'columns'), column = columns.find((c) => c.id === by), [first] = columns;
  const board = node('div', 'board'), lanes = node('div', 'lanes');
  const rows = list(t, 'rows'), lanesOf = new Map([...list(column, 'options'), ''].map((v) => [v, []]));
  for (const row of rows) lanesOf.get(laneOf(column, row.cells?.[by])).push(row);
  if (!lanesOf.get('').length) lanesOf.delete('');
  for (const [value, its] of lanesOf) {
    const lane = node('section', 'lane'), head = node('header'), cards = node('div', 'cards');
    lane.dataset.value = value;
    head.append(value ? cellOf(column, value) : node('span', 'none', `No ${column.name}`), node('span', 'count', String(its.length)));
    for (const row of its) {
      const card = node('article', 'row-card');
      card.dataset.row = row.id;
      const title = node('div', 'title', `${row.cells?.[first.id] ?? ''}` || 'Untitled');
      if (first.type !== 'text') title.replaceChildren(cellOf(first, row.cells?.[first.id], names?.get(first.table), go));
      Object.assign(title.dataset, { row: row.id, col: first.id });
      card.append(title);
      for (const c of columns.slice(1)) {
        const value = row.cells?.[c.id];
        if (c.id === by || value == null || value === '' || value === false || (Array.isArray(value) && !value.length)) continue;
        const field = node('div', `field ${c.type}`);
        Object.assign(field.dataset, { row: row.id, col: c.id });
        field.append(node('span', 'label', c.name), cellOf(c, value, names?.get(c.table), go));
        card.append(field);
      }
      cards.append(card);
    }
    lane.append(head, cards);
    lanes.append(lane);
  }
  board.append(lanes);
  return board;
}
// What moving a row on the board changes: its lane's value, if that's another (`lane` '': none), and its
// place, after the card that's now above it, or before the one below it (`above`, `below`: row ids, or
// null), if that's not where it is.
export function boardMove(t, by, row, lane, above, below) {
  const rows = list(t, 'rows').map((r) => r.id), column = list(t, 'columns').find((c) => c.id === by);
  const had = list(t, 'rows').find((r) => r.id === row), changes = [];
  if (!had || !column) return changes;
  if (laneOf(column, had.cells?.[by]) !== lane) changes.push({ do: 'set', row, column: by, value: lane || null });
  const others = rows.filter((id) => id !== row);
  const after = above ?? (below ? others[others.indexOf(below) - 1] ?? null : undefined);
  if (after === undefined) return changes;
  const at = rows.indexOf(row);
  if ((after === null && at === 0) || (after !== null && rows[at - 1] === after)) return changes;
  changes.push({ do: 'move_row', row, after });
  return changes;
}

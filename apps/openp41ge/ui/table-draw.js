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
  if (value == null || value === '') return out;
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
    case 'check': { const box = node('span', value ? 'box on' : 'box'); box.setAttribute('role', 'img'); box.setAttribute('aria-label', value ? 'Yes' : 'No'); out.append(box); break; }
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
function head(column) {
  const th = node('th');
  th.dataset.col = column.id;
  th.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${TYPE_ICONS[column.type] ?? TYPE_ICONS.text}</svg>`;
  th.append(node('span', 'name', column.name));
  return th;
}
const cellTd = (column, row, value, names, go) => {
  const td = node('td', column.type);
  Object.assign(td.dataset, { row: row.id, col: column.id });
  td.append(cellOf(column, value, names, go));
  return td;
};

// The table, drawn: each cell knows its row and column (`data-row`, `data-col`).
export function drawTable(t, names, go) {
  const table = node('table'), top = node('thead'), body = node('tbody'), line = node('tr');
  const columns = list(t, 'columns');
  line.append(...columns.map(head));
  top.append(line);
  for (const row of list(t, 'rows')) {
    const tr = node('tr');
    tr.dataset.row = row.id;
    tr.append(...columns.map((c) => cellTd(c, row, row.cells?.[c.id], names?.get(c.table), go)));
    body.append(tr);
  }
  table.append(top, body);
  return table;
}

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

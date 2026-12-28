// Code a thread's about, in its card while its first message is written (the user's choice,
// 2026-12-28): not a passage's pins, but the file's statements one level at a time, as flow.rs's
// levels gives them. A row is a whole statement, any block in it folded to a line to step into; the
// trail above steps back out. Rows are picked whole, by a click (shift for a run), so a block is in
// or not, from outside, or partly, from inside; a pick inside a block is that whole block a level
// up. Long pressed on a name, it's about that name until a row's picked, and again once none is.
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });

// The levels down to the innermost one holding lines from..=to in one of its rows' blocks: each
// { rows, block (the one it's inside, null at the top), row (the row holding that block, a level up) }.
export function levelPath(rows, from, to) {
  const path = [{ rows, block: null, row: -1 }];
  for (;;) {
    const { rows: here } = path.at(-1);
    const i = here.findIndex((r) => r.f <= from && r.t >= to);
    const kid = i < 0 ? null : here[i].in.find((b) => b.f <= from && b.t >= to);
    if (!kid || !kid.rows.length) return path;
    path.push({ rows: kid.rows, block: kid, row: i });
  }
}
// The rows of a level with any of lines from..=to.
export function rowsOver(rows, from, to) {
  return rows.flatMap((r, i) => (r.f <= to && r.t >= from ? [i] : []));
}
// What's picked, as parts for the thread: each run of rows one after another, its lines and code.
export function partsOf(rows, chosen, lines, file) {
  const out = [];
  for (const i of [...chosen].sort((a, b) => a - b)) {
    const last = out.at(-1);
    if (last && last.next === i) { last.to = rows[i].t; last.next = i + 1; } else out.push({ file, from: rows[i].f, to: rows[i].t, next: i + 1 });
  }
  return out.map(({ file: f, from, to }) => ({ file: f, from, to, text: lines.slice(from - 1, to).join('\n') }));
}
// A row's lines to show: those not inside its blocks, each block a fold to step into.
export function shownLines(row) {
  const out = [];
  let n = row.f;
  for (const b of row.in) {
    for (; n < b.f; n++) out.push({ n });
    out.push({ fold: b });
    n = b.t + 1;
  }
  for (; n <= row.t; n++) out.push({ n });
  return out;
}

// (A step's name in the trail without the words in front that don't say what it is: `class
// NextNodeServer`, not `export default class …`, the user's ask, 2026-12-28.)
const MODIFIERS = /^(?:(?:export|default|declare|public|private|protected|static|readonly|abstract|override|async|pub(?:\([^)]*\))?|unsafe|extern(?:\s+"[^"]*")?|final|internal|open)\s+)+/;
const short = (s, most = 34) => { const t = s.trim().replace(MODIFIERS, '').replace(/\s*\{$/, ''); return t.length > most ? `${t.slice(0, most - 1)}…` : t; };

// `ref`: { file, lines, rows (code_levels'), from, to (where it was pressed), token ({ line, start,
// end, text }, or null) }; `moved(parts)` is told as what's picked changes.
export function codeCard(ref, moved) {
  const { file, lines, token } = ref;
  const card = el('div', 'among code-ref'), trail = el('div', 'trail'), list = el('div', 'rows mono'), inner = el('div', 'rows-in');
  list.append(inner);
  card.append(trail, list);
  let path = levelPath(ref.rows, ref.from, ref.to);
  const level = () => path.at(-1);
  // (Pressed on a name: none picked, it's about the name. On a part: the rows it's over.)
  let chosen = new Set(token ? [] : rowsOver(level().rows, ref.from, ref.to));
  let lastClicked = null;
  const tell = () => {
    const { rows } = level();
    if (chosen.size || !token) return moved(partsOf(rows, chosen, lines, file));
    // (Just the name: the statement it's in, with it.)
    const i = rows.findIndex((r) => r.f <= token.line && r.t >= token.line);
    const [part] = partsOf(rows, new Set([Math.max(0, i)]), lines, file);
    moved([{ ...part, token }]);
  };
  const lineEl = (n) => {
    const row = el('div', 'line'), text = lines[n - 1] ?? '';
    row.append(el('span', 'n', n));
    const t = el('span', 't');
    if (token && !chosen.size && token.line === n) t.append(text.slice(0, token.start), el('mark', 'name', text.slice(token.start, token.end)), text.slice(token.end));
    else t.textContent = text;
    row.append(t);
    return row;
  };
  // (`scrollTo`: false to leave the list where it is.)
  const draw = (scrollTo = true) => {
    const { rows } = level();
    trail.replaceChildren();
    path.forEach((p, k) => {
      if (k) trail.append(el('span', 'sep', '›'));
      // (A block by its statement's first line that isn't a comment: `for (…) {`.)
      const row = k && path[k - 1].rows[p.row];
      let first = row ? row.f : 0;
      while (row && first < p.block.f - 1 && /^\s*(\/\/|\/\*|\*|#(?![[!])|--)/.test(lines[first - 1] ?? '')) first++;
      const name = k ? short(lines[first - 1] ?? '') : file.split('/').pop();
      if (k === path.length - 1) { trail.append(el('span', 'here', name)); return; }
      const b = Object.assign(el('button', 'up', name), { type: 'button' });
      b.addEventListener('click', () => out(k));
      trail.append(b);
    });
    inner.replaceChildren();
    rows.forEach((r, i) => {
      const box = el('div', 'stmt');
      box.dataset.i = i;
      if (chosen.has(i)) box.classList.add('chosen');
      if (token && !chosen.size && r.f <= token.line && r.t >= token.line) box.classList.add('has');
      for (const s of shownLines(r)) {
        if (s.n != null) { box.append(lineEl(s.n)); continue; }
        const fold = Object.assign(el('button', 'fold'), { type: 'button' });
        // (Indented as the block's own first line is, as though it were what's inside: the user's ask, 2026-12-28.)
        const indent = (lines.slice(s.fold.f - 1, s.fold.t).find((l) => l.trim()) ?? '').match(/^\s*/)[0];
        fold.append(el('span', 'n', '⋮'), el('span', 'pad', indent), el('span', 't', `${s.fold.t - s.fold.f + 1} line${s.fold.t === s.fold.f ? '' : 's'}: step in`));
        fold.addEventListener('click', (e) => { e.stopPropagation(); into(i, r.in.indexOf(s.fold)); });
        box.append(fold);
      }
      box.addEventListener('click', (e) => pick(i, e.shiftKey));
      inner.append(box);
    });
    const to = scrollTo && list.querySelector('.stmt.chosen, .stmt.has');
    if (scrollTo) list.scrollLeft = 0;
    if (to) requestAnimationFrame(() => {
      list.scrollTop = Math.max(0, to.offsetTop - list.clientHeight / 3);
      // (The name in sight, if it's further along its line than the card is wide.)
      const name = to.querySelector('mark.name');
      if (name && name.offsetLeft + name.offsetWidth > list.clientWidth) list.scrollLeft = name.offsetLeft - list.clientWidth / 3;
    });
  };
  const pick = (i, run) => {
    if (run && lastClicked != null) {
      const [a, b] = [Math.min(lastClicked, i), Math.max(lastClicked, i)];
      for (let k = a; k <= b; k++) chosen.add(k);
    } else if (chosen.has(i)) {
      // (At least one stays, unless it's about a name, which it's about again once none is.)
      if (chosen.size > 1 || token) chosen.delete(i);
    } else chosen.add(i);
    lastClicked = i;
    const was = list.scrollTop;
    draw(false);
    list.scrollTop = was;
    tell();
  };
  // Into a block of row i: all of it picked if the row was, none if it wasn't.
  const into = (i, b) => {
    const block = level().rows[i].in[b];
    const all = chosen.has(i);
    path = [...path, { rows: block.rows, block, row: i }];
    chosen = new Set(all ? block.rows.map((_, k) => k) : []);
    if (!token && !chosen.size) chosen.add(0);
    lastClicked = null;
    draw();
    tell();
  };
  // Out to level k: what was picked below is the row holding it, whole.
  const out = (k) => {
    const had = chosen.size > 0, via = path[k + 1].row;
    path = path.slice(0, k + 1);
    chosen = new Set(had ? [via] : []);
    lastClicked = null;
    draw();
    tell();
  };
  draw();
  tell();
  return card;
}

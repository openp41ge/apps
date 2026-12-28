// How a code card is laid out (code.js): kept apart, with nothing of the page's, so it can be tested
// (test/code.test.mjs). The user's design, 2026-12-23, from the wireframes they approved that day.

// Each file's colour, in the order the card comes to them; and each flow's, through a map.
export const FILE_COLOURS = ['#4a86ee', '#e0a040', '#4fd1bd', '#a98bf5', '#e46a9a', '#4fbf7a', '#f07a5a', '#9a9aa3'];
export const FLOW_COLOURS = ['#4a86ee', '#a98bf5', '#4fbf7a', '#e46a9a', '#e0a040', '#4fd1bd', '#f07a5a', '#c9c95a'];

// The files, a column each, in the order they're first come to: a new one opens on the right.
export const filesOf = (card) => [...new Set(card.parts.map((p) => p.file))];

// A part's line numbers beside an explanation `rows` lines long: every line when they fit, one to a
// row; else the first, a short ⋮ and the last, never a range on one line (the user's, 2026-12-23).
export function gutter(from, to, rows) {
  const n = to - from + 1;
  if (n <= Math.max(rows, 1)) return Array.from({ length: n }, (_, i) => String(from + i));
  const lead = Math.max(1, rows - 1);
  return [...Array.from({ length: lead }, (_, i) => String(from + i)), '⋮', String(to)];
}

// Where a part of what runs came from, said beside its title: the start, or the line before it,
// further down, back up, or in another file. `way`, its arrow: start, down, up or none.
export function cameFrom(prev, part, start) {
  if (!prev) return { way: 'start', note: start ? `where it starts: ${start}` : 'where it starts' };
  if (prev.file !== part.file) return { way: null, note: `from ${prev.file.split('/').pop()}, line ${prev.to}` };
  if (part.from === prev.to + 1) return { way: 'down', note: `next, from line ${prev.to}` };
  if (part.from > prev.to) return { way: 'down', note: `further down, from line ${prev.to}` };
  return { way: 'up', note: `back up, from line ${prev.to}` };
}

// A part's flows as a fill: one flow's colour, or all of them as diagonal stripes (the user's, 2026-12-23).
export function paint(colours, width = 6) {
  if (!colours.length) return null;
  if (colours.length === 1) return colours[0];
  return `repeating-linear-gradient(135deg, ${colours.map((c, i) => `${c} ${i * width}px ${(i + 1) * width}px`).join(', ')})`;
}

// Where each part goes, top to bottom, in the order given, from their heights: one after another,
// with a gap only where the order goes to another file (the user's, 2026-12-23). Each part is in its
// own file's column, so parts in other files leave room for one another.
export function stack(parts, heights, gap) {
  const tops = [];
  let at = 0;
  parts.forEach((p, i) => {
    if (i && parts[i - 1].file !== p.file) at += gap;
    tops.push(at);
    at += heights[i];
  });
  return { tops, height: at };
}

// The lines a part shows as code: two either side of it, faded (none on a side where the part next
// to it in its column follows straight on, as a map's do, so no line's shown twice); a ⋮ where lines
// weren't sent (a long part's middle). `lines`, the file's, by number; `total`, how many it has.
export function codeRows(lines, from, to, total, { before = 2, after = 2 } = {}) {
  const rows = [];
  for (let n = Math.max(1, from - before); n <= Math.min(total, to + after); n++) {
    if (lines[n] == null) { if (rows.at(-1)?.gap !== true) rows.push({ gap: true }); continue; }
    rows.push({ n, text: lines[n], faded: n < from || n > to });
  }
  return rows;
}

// Which parts are one after another in a column, so their shades alternate; a part again after the
// order's been in another file starts again.
export function shades(parts) {
  let n = 0;
  return parts.map((p, i) => { n = i && parts[i - 1].file === p.file ? n + 1 : 0; return n % 2; });
}

// The file map as the column's scroll bar (the user's choice, 2026-12-28: one strip, not the map
// beside a scroll bar, showing where in the file the view is). `spans`, a column's parts in order:
// the lines each covers (from, to) and where it's drawn (y, h). Which lines of the file are in view
// between `top` and `bottom`, counted in part of a line: a stretch for each run of parts on screen
// that follow on in the file, as a map's do; a flow's jump about it, so each is its own (none if
// none of the column's parts are in view). Parts `near` lines apart or less count as following on.
export function linesInView(spans, top, bottom, near = 3) {
  const at = (s, y) => s.from - 1 + ((s.to - s.from + 1) * Math.min(Math.max(y - s.y, 0), s.h)) / s.h;
  const runs = [];
  for (const s of spans) {
    if (!(s.h > 0 && s.y < bottom && s.y + s.h > top)) continue;
    const from = at(s, top), to = at(s, bottom), last = runs.at(-1);
    if (last && from >= last.to && from - last.to <= near) last.to = to;
    else runs.push({ from, to });
  }
  return runs;
}
// Where a line of the file is drawn, to scroll to it: in the part that has it, or the nearest part's
// edge if no part does.
export function yOfLine(spans, line) {
  let best = null, far = Infinity;
  for (const s of spans) {
    const into = Math.min(Math.max(line - (s.from - 1), 0), s.to - s.from + 1);
    const off = line < s.from - 1 ? s.from - 1 - line : line > s.to ? line - s.to : 0;
    if (off < far) { far = off; best = s.y + (s.h * into) / (s.to - s.from + 1); }
  }
  return best ?? 0;
}
// With none of a column's parts in view, the line the view is between parts at: the end of the last
// part above it, or the start of the first below (so its map still says where the view is).
export function lineBetween(spans, top) {
  const above = spans.filter((s) => s.y + s.h <= top).at(-1);
  return above ? above.to : (spans[0]?.from ?? 1) - 1;
}

// How a code card is laid out (code.js): kept apart, with nothing of the page's, so it can be tested
// (test/code.test.mjs). The user's design, 2026-12-23, from the wireframes they approved that day.

// Each file's colour, in the order the card comes to them; and each flow's, through a map.
export const FILE_COLOURS = ['#4a86ee', '#e0a040', '#4fd1bd', '#a98bf5', '#e46a9a', '#4fbf7a', '#f07a5a', '#9a9aa3'];
export const FLOW_COLOURS = ['#4a86ee', '#a98bf5', '#4fbf7a', '#e46a9a', '#e0a040', '#4fd1bd', '#f07a5a', '#c9c95a'];

// The files, a column each, in the order they're first come to: a new one opens on the right.
export const filesOf = (card) => [...new Set(card.parts.map((p) => p.file))];

// Each way a fork can go, its own colour, for its switch and its parts (the user's ask, 2026-12-28):
// the way the order goes first.
export const WAY_COLOURS = ['#3fb8a4', '#e0a040', '#e46a9a', '#a98bf5'];

// What runs, the ways picked at each fork (src/code.rs's fork: the parts after a fork's part are
// the way it's taken, `count` of them; its others, the other ways, each its own parts): the parts in
// order, as the card draws them, with each one's via, signature, first line that runs, key (what's
// kept for it: `#n` for the order's own n, `#n.w.m` for a way's), and the way it's in. `picks`, by
// the fork part's key, which way (0 the order's own). `forks`, for each fork shown: its part, its
// ways' names, which is picked, and the parts in it.
export function waysOf(parts, { vias = [], sigs = [], firsts = [], alts = {} } = {}, picks = {}) {
  const out = { parts: [], vias: [], sigs: [], firsts: [], keys: [], ways: [], forks: [] };
  const push = (p, via, sig, first, key, way) => { out.parts.push(p); out.vias.push(via ?? null); out.sigs.push(sig ?? null); out.firsts.push(first ?? p.from); out.keys.push(key); out.ways.push(way); };
  // (The order's parts from..=to, a fork's way taken inside another's as well: the innermost way a
  // part's in is its colour.)
  const run = (from, to, way, depth = 0) => {
    for (let i = from; i <= to; i++) {
      const p = parts[i];
      push(p, vias[i], sigs[i], firsts[i], `#${i}`, way);
      if (!p.fork?.others?.length) continue;
      const names = [p.fork.taken, ...p.fork.others.map((o) => o.when)];
      const picked = Math.min(Math.max(0, picks[`#${i}`] ?? 0), names.length - 1);
      const fork = { at: out.parts.length - 1, key: `#${i}`, names, picked, from: out.parts.length, depth };
      const count = Math.min(p.fork.count ?? 1, to - i);
      out.forks.push(fork);
      if (picked === 0) run(i + 1, i + count, { fork: fork.key, n: 0 }, depth + 1);
      else {
        const o = p.fork.others[picked - 1], a = alts[i]?.[picked - 1] ?? {};
        o.parts.forEach((q, m) => push(q, q.via, a.sigs?.[m], a.firsts?.[m], `#${i}.${picked}.${m}`, { fork: fork.key, n: picked }));
      }
      fork.to = out.parts.length - 1;
      i += count;
    }
  };
  run(0, parts.length - 1, null);
  return out;
}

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
// `via`: the call in the part before that leads here, { line, name }, worked out from the code
// (src/code.rs's vias_of); without one, no line's claimed but where the part before ends, next to it.
// via (flow.rs): { line, calls, into } a call; { returns } back after one; { callback }; "next".
export function cameFrom(prev, part, start, via) {
  if (!prev) return { way: 'start', note: start ? `where it starts: ${start}` : 'where it starts' };
  const short = (f) => f.split('/').pop(), other = prev.file !== part.file;
  const way = other ? null : part.from > prev.to ? 'down' : 'up';
  if (via?.calls) return { way, note: `${via.into ?? via.calls}(), called on ${other ? `${short(prev.file)} line` : 'line'} ${via.line}` };
  if (via?.returns) return { way, note: `${other ? `back in ${short(part.file)}, ` : 'back, '}after ${via.returns}() returns` };
  if (via?.callback) return { way, note: `run later, by ${via.callback}` };
  if (via?.branch) return { way, note: `when ${via.branch}` };
  if (other) return { way, note: `then in ${short(part.file)}` };
  if (part.from === prev.to + 1) return { way, note: `next, from line ${prev.to}` };
  return { way, note: part.from > prev.to ? 'further down' : 'back up' };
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
// `pulls`: for a part reached by a call shown in the part before, how far down that part the call is
// (its title put level with it, so the line between goes straight across: the user's choice,
// 2026-12-28), as far up as its own column leaves room for, and never above the part before.
// `spaced`: parts given the gap after the one before in their own file too (a call's line drawn in
// it), or, a number, a gap that wide (a fork's switch in it).
export function stack(parts, heights, gap, pulls = [], spaced = []) {
  const tops = [], ends = {};
  let at = 0, height = 0;
  parts.forEach((p, i) => {
    let top = at + (i && (parts[i - 1].file !== p.file || spaced[i]) ? (typeof spaced[i] === 'number' ? spaced[i] : gap) : 0);
    if (pulls[i] != null && i) top = Math.max(tops[i - 1] + pulls[i], tops[i - 1]);
    top = Math.max(top, ends[p.file] ?? 0);
    tops.push(top);
    at = ends[p.file] = top + heights[i];
    height = Math.max(height, at);
  });
  return { tops, height };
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

// The file map shows where the view is (the user's choice, 2026-12-28: the parts in view lit up, no
// box over it). `spans`, a column's parts in order: the lines each covers (from, to), where it's drawn
// (y, h) and its number (n). The numbers of those on screen between `top` and `bottom`.
export function seenParts(spans, top, bottom) {
  return spans.filter((s) => s.h > 0 && s.y < bottom && s.y + s.h > top).map((s) => s.n);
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

// The sentence of an explanation a place in it is in (a long press there starts a thread on it).
// (A full stop only before a space or the end: not next.ts's.)
const SENTENCES = /[^]*?(?:[.!?]+["')\]]*(?=\s|$)|$)\s*/g;
export function sentenceAt(text, at) {
  for (const m of text.matchAll(SENTENCES)) {
    const start = m.index, end = start + m[0].trimEnd().length;
    if (at < start + m[0].length) return { start: start + (m[0].length - m[0].trimStart().length), end };
  }
  return { start: 0, end: text.length };
}

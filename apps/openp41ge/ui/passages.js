// The passage at a point on a PDF's page: what a long press there, with nothing highlighted, is taken
// to be about (plans/2026-12-18-threads.md). The layout says first what it's part of, a block (a
// paragraph, heading, list item or table cell), from where its lines are, their size and font and the
// room between them; then the sentence in that block, never across its edges, so a heading doesn't
// run into the text under it. (SmartDoc's went by how long lines are, and did just that.)
//
// Pure, so it's tested without a page (test/passages.test.mjs). Places are offsets into the page's
// text as pdf.js has it: its items joined, with a line break after each that ends a line.

const BULLET = /^[•●○◦▪■□◆◇►▶➢✓✔§·‣∙*\-–—o\p{Co}]$/u;
const NUMBER = /^\(?(?:\d{1,3}|[a-z]|[ivxlc]{1,5})[.)]$/i;

// The page's pieces of text in reading order, each where it is on the page at scale 1 (y down).
function runsOf(content, [a, b, c, d, e, f]) {
  const runs = [];
  let at = 0;
  for (const item of content.items) {
    if (typeof item.str !== 'string') continue;
    const start = at, [ma, mb, mc, md, me, mf] = item.transform;
    at += item.str.length + (item.hasEOL ? 1 : 0);
    if (!item.str.trim()) continue;
    const h = Math.hypot(a * mc + c * md, b * mc + d * md) || item.height || 1;
    const along = [a * ma + c * mb, b * ma + d * mb], long = Math.hypot(...along) || 1;
    const x = a * me + c * mf + e, y = b * me + d * mf + f;
    const level = Math.abs(along[1]) < 0.02 * long && along[0] > 0;
    // (Turned text: its box, each piece a block of its own.)
    const ex = x + (along[0] / long) * item.width, ey = y + (along[1] / long) * item.width;
    runs.push({ start, end: start + item.str.length, str: item.str, font: item.fontName, h, level, x0: Math.min(x, ex), x1: Math.max(x, ex), y, top: level ? y - h : Math.min(y, ey) - h, bottom: level ? y + 0.25 * h : Math.max(y, ey) + h });
  }
  return runs;
}

// Pieces side by side on one line, up to a gap too wide to be a space (the next cell, or column).
function linesOf(runs) {
  const lines = [];
  for (const r of runs) {
    const l = lines.at(-1), last = l?.runs.at(-1);
    const marker = l && l.runs.length === 1 && (BULLET.test(last.str.trim()) || NUMBER.test(last.str.trim()));
    const gap = last ? r.x0 - last.x1 : 0, h = Math.max(l?.h ?? 0, r.h);
    // (A raised or lowered 2 is on the line, though not at its height.)
    if (l && r.level && last.level && Math.abs(r.y - l.y) < 0.6 * h && gap > -0.5 * h && gap < (marker ? 5 : 1.6) * h) {
      l.runs.push(r);
      if (r.h > l.h) Object.assign(l, { h: r.h, y: r.y });
      Object.assign(l, { end: r.end, x1: Math.max(l.x1, r.x1), top: Math.min(l.top, r.top), bottom: Math.max(l.bottom, r.bottom) });
    } else lines.push({ runs: [r], start: r.start, end: r.end, h: r.h, y: r.y, x0: r.x0, x1: r.x1, top: r.top, bottom: r.bottom, level: r.level });
  }
  for (const l of lines) {
    const first = l.runs[0].str.trim(), next = l.runs[1];
    // Its bullet or number, when there is one, set apart from its words.
    l.marked = !!next && (BULLET.test(first) || (NUMBER.test(first) && next.x0 - l.runs[0].x1 > 0.15 * l.h));
    const words = l.marked ? l.runs.slice(1) : l.runs;
    l.from = words[0].start + words[0].str.length - words[0].str.trimStart().length;
    l.text0 = words[0].x0;
    // (A word can be in pieces, its "fi" drawn apart from the rest: spaced only where the page is.)
    l.str = words.reduce((all, r, i) => all + (i && (r.start !== words[i - 1].end || r.x0 - words[i - 1].x1 > 0.15 * l.h) ? ' ' : '') + r.str, '').trim();
    l.fonts = new Map();
    for (const r of words) l.fonts.set(r.font, (l.fonts.get(r.font) ?? 0) + r.str.trim().length);
    l.size = words.reduce((best, r) => (r.str.length > best.str.length ? r : best)).h;
  }
  return lines;
}

const middle = (l) => (l.x0 + l.x1) / 2;
// Whether a line goes on from the one before it, by all but how full that one was.
function goesOn(block, b, pitch) {
  const a = block.at(-1), h = a.size, down = b.y - a.y;
  if (!a.level || !b.level || b.marked || down < 0.5 * h) return false;
  if (/\.{5}|…{2}|(?:\. ){4}/.test(a.str)) return false; // (a contents list's line, dots to its page number)
  if (Math.max(a.size, b.size) / Math.min(a.size, b.size) > 1.12) return false;
  const usual = block.length > 1 ? a.y - block.at(-2).y : pitch(h);
  if (down > Math.max(usual * 1.15, usual + 0.12 * h)) return false;
  if (Math.min(a.x1, b.x1) - Math.max(a.x0, b.x0) <= 0) return false;
  // Another font altogether (a bold title over its text), unless it's a line of the same size that
  // plainly runs on into the next.
  const runsOn = Math.abs(a.size - b.size) < 0.04 * h && a.x1 - a.x0 > 12 * h && /[\p{L},]$/u.test(a.str) && /^\p{Ll}/u.test(b.str);
  if (!runsOn && ![...a.fonts.keys()].some((f) => b.fonts.has(f))) return false;
  // Set in from the lines before: a new paragraph's first line. (Not if they're centred.)
  const left = block.length > 1 ? block.at(-1).x0 : a.text0;
  if (b.x0 > left + 0.8 * h && Math.abs(middle(a) - middle(b)) > 0.5 * h && Math.abs(a.x1 - b.x1) > 0.5 * h) return false;
  return true;
}

// A page's blocks, in reading order: { start, end (without its bullet), lines }.
export function blocksOf(content, transform) {
  const lines = linesOf(runsOf(content, transform));
  // How far apart the page sets its lines, for the size they are: the usual step between one and
  // the next below it. Nearer steps win where it's close, as paragraphs are further apart.
  const steps = new Map();
  lines.forEach((b, i) => {
    const a = lines[i - 1];
    if (!a?.level || !b.level || Math.abs(a.size - b.size) > 0.05 * a.size || Math.min(a.x1, b.x1) <= Math.max(a.x0, b.x0)) return;
    const step = Math.round(((b.y - a.y) / a.size) * 20) / 20;
    if (step > 0.8 && step < 3 && a.x1 - a.x0 > 12 * a.size) steps.set(step, (steps.get(step) ?? 0) + 1);
  });
  const common = [...steps].sort((a, b) => b[1] - a[1] || a[0] - b[0])[0]?.[0] ?? 1.35;
  const pitch = (h) => h * Math.max(common, 1.3);
  const groups = [];
  for (const l of lines) if (groups.length && goesOn(groups.at(-1), l, pitch)) groups.at(-1).push(l); else groups.push([l]);
  // A line that stopped with room for the next one's first word ended its paragraph.
  const blocks = [];
  for (const group of groups) {
    const right = Math.max(...group.map((l) => l.x1));
    let now = [group[0]];
    for (const b of group.slice(1)) {
      const a = now.at(-1), word = b.str.match(/^\S+/)[0].length;
      const room = right - a.x1, needs = ((b.x1 - b.text0) / Math.max(1, b.str.length)) * (word + 1) + 0.6 * b.size;
      const centred = Math.abs(middle(a) - middle(b)) < 0.3 * b.size && Math.abs(a.x0 - b.x0) > 0.3 * b.size;
      if (room > needs && !centred) { blocks.push(now); now = [b]; } else now.push(b);
    }
    blocks.push(now);
  }
  return blocks.map((ls) => ({ start: ls[0].from, end: ls.at(-1).end, lines: ls }));
}

// A page's lines in the order they're read by where they are, as places in its text: [[start, end)].
// A PDF has its words in the order they were drawn, which can be all its headings and then all its
// lists. Columns, with a clear gap between them down the whole of a part of the page, are read one
// after the other; otherwise it's split at its widest gap across, and each part read in turn.
export function readingOrder(content, transform) {
  const read = (lines) => {
    if (lines.length < 2) return lines;
    const gapAt = (from, to) => {
      const all = [...lines].sort((a, b) => a[from] - b[from]);
      let end = all[0][to], best = null;
      for (let i = 1; i < all.length; i++) {
        if (all[i][from] - end > (best?.gap ?? 0)) best = { gap: all[i][from] - end, first: all.slice(0, i), rest: all.slice(i) };
        end = Math.max(end, all[i][to]);
      }
      return best;
    };
    const columns = gapAt('x0', 'x1'), h = [...lines].sort((a, b) => a.size - b.size)[lines.length >> 1].size;
    if (columns && columns.gap > 0.8 * h && columns.first.length > 2 && columns.rest.length > 2) return [...read(columns.first), ...read(columns.rest)];
    const down = gapAt('top', 'bottom');
    if (down) return [...read(down.first), ...read(down.rest)];
    return [...lines].sort((a, b) => (Math.abs(a.y - b.y) > 0.5 * h ? a.y - b.y : a.x0 - b.x0));
  };
  return read(linesOf(runsOf(content, transform))).map((l) => [l.start, l.end]);
}

const segmenter = new Intl.Segmenter('en', { granularity: 'sentence' });
// A full stop that doesn't end a sentence: a title, "e.g.", an initial.
const SHORT = /(?:^|[\s(“"])(?:(?:Mr|Mrs|Ms|Dr|Prof|Sr|Jr|St|Mt|No|Nos|Fig|Figs|Eq|Sec|Ch|Vol|Art|pp?|vs|cf|approx|ca|etc|al|e\.g|i\.e|Inc|Ltd|Co)\.|\p{Lu}\.)\s*$/u;
// The sentences of a block, as [start, end) into the page's text, spacing left off.
export function sentencesOf(text, { start, end }) {
  // (A footnote's number after a full stop is no part of the sentence, nor of the next.)
  const body = text.slice(start, end).replace(/\s/g, ' ').replace(/(\p{L}[.!?]["”’)\]]*)(\d{1,3})(?=\s|$)/gu, (_, words, n) => words + ' '.repeat(n.length)), out = [];
  let from = 0;
  for (const { segment, index } of segmenter.segment(body)) {
    const to = index + segment.length;
    if (to < body.length && SHORT.test(body.slice(from, to))) continue;
    const words = body.slice(from, to);
    if (words.trim()) out.push([start + from + words.length - words.trimStart().length, start + from + words.trimEnd().length]);
    from = to;
  }
  return out;
}

// The passage at a point of the page (at scale 1), as { start, end }: the sentence there, or the whole
// of a block that's only one, and `at`, the character pressed. Null where there's nothing near enough
// to mean.
export function passageAt(text, blocks, x, y) {
  let best = null;
  for (const block of blocks) for (const line of block.lines) {
    const off = Math.hypot(Math.max(line.top - y, y - line.bottom, 0), Math.max(line.x0 - x, x - line.x1, 0) * 0.5);
    if (off < 1.5 * line.h && (!best || off < best.off)) best = { off, block, line };
  }
  if (!best) return null;
  const { block, line } = best;
  const run = line.runs.reduce((a, r) => { const off = Math.max(r.x0 - x, x - r.x1, 0); return !a || off < a.off ? { off, r } : a; }, null).r;
  const share = run.x1 > run.x0 ? Math.min(1, Math.max(0, (x - run.x0) / (run.x1 - run.x0))) : 0;
  const at = run.start + Math.min(run.str.length - 1, Math.floor(share * run.str.length));
  const all = sentencesOf(text, block);
  if (!all.length) return null;
  // (On the space between two: the one before it.)
  const [start, end] = all.findLast(([from]) => from <= at) ?? all[0];
  return { start, end, at };
}

// Where a line break in the page's text ends a block, rather than just a line.
export function breaksOf(text, blocks) {
  const out = new Set();
  for (const { start, end } of blocks) for (const at of [text.lastIndexOf('\n', start - 1), text.indexOf('\n', end)]) if (at >= 0 && start > 0) out.add(at);
  return [...out].sort((a, b) => a - b);
}

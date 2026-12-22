// A diagram drawn (diagram.js): each of its six kinds laid out by the app, nothing of where things go
// kept (src/diagram.rs), as the wireframes the user approved on 2026-12-22 have them:
// - flow: on a grid of even rows and columns, a box to a cell, top to bottom; going back dashed;
// - sequence: participants side by side, each message a row of the same height, numbered;
// - mind map: the center, its branches either side, each its own colour, lines two share striped;
// - timeline: events along a line, above and below by turns, today's or the next marked;
// - tree: the subject, its parts, then under each an outline to any depth, a point with its own
//   folded or not, a fold saying how many it holds;
// - quadrant: points on two scales, the quarters named, one shaded as where to start.
// Two drafts compared (diagram-diff.js) aren't drawn twice: each part a draft changes has its place
// tinted, green added, red removed, amber changed, with its sign and its own switch, Before or After,
// and Changed where its words were edited (the user's choices, 2026-12-22).
import { OWN, viewsOf, wordSegments } from './diagram-diff.js';

const NS = 'http://www.w3.org/2000/svg';
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const svgEl = (tag, attrs = {}) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v); return e; };
const FONT = '-apple-system, BlinkMacSystemFont, "Helvetica Neue", sans-serif';
const F = { label: `600 15px ${FONT}`, point: `13px ${FONT}`, about: `12.5px ${FONT}`, small: `600 12px ${FONT}`, head: `600 14px ${FONT}` };
// A mind map's branches' colours, in turn.
export const BRANCH = ['#4c8dff', '#3cc6b0', '#f0b45a', '#ef7b6b', '#b48cf2', '#5fc6e8', '#e889c0', '#9bc76a'];

let pen = null;
export function measure(text, font) {
  pen ??= document.createElement('canvas').getContext('2d');
  pen.font = font;
  return pen.measureText(`${text ?? ''}`).width;
}
// Words broken into lines no wider than `most`.
export function wrap(text, font, most) {
  const lines = [];
  for (const word of `${text ?? ''}`.split(/\s+/).filter(Boolean)) {
    const longer = lines.length ? `${lines.at(-1)} ${word}` : word;
    if (lines.length && measure(longer, font) <= most) lines[lines.length - 1] = longer;
    else lines.push(word);
  }
  return lines.length ? lines : [''];
}

// --- What's shown of each item ---------------------------------------------------------------------------

// Each list's items as they're drawn: { id, it (its fields, from the draft its view shows), mark,
// view, ghost (not in the draft its view shows: a place kept, saying so), gone (removed, shown as it
// was, faded) }. With nothing compared, each item as it is.
function itemsOf(d, list, cmp) {
  if (!cmp) return (d[list] ?? []).map((it) => ({ id: it.id, it }));
  const { order, marks, now, was, views } = cmp;
  const nowOf = new Map((now[list] ?? []).map((x) => [x.id, x])), wasOf = new Map((was[list] ?? []).map((x) => [x.id, x]));
  return (order[list] ?? []).map((id) => {
    const mark = marks.get(id), view = mark ? views.get(id) ?? 'after' : null;
    if (!mark) return { id, it: nowOf.get(id) };
    if (mark.sign === '+') return { id, it: mark.after, mark, view, ghost: view === 'before' };
    if (mark.sign === '−') return { id, it: mark.before, mark, view, ghost: view !== 'before', gone: view === 'before' };
    return { id, it: view === 'before' ? wasOf.get(id) : nowOf.get(id), mark, view };
  });
}
// The diagram's own fields, as its view of them shows.
function ownOf(cmp, d) {
  const mark = cmp?.marks.get(OWN);
  if (!mark) return { it: d };
  const view = cmp.views.get(OWN) ?? 'after';
  return { it: view === 'before' ? cmp.was : cmp.now, mark, view };
}
const signOf = (x) => (x.mark ? { '+': 'add', '−': 'del', '~': 'mod' }[x.mark.sign] : '');

// --- Drawing ---------------------------------------------------------------------------------------------

function canvas() {
  const root = el('div', 'diagram'), svg = svgEl('svg', { class: 'lines' }), defs = svgEl('defs');
  for (const c of ['line', 'add', 'del', 'mod', 'teal']) {
    const m = svgEl('marker', { id: `head-${c}`, viewBox: '0 0 10 10', refX: 9, refY: 5, markerWidth: 9, markerHeight: 9, markerUnits: 'userSpaceOnUse', orient: 'auto-start-reverse' });
    m.append(svgEl('path', { d: 'M0 0.5L10 5L0 9.5z', class: `head ${c}` }));
    defs.append(m);
  }
  const under = svgEl('g'), over = svgEl('g');
  svg.append(defs, under, over);
  const slots = el('div', 'slots'), things = el('div', 'things');
  root.append(slots, svg, things);
  return {
    root,
    // A box, at x, y.
    put(x, y, w, h, className, ...kids) {
      const box = el('div', className);
      Object.assign(box.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, ...(h != null && { height: `${h}px` }) });
      box.append(...kids);
      things.append(box);
      return box;
    },
    // A line through points: `head` an arrow at its end, `cls` its colour and look.
    line(points, { cls = 'line', head = false, dash = false, width = 2, low = false, title = '' } = {}) {
      const p = svgEl('path', { d: points.map((q, i) => `${i ? 'L' : 'M'}${q[0]} ${q[1]}`).join(' '), class: `${cls}${dash ? ' dash' : ''}`, 'stroke-width': width });
      if (head) p.setAttribute('marker-end', `url(#head-${cls.split(' ')[0]})`);
      if (title) p.append(Object.assign(svgEl('title'), { textContent: title }));
      (low ? under : over).append(p);
      return p;
    },
    // A line in several colours at once, striped (the user's ask, 2026-12-22: a line two branches share).
    striped(points, colours, width = 3) {
      const unique = [...new Set(colours)], d = points.map((q, i) => `${i ? 'L' : 'M'}${q[0]} ${q[1]}`).join(' '), dash = 6;
      unique.forEach((c, i) => {
        const p = svgEl('path', { d, class: 'branch', 'stroke-width': width, style: `stroke: ${c}` });
        if (unique.length > 1) { p.setAttribute('stroke-dasharray', `${dash} ${dash * (unique.length - 1)}`); p.setAttribute('stroke-dashoffset', `${-dash * i}`); }
        under.append(p);
      });
    },
    // A place a draft changed: tinted, its sign, and its switch.
    // `at`: its sign and switch along its top or bottom, or `mid`, beside what's in it, at its end
    // (`side` 1) or its start (-1).
    slot(x, y, w, h, item, onView, { at = 'top', word = true, side = 1 } = {}) {
      // (Wide enough for its switch.)
      if (at !== 'mid' && w < 196) { x -= (196 - w) / 2; w = 196; }
      const s = el('div', `slot ${signOf(item)}`);
      Object.assign(s.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
      slots.append(s);
      const row = el('div', `slot-row ${at}${side < 0 ? ' start' : ''}`), ROOM = 190;
      if (at === 'mid') Object.assign(row.style, { left: `${side < 0 ? x + 4 : x + w - ROOM - 4}px`, width: `${ROOM}px`, top: `${y + h / 2 - 11}px` });
      else Object.assign(row.style, { left: `${x}px`, width: `${w}px`, top: `${at === 'top' ? y + 4 : y + h - 26}px` });
      const sign = el('span', `sign ${signOf(item)}`);
      sign.append(el('b', '', item.mark.sign), ...(word ? [{ '+': 'Added', '−': 'Removed', '~': 'Changed' }[item.mark.sign]] : []));
      sign.title = { '+': 'Added in the draft preview', '−': 'Removed in the draft preview', '~': 'Changed in the draft preview' }[item.mark.sign];
      row.append(sign, switchOf(item, onView));
      things.append(row);
    },
    // Words, where a place keeps an item's room: not in one draft or the other.
    note(x, y, w, words, align = 'center') {
      const n = el('div', 'nothing', words);
      Object.assign(n.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, textAlign: align });
      things.append(n);
    },
    size(w, h) { Object.assign(root.style, { width: `${w}px`, height: `${h}px` }); svg.setAttribute('width', w); svg.setAttribute('height', h); svg.setAttribute('viewBox', `0 0 ${w} ${h}`); },
  };
}
// A marked item's switch: Before, After, and Changed where it's offered.
function switchOf(item, onView) {
  const seg = el('span', 'seg');
  seg.setAttribute('role', 'group');
  for (const v of viewsOf(item.mark)) {
    const b = el('button', '', v[0].toUpperCase() + v.slice(1));
    b.type = 'button';
    b.setAttribute('aria-pressed', String(v === item.view));
    b.title = { before: 'As it was before', after: 'As it is in the draft preview', changed: 'What changed in its words' }[v];
    b.addEventListener('click', (e) => { e.stopPropagation(); onView(item.id, v); });
    seg.append(b);
  }
  return seg;
}
// A field's words, with what changed marked when its view is Changed.
function words(item, key, className = '') {
  const span = el('span', className);
  const was = item.mark?.before?.[key], now = item.mark?.after?.[key];
  if (item.view === 'changed' && item.mark.fields?.includes(key) && was !== now) {
    for (const s of wordSegments(was ?? '', now ?? '')) span.append(s.kind === 'same' ? s.text : el(s.kind === 'removed' ? 'del' : 'ins', '', s.text));
  } else span.textContent = item.it?.[key] ?? '';
  return span;
}
// What a ghost says: not in the draft before, or not in the preview.
const ghostWords = (item, cmp, what = '') => (item.mark.sign === '+' ? `Not in ${cmp.wasName}` : `${what ? `“${what}” isn’t` : 'Not'} in the draft preview`);
// The words an item's room is made for: both drafts' if they changed, so its view changes nothing round it.
const both = (item, key) => (item.mark?.sign === '~' && item.mark.before?.[key] !== item.mark.after?.[key] ? `${item.mark.before?.[key] ?? ''} ${item.mark.after?.[key] ?? ''}` : item.it?.[key] ?? '');
const lineCls = (item) => (item.mark ? { '+': 'add', '−': 'del gone', '~': 'mod' }[item.mark.sign] : 'line');

// --- Flow -----------------------------------------------------------------------------------------------

// Each node's row and column: its rank by the longest way to it, links back to an earlier node left
// out (they're going back), each in its parent's column if it's free, else the next free to the right.
export function flowGrid(nodes, links) {
  const ids = nodes.map((n) => n.id), out = new Map(ids.map((id) => [id, []])), back = new Set();
  for (const l of links) if (out.has(l.from) && out.has(l.to)) out.get(l.from).push(l);
  const state = new Map();
  const visit = (id) => {
    state.set(id, 1);
    for (const l of out.get(id)) { const s = state.get(l.to); if (s === 1) back.add(l.id); else if (!s) visit(l.to); }
    state.set(id, 2);
  };
  for (const id of ids) if (!state.get(id)) visit(id);
  const forward = links.filter((l) => out.has(l.from) && out.has(l.to) && !back.has(l.id));
  const ins = new Map(ids.map((id) => [id, 0]));
  for (const l of forward) ins.set(l.to, ins.get(l.to) + 1);
  const rank = new Map(ids.map((id) => [id, 0])), ready = ids.filter((id) => !ins.get(id));
  while (ready.length) {
    const id = ready.shift();
    for (const l of forward.filter((x) => x.from === id)) {
      rank.set(l.to, Math.max(rank.get(l.to), rank.get(id) + 1));
      ins.set(l.to, ins.get(l.to) - 1);
      if (!ins.get(l.to)) ready.push(l.to);
    }
  }
  const place = new Map(), taken = new Set();
  const rows = Math.max(0, ...rank.values()) + 1;
  for (let r = 0; r < rows; r++) {
    const here = ids.filter((id) => rank.get(id) === r);
    const wants = (id) => {
      const parents = forward.filter((l) => l.to === id && place.has(l.from)).map((l) => place.get(l.from).col);
      return parents.length ? Math.min(...parents) : 0;
    };
    here.sort((a, b) => wants(a) - wants(b) || ids.indexOf(a) - ids.indexOf(b));
    for (const id of here) {
      let col = wants(id);
      while (taken.has(`${r} ${col}`)) col++;
      taken.add(`${r} ${col}`);
      place.set(id, { row: r, col });
    }
  }
  return { place, back };
}

const STEP_W = 200, DECIDE_W = 180, TERM_W = 150, GAP_X = 70;
function drawFlow(d, c, cmp, onView) {
  const nodes = itemsOf(d, 'nodes', cmp), links = itemsOf(d, 'links', cmp);
  // (Laid out with every link either draft has, so a switch moves nothing.)
  const all = cmp ? [...links.map((l) => l.it), ...links.filter((l) => l.mark?.sign === '~').map((l) => ({ ...l.mark.before, id: `${l.id} before` }))] : links.map((l) => l.it);
  const { place, back } = flowGrid(nodes.map((n) => n.it), all);
  const sizeOf = (n) => {
    const shape = n.it.shape ?? 'step';
    if (shape === 'start' || shape === 'end') return { w: TERM_W, h: 44 };
    if (shape === 'decision') return { w: DECIDE_W, h: Math.max(88, wrap(n.it.label, F.head, 104).length * 18 + 52) };
    const lines = wrap(n.it.label, F.label, STEP_W - 28).length + (n.it.description ? wrap(n.it.description, F.about, STEP_W - 28).length : 0);
    return { w: STEP_W, h: Math.max(56, 20 + lines * 19) };
  };
  const sizes = new Map(nodes.map((n) => [n.id, sizeOf(n)]));
  const CW = STEP_W + GAP_X, CH = Math.max(130, ...[...sizes.values()].map((s) => s.h + 66));
  const cols = Math.max(1, ...[...place.values()].map((p) => p.col + 1)), rows = Math.max(1, ...[...place.values()].map((p) => p.row + 1));
  const PAD = 24, LANES = 60;
  const cell = (id) => { const p = place.get(id); return { x: PAD + p.col * CW, y: PAD + p.row * CH, ...p }; };
  const boxOf = (id) => { const k = cell(id), s = sizes.get(id); return { ...k, cx: k.x + CW / 2, cy: k.y + CH / 2 + 8, w: s.w, h: s.h, left: k.x + CW / 2 - s.w / 2, right: k.x + CW / 2 + s.w / 2, top: k.y + CH / 2 + 8 - s.h / 2, bottom: k.y + CH / 2 + 8 + s.h / 2 }; };
  const free = (row, col) => ![...place.values()].some((p) => p.row === row && p.col === col);
  const shown = new Map(nodes.map((n) => [n.id, n]));
  // Cells of what a draft changed, under the rest.
  for (const n of nodes) {
    const k = cell(n.id);
    if (n.mark) c.slot(k.x + 2, k.y + 2, CW - 4, CH - 4, n, onView);
    if (n.ghost) c.note(k.x + 10, k.y + CH / 2, CW - 20, ghostWords(n, cmp));
  }
  // The lanes beside the columns that lines going round use, each its own.
  const lanes = new Map();
  const lane = (col) => { const n = lanes.get(col) ?? 0; lanes.set(col, n + 1); return PAD + (col + 1) * CW - 8 + n * 8; };
  for (const l of links) {
    if (l.ghost) continue;
    const from = shown.get(l.it.from), to = shown.get(l.it.to);
    if (!from || !to || from.ghost || to.ghost || !place.has(l.it.from) || !place.has(l.it.to)) continue;
    const a = boxOf(l.it.from), b = boxOf(l.it.to);
    const goingBack = back.has(l.id) || back.has(`${l.id} before`) || b.row < a.row || (b.row === a.row && l.it.from === l.it.to);
    let points, labelAt;
    if (goingBack) {
      // Round by the lane right of both, out of its side if nothing's in the way along its row, and
      // into the other's side the same way, else into its top from the gap above it.
      const most = Math.max(a.col, b.col), x = lane(most);
      const clear = (row, from) => Array.from({ length: most - from }, (_, i) => free(row, from + 1 + i)).every(Boolean);
      const out = clear(a.row, a.col) ? [[a.right, a.cy], [x, a.cy]] : [[a.cx, a.bottom], [a.cx, a.y + CH - 6], [x, a.y + CH - 6]];
      const into = clear(b.row, b.col) ? [[x, b.cy], [b.right, b.cy]] : [[x, b.y], [b.cx + 36, b.y], [b.cx + 36, b.top]];
      points = [...out, ...into];
      labelAt = { x: x - 6, y: (a.cy + b.cy) / 2, align: 'right' };
    } else if (b.row === a.row + 1 && a.col === b.col) {
      points = [[a.cx, a.bottom], [b.cx, b.top]];
      labelAt = { x: a.cx + 8, y: a.bottom + 6, align: 'left' };
    } else if (b.col > a.col && Array.from({ length: b.col - a.col - 1 }, (_, i) => free(a.row, a.col + 1 + i)).every(Boolean) && Array.from({ length: b.row - a.row - 1 }, (_, i) => free(a.row + 1 + i, b.col)).every(Boolean)) {
      // To the right and down: out of its side, along its row, then down into the top.
      points = [[a.right, a.cy], [b.cx, a.cy], [b.cx, b.top]];
      labelAt = { x: (a.right + Math.min(b.cx, b.left)) / 2, y: a.cy - 22, align: 'center' };
    } else if (a.col === b.col && Array.from({ length: b.row - a.row - 1 }, (_, i) => free(a.row + 1 + i, a.col)).every(Boolean)) {
      points = [[a.cx, a.bottom], [b.cx, b.top]];
      labelAt = { x: a.cx + 8, y: a.bottom + 6, align: 'left' };
    } else {
      const below = a.y + CH + 4, above = b.y + 10;
      if (b.row === a.row + 1) points = [[a.cx, a.bottom], [a.cx, below], [b.cx, below], [b.cx, b.top]];
      else { const x = lane(Math.max(a.col, b.col)); points = [[a.cx, a.bottom], [a.cx, below], [x, below], [x, above], [b.cx, above], [b.cx, b.top]]; }
      labelAt = { x: a.cx + 8, y: a.bottom + 4, align: 'left' };
    }
    c.line(points, { cls: lineCls(l), head: true, dash: goingBack || l.mark?.sign === '−', title: `${from.it.label} to ${to.it.label}${l.it.label ? `, ${l.it.label}` : ''}` });
    if (l.it.label) {
      const w = Math.min(160, measure(l.it.label, F.about) + 12);
      const x = labelAt.align === 'center' ? labelAt.x - w / 2 : labelAt.align === 'right' ? labelAt.x - w : labelAt.x;
      c.put(x, labelAt.y, w, null, `tag ${l.mark ? `${signOf(l)}` : ''}`, words(l, 'label'));
    }
  }
  for (const n of nodes) {
    if (n.ghost) continue;
    const b = boxOf(n.id), shape = n.it.shape ?? 'step';
    const box = c.put(b.left, b.top, b.w, b.h, `node ${shape} ${signOf(n)}${n.gone ? ' gone' : ''}`);
    if (shape === 'decision') box.append(svgDiamond(), words(n, 'label', 'label'));
    else box.append(words(n, 'label', 'label'));
    if (shape === 'step' && (n.it.description || n.mark?.before?.description)) box.append(words(n, 'description', 'about'));
    if (n.it.description && shape !== 'step') box.title = n.it.description;
  }
  c.size(PAD * 2 + cols * CW + LANES, PAD * 2 + rows * CH);
  return [
    ['step', 'Step'], ['decision', 'Decision'], ['term', 'Start or end'], ['back', 'Going back'],
  ];
}
function svgDiamond() {
  const s = svgEl('svg', { class: 'diamond', viewBox: '0 0 100 100', preserveAspectRatio: 'none' });
  s.append(svgEl('path', { d: 'M50 1L99 50L50 99L1 50z' }));
  return s;
}

// --- Sequence -------------------------------------------------------------------------------------------

function drawSequence(d, c, cmp, onView) {
  const people = itemsOf(d, 'participants', cmp), messages = itemsOf(d, 'messages', cmp), bars = itemsOf(d, 'activations', cmp);
  const col = Math.max(200, Math.min(340, ...messages.map((m) => measure(m.it.label, F.about) + 80)));
  const LEFT = cmp ? 200 : 24, HEAD = cmp ? 40 : 16, P = 64, T0 = HEAD + 48 + 18;
  const x = new Map(people.map((p, i) => [p.id, LEFT + i * col + col / 2]));
  const width = LEFT + people.length * col + 24;
  const top = (k) => T0 + P * k, lineY = (k) => top(k) + 44;
  const at = new Map(messages.map((m, k) => [m.id, k]));
  const end = top(messages.length) + 16;
  // Rows a draft changed, banded across, touching.
  messages.forEach((m, k) => {
    if (!m.mark) return;
    c.slot(0, top(k), width, P, m, onView, { at: 'mid', side: -1 });
    if (m.ghost) c.note(LEFT, top(k) + 24, width - LEFT - 24, ghostWords(m, cmp, m.it.label));
  });
  for (const p of people) {
    if (p.mark) c.slot(x.get(p.id) - col / 2 + 8, 4, col - 16, HEAD + 48 + 6, p, onView, { word: false });
    if (p.ghost) { c.note(x.get(p.id) - 80, HEAD + 14, 160, ghostWords(p, cmp)); continue; }
    c.line([[x.get(p.id), HEAD + 48], [x.get(p.id), end]], { cls: `life${p.gone ? ' gone' : ''}`, low: true });
  }
  // Busy, from one message to another: a bar on its lifeline.
  const placed = [];
  for (const a of bars) {
    if (a.ghost || !x.has(a.it.participant) || !at.has(a.it.from) || !at.has(a.it.to)) continue;
    const [f, t] = [at.get(a.it.from), at.get(a.it.to)];
    const level = placed.filter((o) => o.p === a.it.participant && o.f <= t && o.t >= f).length;
    placed.push({ p: a.it.participant, f, t });
    c.put(x.get(a.it.participant) - 6 + level * 6, lineY(f) - 8, 12, lineY(t) - lineY(f) + 16, `busy ${signOf(a)}${a.gone ? ' gone' : ''}`);
  }
  let n = 0;
  messages.forEach((m, k) => {
    if (m.ghost || !x.has(m.it.from) || !x.has(m.it.to)) return;
    n++;
    const [x1, x2] = [x.get(m.it.from), x.get(m.it.to)], y = lineY(k), cls = lineCls(m);
    const label = el('span', 'said');
    label.append(el('i', 'number', `${n}`), words(m, 'label'));
    if (x1 === x2) {
      c.line([[x1 + 6, y - 22], [x1 + 44, y - 22], [x1 + 44, y], [x1 + 8, y]], { cls, head: true, dash: !!m.it.reply });
      c.put(x1 + 52, y - 32, col - 60, null, `message self ${signOf(m)}${m.gone ? ' gone' : ''}`, label);
    } else {
      c.line([[x1 + (x2 > x1 ? 6 : -6), y], [x2 + (x2 > x1 ? -7 : 7), y]], { cls, head: true, dash: !!m.it.reply });
      const w = Math.abs(x2 - x1) - 16;
      c.put(Math.min(x1, x2) + 8, y - 30, w, null, `message ${signOf(m)}${m.gone ? ' gone' : ''}`, label);
    }
  });
  for (const p of people) {
    if (p.ghost) continue;
    const box = c.put(x.get(p.id) - 80, HEAD, 160, 48, `actor ${p.it.shape ?? 'system'} ${signOf(p)}${p.gone ? ' gone' : ''}`, words(p, 'label', 'label'));
    if (p.it.role) box.append(words(p, 'role', 'role'));
  }
  c.size(width, end + 24);
  return [['asks', 'Asks'], ['answers', 'Answers'], ['busy', 'Busy']];
}

// --- Mind map -------------------------------------------------------------------------------------------

function drawMindmap(d, c, cmp, onView) {
  const own = ownOf(cmp, d), branches = itemsOf(d, 'branches', cmp), points = itemsOf(d, 'points', cmp);
  const colour = new Map(branches.map((b, i) => [b.id, BRANCH[i % BRANCH.length]]));
  const PITCH = cmp ? 50 : 44, SW = cmp ? 200 : 0; // (a point's row, and the room its switch takes)
  const centerW = Math.max(160, Math.min(320, measure(own.it.center, `700 17px ${FONT}`) + 56));
  const pillW = (p) => Math.max(80, Math.min(300, measure(both(p, 'label'), F.point) + 28));
  const branchW = (b) => Math.max(130, Math.min(240, measure(b.it.label, F.label) + 40));
  const right = branches.slice(0, Math.ceil(branches.length / 2)), left = branches.slice(right.length);
  const branchOf = (p) => (p.mark?.sign === '−' ? p.mark.before.branch : p.mark?.sign === '~' ? p.mark.after.branch : p.it.branch);
  const its = (b) => points.filter((p) => branchOf(p) === b.id);
  const block = (b) => Math.max(64, its(b).length * PITCH);
  const sideH = (side) => side.reduce((s, b) => s + block(b), 0) + Math.max(0, side.length - 1) * 28;
  const H = Math.max(160, sideH(right), sideH(left)) + 80;
  const reach = (side) => Math.max(0, ...side.map((b) => 60 + branchW(b) + 48 + Math.max(0, ...its(b).map(pillW)) + SW));
  const cx = 40 + reach(left) + centerW / 2, cy = H / 2;
  for (const [side, dir] of [[right, 1], [left, -1]]) {
    if (!side.length) continue;
    const edge = cx + dir * centerW / 2, xm = edge + dir * 30;
    let y = cy - sideH(side) / 2;
    const ys = side.map((b) => { const at = y + block(b) / 2; y += block(b) + 28; return at; });
    // The line from the center, shared by the branches on this side; then up and down, each part
    // shared by those beyond it.
    c.striped([[edge, cy], [xm, cy]], side.map((b) => colour.get(b.id)));
    for (const [beyond, sign] of [[(yy) => yy < cy, -1], [(yy) => yy > cy, 1]]) {
      const these = side.map((b, i) => ({ b, y: ys[i] })).filter((o) => beyond(o.y)).sort((p, q) => sign * (p.y - q.y));
      let from = cy;
      these.forEach((o, i) => { c.striped([[xm, from], [xm, o.y]], these.slice(i).map((t) => colour.get(t.b.id))); from = o.y; });
    }
    side.forEach((b, i) => {
      const by = ys[i], bw = branchW(b), bx = dir > 0 ? xm + 30 : xm - 30 - bw, col = colour.get(b.id);
      c.striped([[xm, by], [dir > 0 ? bx : bx + bw, by]], [col]);
      if (b.mark) c.slot(bx - 8, by - 24 - 30, bw + 16, 48 + 38, b, onView, { word: false });
      if (b.ghost) c.note(bx, by - 10, bw, ghostWords(b, cmp));
      else { const box = c.put(bx, by - 24, bw, 48, `branch ${signOf(b)}${b.gone ? ' gone' : ''}`, words(b, 'label', 'label')); box.style.setProperty('--branch', col); }
      // Its points, a row each.
      const mine = its(b);
      if (!mine.length) return;
      const xe = dir > 0 ? bx + bw : bx, xp = xe + dir * 28;
      const py = (k) => by - (mine.length * PITCH) / 2 + PITCH / 2 + k * PITCH;
      const drawn = mine.map((p, k) => ({ p, y: py(k) })).filter((o) => !o.p.ghost);
      if (drawn.length) {
        c.line([[xe, by], [xp, by]], { cls: 'branch', width: 2, low: true }).style.stroke = col;
        c.line([[xp, Math.min(by, drawn[0].y)], [xp, Math.max(by, drawn.at(-1).y)]], { cls: 'branch', width: 2, low: true }).style.stroke = col;
      }
      mine.forEach((p, k) => {
        const y = py(k), w = p.ghost ? Math.max(pillW(p), 190) : pillW(p), x0 = dir > 0 ? xp + 20 : xp - 20 - w;
        if (p.mark) c.slot(dir > 0 ? xp + 12 : xp - 20 - w - SW, y - PITCH / 2 + 3, w + SW + 8, PITCH - 6, p, onView, { at: 'mid', word: false, side: dir });
        if (p.ghost) { c.note(dir > 0 ? xp + 20 : xp - 20 - 170, y - 9, 170, ghostWords(p, cmp), dir > 0 ? 'left' : 'right'); return; }
        const line = c.line([[xp, y], [xp + dir * 20, y]], { cls: p.mark ? lineCls(p) : 'branch', width: 2, low: true, dash: p.gone });
        if (!p.mark) line.style.stroke = col;
        c.put(x0, y - 16, w, 32, `point ${signOf(p)}${p.gone ? ' gone' : ''}`, words(p, 'label', 'label'));
      });
    });
  }
  if (own.mark) c.slot(cx - centerW / 2 - 8, cy - 28 - 32, centerW + 16, 56 + 40, { id: OWN, ...own }, onView, { word: false });
  c.put(cx - centerW / 2, cy - 28, centerW, 56, `center ${own.mark ? 'mod' : ''}`, words({ ...own, id: OWN }, 'center', 'label'));
  c.size(cx + centerW / 2 + reach(right) + 40, H);
  return [['center', 'The center'], ['branch', 'A branch, its own colour'], ['point', 'A point']];
}

// --- Timeline -------------------------------------------------------------------------------------------

const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'], MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const FULL_MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
// A date as 2027-01-04 (or with a time), as a day; anything else as it's written.
export function dayOf(when) {
  const m = `${when ?? ''}`.match(/^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2}))?$/);
  if (!m) return null;
  const date = new Date(+m[1], +m[2] - 1, +m[3]);
  if (date.getMonth() !== +m[2] - 1) return null;
  return { date, words: `${DAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]}${m[4] ? `, ${m[4]}:${m[5]}` : ''}` };
}
function drawTimeline(d, c, cmp, onView, { today = new Date() } = {}) {
  const events = itemsOf(d, 'events', cmp);
  const PITCH = cmp ? 230 : 210, CARD = 184, LEFT = 40 + CARD / 2;
  const lines = (e) => 16 + wrap(e.it.label, F.label, CARD - 28).length * 20 + (e.it.description ? wrap(e.it.description, F.about, CARD - 28).length * 18 : 0);
  const CH = Math.max(80, ...events.map(lines)) + 22;
  const ROOM = cmp ? 34 : 8, REACH = 52;
  const LINE = ROOM + CH + REACH;
  const width = LEFT + Math.max(0, events.length - 1) * PITCH + CARD / 2 + 40;
  // The next to come, or today's.
  const start = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  const next = events.find((e) => !e.ghost && dayOf(e.it.when)?.date >= start);
  events.forEach((e, i) => {
    const x = LEFT + i * PITCH, above = i % 2 === 0;
    const top = above ? ROOM : LINE + REACH;
    if (e.mark) c.slot(x - PITCH / 2 + 8, above ? top - 30 : LINE, PITCH - 16, above ? LINE - top + 30 : CH + REACH + 30, e, onView, { at: above ? 'top' : 'bottom', word: false });
    if (e.ghost) { c.note(x - 90, above ? top + CH / 2 : LINE + REACH + CH / 2, 180, ghostWords(e, cmp)); return; }
    const now = e === next;
    c.line(above ? [[x, top + CH], [x, LINE - 8]] : [[x, LINE + 8], [x, top]], { cls: `stem${e.gone ? ' gone' : ''}`, low: true });
    const card = c.put(x - CARD / 2, top, CARD, CH, `event ${signOf(e)}${now ? ' now' : ''}${e.gone ? ' gone' : ''}`);
    const when = el('span', 'when'), day = dayOf(e.it.when);
    // (A day as it's said, in Changed too: the old one struck, the new beside it.)
    if (e.view === 'changed' && e.mark.before.when !== e.mark.after.when) when.append(el('del', '', dayOf(e.mark.before.when)?.words ?? e.mark.before.when), el('ins', '', dayOf(e.mark.after.when)?.words ?? e.mark.after.when));
    else when.append(day?.words ?? e.it.when ?? '');
    card.append(when, words(e, 'label', 'label'));
    if (e.it.description || e.mark?.before?.description) card.append(words(e, 'description', 'about'));
    c.put(x - 8, LINE - 8, 16, 16, `dot ${signOf(e)}${now ? ' now' : ''}${e.gone ? ' gone' : ''}`);
    if (now) c.put(x - 50, above ? LINE + 12 : LINE - 30, 100, null, 'today', +dayOf(e.it.when).date === +start ? 'Today' : 'Next');
  });
  c.line([[20, LINE], [width - 20, LINE]], { cls: 'axis', width: 3, low: true });
  const first = events.map((e) => dayOf(e.it.when)).find(Boolean);
  if (first) c.put(20, LINE + 14, 140, null, 'month', `${FULL_MONTHS[first.date.getMonth()]}${first.date.getFullYear() === today.getFullYear() ? '' : ` ${first.date.getFullYear()}`}`);
  c.size(width, LINE + REACH + CH + ROOM + 8);
  return [['event', 'An event'], ['now', 'Today, or next'], ['card', 'Its card, above and below by turns']];
}

// --- Tree -----------------------------------------------------------------------------------------------

function drawTree(d, c, cmp, onView, { folded = new Set(), onFold = () => {} } = {}) {
  const own = ownOf(cmp, d), nodes = itemsOf(d, 'nodes', cmp);
  const parentOf = (n) => (n.mark?.sign === '−' ? n.mark.before.parent : n.mark?.sign === '~' ? n.mark.after.parent : n.it.parent) ?? null;
  const kids = new Map();
  for (const n of nodes) { const p = parentOf(n); kids.set(p, [...(kids.get(p) ?? []), n]); }
  const parts = kids.get(null) ?? [];
  const PITCH = cmp ? 46 : 42, BOX = 210, STEP = 22, SW = cmp ? 200 : 0, PART_W = 220;
  // Each part's outline, folded points' own left out.
  const count = (id) => (kids.get(id) ?? []).reduce((s, k) => s + 1 + count(k.id), 0);
  const outline = (id, level, out = []) => { for (const k of kids.get(id) ?? []) { out.push({ n: k, level }); if (!folded.has(k.id)) outline(k.id, level + 1, out); } return out; };
  const outlines = parts.map((p) => outline(p.id, 1));
  const deepest = Math.max(1, ...outlines.flat().map((o) => o.level));
  const COL = Math.max(PART_W, 16 + STEP * (deepest - 1) + BOX + SW) + 48;
  const width = Math.max(320, parts.length * COL + 40), TOP = cmp ? 40 : 20;
  const sx = width / 2, PART_Y = TOP + 56 + 64 + (cmp ? 30 : 0), Y0 = PART_Y + 56 + 40;
  const subjectW = Math.max(180, Math.min(360, measure(own.it.subject, `700 16px ${FONT}`) + 48));
  if (own.mark) c.slot(sx - subjectW / 2 - 8, TOP - 32, subjectW + 16, 56 + 38, { id: OWN, ...own }, onView, { word: false });
  c.put(sx - subjectW / 2, TOP, subjectW, 56, `subject ${own.mark ? 'mod' : ''}`, words({ ...own, id: OWN }, 'subject', 'label'));
  if (parts.length) {
    const xs = parts.map((_, i) => 20 + i * COL + COL / 2), mid = TOP + 56 + 32;
    c.line([[sx, TOP + 56], [sx, mid]], { low: true });
    c.line([[Math.min(sx, xs[0]), mid], [Math.max(sx, xs.at(-1)), mid]], { low: true });
    parts.forEach((p, i) => {
      const cx = xs[i], left = cx - PART_W / 2 + 28;
      if (!p.ghost) c.line([[cx, mid], [cx, PART_Y]], { low: true, cls: p.mark ? lineCls(p) : 'line' });
      if (p.mark) c.slot(cx - PART_W / 2 - 8, PART_Y - 32, PART_W + 16, 56 + 38, p, onView, { word: false });
      if (p.ghost) c.note(cx - PART_W / 2, PART_Y + 18, PART_W, ghostWords(p, cmp));
      else c.put(cx - PART_W / 2, PART_Y, PART_W, 56, `part ${signOf(p)}${p.gone ? ' gone' : ''}`, words(p, 'label', 'label'));
      // Its outline: each level stepped in, with its own line down from its parent.
      const rows = outlines[i], y = (k) => Y0 + k * PITCH, xl = (level) => left + STEP * (level - 1);
      const lastUnder = (k) => { let last = null; for (let j = k + 1; j < rows.length && rows[j].level > rows[k].level; j++) if (rows[j].level === rows[k].level + 1 && !rows[j].n.ghost) last = j; return last; };
      const firstLevel = rows.map((r, k) => (r.level === 1 && !r.n.ghost ? k : null)).filter((k) => k !== null);
      if (firstLevel.length && !p.ghost) c.line([[left - 12, PART_Y + 56], [left - 12, y(firstLevel.at(-1))]], { low: true });
      rows.forEach(({ n, level }, k) => {
        const x = xl(level), w = BOX;
        if (n.mark) c.slot(x - 6, y(k) - PITCH / 2 + 3, w + SW + 6, PITCH - 6, n, onView, { at: 'mid', word: false });
        if (n.ghost) { c.note(x + 4, y(k) - 9, w, ghostWords(n, cmp), 'left'); return; }
        c.line([[x - 12, y(k)], [x, y(k)]], { low: true, cls: n.mark ? lineCls(n) : 'line', dash: n.gone });
        const under = lastUnder(k);
        if (under !== null) c.line([[x + 10, y(k) + 15], [x + 10, y(under)]], { low: true });
        const has = (kids.get(n.id) ?? []).length, shut = folded.has(n.id);
        const box = c.put(x, y(k) - 15, w, 30, `leaf ${signOf(n)}${n.gone ? ' gone' : ''}${has ? ' folds' : ''}`);
        if (has) {
          const fold = el('button', `fold${shut ? ' shut' : ''}`);
          fold.type = 'button';
          fold.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
          fold.title = shut ? `Show the ${count(n.id)} under it` : 'Fold what’s under it';
          fold.setAttribute('aria-expanded', String(!shut));
          fold.addEventListener('click', (e) => { e.stopPropagation(); onFold(n.id); });
          box.append(fold);
        }
        const label = words(n, 'label', 'label');
        label.title = n.it.label ?? '';
        box.append(label);
        if (has && shut) box.append(el('span', 'count', `${count(n.id)}`));
      });
    });
  }
  const tallest = Math.max(0, ...outlines.map((o) => o.length));
  c.size(width, Y0 + tallest * PITCH + 20);
  return [['subject', 'The subject'], ['part', 'A part'], ['leaf', 'A point, its own stepped in under it'], ['folded', 'Folded, saying how many it holds']];
}

// --- Quadrant -------------------------------------------------------------------------------------------

function drawQuadrant(d, c, cmp, onView) {
  const own = ownOf(cmp, d), points = itemsOf(d, 'points', cmp), q = own.it;
  const X0 = 170, W = 880, Y0 = cmp ? 56 : 40, H = 560, X1 = X0 + W, Y1 = Y0 + H, XM = X0 + W / 2, YM = Y0 + H / 2;
  const at = (p) => [X0 + (p.x ?? 0.5) * W, Y1 - (p.y ?? 0.5) * H];
  const shade = { top_left: [X0, Y0], top_right: [XM, Y0], bottom_left: [X0, YM], bottom_right: [XM, YM] }[q.focus];
  if (shade) c.put(shade[0], shade[1], W / 2, H / 2, 'focus');
  c.line([[X0, Y1], [X1 + 10, Y1]], { head: true, title: q.x_axis });
  c.line([[X0, Y1], [X0, Y0 - 10]], { head: true, title: q.y_axis });
  c.line([[XM, Y0], [XM, Y1]], { cls: 'faint', dash: true, low: true });
  c.line([[X0, YM], [X1, YM]], { cls: 'faint', dash: true, low: true });
  const ownItem = { id: OWN, ...own };
  const name = (key, x, y, align = 'left') => { if (q[key] || own.mark?.before?.[key]) c.put(align === 'left' ? x : x - 240, y, 240, null, `quarter ${align} ${key === q.focus ? 'focused' : ''}`, words(ownItem, key)); };
  name('top_left', X0 + 16, Y0 + 12); name('top_right', XM + 16, Y0 + 12); name('bottom_left', X0 + 16, Y1 - 30); name('bottom_right', XM + 16, Y1 - 30);
  const xl = c.put(X1 - 340, Y1 + 12, 340, null, 'axis-name right');
  xl.append(words(ownItem, 'x_axis'), ' →');
  const yl = c.put(X0 - 160, Y0 - 4, 146, null, 'axis-name right');
  yl.append(words(ownItem, 'y_axis'), ' ↑');
  if (own.mark) c.slot(X0 - 166, Y1 + 4, W + 176, 34, ownItem, onView, { at: 'mid', word: false });
  // Each label beside its dot, on whichever side, or a row up or down, keeps it clear of those placed.
  const taken = points.filter((p) => !p.ghost).map((p) => { const [x, y] = at(p.it); return { l: x - 8, r: x + 8, t: y - 8, b: y + 8 }; });
  const clear = (r) => r.l >= X0 && r.r <= X1 + 40 && !taken.some((o) => r.l < o.r && r.r > o.l && r.t < o.b && r.b > o.t);
  for (const p of points) {
    const [x, y] = at(p.it), w = Math.max(60, Math.min(300, measure(both(p, 'label'), F.point) + 32));
    const tries = [[x + 14, y - 15], [x - 14 - w, y - 15], [x + 6, y - 46], [x + 6, y + 16], [x - w - 6, y - 46], [x - w - 6, y + 16]];
    const [lx, ly] = tries.find(([l, t]) => clear({ l, r: l + w, t, b: t + 30 })) ?? (x + 14 + w > X1 ? tries[1] : tries[0]);
    if (p.mark && p.ghost) c.slot(x - 118, y - 22 - 30, 236, 84, p, onView, { word: false });
    else if (p.mark) { const l = Math.min(x - 14, lx - 8), r = Math.max(x + 14, lx + w + 8), t = Math.min(y - 22, ly - 8); c.slot(l, t - 26, r - l, Math.max(y + 22, ly + 38) - t + 26, p, onView, { word: false }); }
    if (p.ghost) { c.note(x - 110, y - 14, 220, ghostWords(p, cmp, p.it.label)); continue; }
    taken.push({ l: lx, r: lx + w, t: ly, b: ly + 30 });
    if (p.mark?.moved && p.view === 'changed') {
      const [ox, oy] = at(p.mark.before);
      c.put(ox - 7, oy - 7, 14, 14, 'dot was');
      c.line([[ox, oy], [x, y]], { cls: 'mod', dash: true, head: true, title: `${p.it.label} moved` });
    }
    c.put(x - 7, y - 7, 14, 14, `dot ${signOf(p)}${p.gone ? ' gone' : ''}`);
    c.put(lx, ly, w, 30, `point ${signOf(p)}${p.gone ? ' gone' : ''}`, words(p, 'label', 'label'));
  }
  c.size(X1 + 60, Y1 + 50);
  return [['dot', 'Something placed'], ['focus', 'Where to start']];
}

const DRAW = { flow: drawFlow, sequence: drawSequence, mindmap: drawMindmap, timeline: drawTimeline, tree: drawTree, quadrant: drawQuadrant };

// A diagram, drawn: { el, key }. `cmp`: two drafts compared ({ was, now, order, marks, views,
// wasName }), drawn as the newer with what changed marked; `onView(id, view)`: a switch pressed;
// `folded` and `onFold`: a tree's points folded.
export function drawDiagram(d, { cmp = null, onView = () => {}, folded, onFold, today } = {}) {
  const c = canvas(), draw = DRAW[d.kind];
  if (!draw) throw new Error('it isn’t a kind of diagram this version draws');
  const key = draw(cmp?.now ?? d, c, cmp, onView, { folded, onFold, today });
  c.root.classList.add(d.kind);
  if (cmp) c.root.classList.add('compared');
  return { el: c.root, key: cmp ? [['add', 'Added'], ['del', 'Removed'], ['mod', 'Changed'], ['words', 'Its words, when Changed']] : key };
}
// Whether there's anything in it to draw.
export const isEmpty = (d) => !Object.entries(d).some(([k, v]) => Array.isArray(v) && v.length) && !d.center && !d.subject;

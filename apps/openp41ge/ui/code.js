// A code card's page: see code.html. With a code card (`doc`): what the AI wrote of some code, laid
// out as an editor, a column a file (code-lay.js). With none: the repositories downloaded and the
// code cards made, in columns (`repo`, and `commit`: one the AI opened in it, or the commit chosen
// in it, which the AI reads should it be asked to fill it). (The user's design,
// 2026-12-23: a card is tied to a repository at one commit, and later commits are forgotten.)
import { ask } from './ask.js';
import { createColumnBrowser } from './columns.js';
import { FILE_COLOURS, FLOW_COLOURS, WAY_COLOURS, cameFrom, codeRows, filesOf, gutter, paint, seenParts, sentenceAt, shades, stack, waysOf, yOfLine } from './code-lay.js';
import { pinches } from './zoom.js';
import { longPress } from './press.js';

const { invoke } = window.__TAURI__.core;
const { emitTo, listen } = window.__TAURI__.event;
const VIEW = window.__TAURI__.webview.getCurrentWebview().label;
const at = new URLSearchParams(location.search), DOC = at.get('doc'), REPO = at.get('repo'), COMMIT = at.get('commit');
const cols = document.getElementById('cols'), stage = document.getElementById('stage'), sizer = document.getElementById('sizer'), pins = document.getElementById('pins-in'), mapPins = document.getElementById('maps-in'), over = document.getElementById('over'), home = document.getElementById('home');
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const kept = (key, usual) => { try { return JSON.parse(localStorage.getItem(key)) ?? usual; } catch { return usual; } };
const keep = (key, value) => { try { localStorage.setItem(key, JSON.stringify(value)); } catch {} };
const short = (commit) => (commit ?? '').slice(0, 7);
const day = (ms) => new Date(ms).toLocaleDateString([], { day: 'numeric', month: 'short', ...(new Date(ms).getFullYear() !== new Date().getFullYear() && { year: 'numeric' }) });
const ARROWS = { down: 'M12 5v14M7 14l5 5 5-5', up: 'M12 19V5M7 10l5-5 5 5', start: 'M12 7a5 5 0 1 0 0 10 5 5 0 1 0 0-10' };
const ROW = 18, GAP = 14, FORK_GAP = 40;

// What's said of reading code, wherever a repository's chosen (the user's choice, 2026-12-23: a leak
// that can't be ruled out is said).
const PRIVACY = 'What your AI reads of it is sent to its company. Files that may hold secrets, such as .env files, keys and certificates, are never read, and what .gitignore leaves out is never downloaded.';

// --- A code card ----------------------------------------------------------------------------------

let data = null, picked = -1, zoom = 1;
// Each column's map, its file's length and its parts' spans, to show and move the view (maps()).
let mapped = [];
// Each part's Explain or Code (the user's choice, 2026-12-28: a switch on each part, none on the
// column), kept for the card on this Mac: by `#n`, a part's own (by file, a column's, from before).
// (A part's key: `#n`, as the card has it, or a fork's other way's: code-lay.js's waysOf.)
const keyOf = (n) => data?.keys?.[n] ?? `#${n}`;
const modes = () => kept('code-modes', {})[DOC] ?? {};
const modeOf = (n, file, m = modes()) => m[keyOf(n)] ?? m[file] ?? 'explain';
function setPartMode(n, file, mode) {
  const all = kept('code-modes', {});
  all[DOC] = { ...(all[DOC] ?? {}), [keyOf(n)]: mode };
  keep('code-modes', all);
  steady(file, draw, n);
}
// A part's signature folded to its first line or not (partEl), kept for each card.
const sigsOpen = () => kept('code-sigs', {})[DOC] ?? {};
function setSigOpen(n, file, open) {
  const all = kept('code-sigs', {});
  all[DOC] = { ...(all[DOC] ?? {}), [keyOf(n)]: open };
  keep('code-sigs', all);
  steady(file, draw, n);
}
// Whether a part's signature was in sight before it: a part before it in its file holding its first
// line, or showing the same signature.
function sigSeen(i, sig, file) {
  return data.code.parts.slice(0, i).some((q, j) => q.file === file && (q.from <= sig[0] && q.to >= sig[0] || data.sigs?.[j]?.[0] === sig[0]));
}
function foldButton(open, set) {
  const b = el('button', 'fold');
  b.type = 'button';
  b.setAttribute('aria-label', open ? 'Show only its first line' : 'Show all of it');
  b.setAttribute('aria-expanded', open);
  b.innerHTML = open ? '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 14l5-5 5 5"/></svg>' : '…';
  b.addEventListener('click', (e) => { e.stopPropagation(); set(!open); });
  return b;
}
// Which way each fork goes (the user's ask, 2026-12-28: a switch at each, coloured as its ways'
// parts are, kept for the card), and what runs that way, as the card draws it (data's parts, vias,
// sigs and firsts; `base`, the card's own).
let base = null;
const picks = () => kept('code-ways', {})[DOC] ?? {};
function relay() {
  const w = waysOf(base.parts, base, picks());
  data.code = { ...data.code, parts: w.parts };
  Object.assign(data, { vias: w.vias, sigs: w.sigs, firsts: w.firsts, keys: w.keys, ways: w.ways, forks: w.forks });
}
function setPick(fork, n) {
  const all = kept('code-ways', {});
  all[DOC] = { ...(all[DOC] ?? {}), [fork.key]: n };
  keep('code-ways', all);
  // Its switch kept where it is on the screen (the user's ask, 2026-12-28): nothing above it moves,
  // and every way's columns stay, so only the card's size can, and room is kept past its end for as
  // long as it's needed (see `hold`).
  const was = document.querySelector(`.way-lane[data-key="${fork.key}"] .way-seg`)?.getBoundingClientRect();
  relay();
  draw();
  const now = document.querySelector(`.way-lane[data-key="${fork.key}"] .way-seg`)?.getBoundingClientRect();
  if (!was || !now) return;
  const dx = now.left - was.left, dy = now.top - was.top;
  hold = { w: Math.max(sizer.offsetWidth, cols.scrollLeft + dx + cols.clientWidth), h: Math.max(sizer.offsetHeight, cols.scrollTop + dy + cols.clientHeight) };
  sizer.style.width = `${hold.w}px`;
  sizer.style.height = `${hold.h}px`;
  cols.scrollLeft += dx;
  cols.scrollTop += dy;
}
// Room past the card's end kept by a switch changed, so it needn't move; given up as it's scrolled
// away from, never scrolled into: the user's ask, 2026-12-28.
let hold = null;
function letGo() {
  if (!hold) return;
  const w = Math.max(stage.offsetWidth * zoom, Math.min(hold.w, cols.scrollLeft + cols.clientWidth));
  const h = Math.max(stage.offsetHeight * zoom, Math.min(hold.h, cols.scrollTop + cols.clientHeight));
  hold = w > stage.offsetWidth * zoom + 0.5 || h > stage.offsetHeight * zoom + 0.5 ? { w, h } : null;
  sizer.style.width = `${w}px`;
  sizer.style.height = `${h}px`;
}
// Every file of every way, in the order they're come to (a way's files where its fork is): their
// columns stay as a way's picked, those it doesn't go through faded (the user's ask, 2026-12-28).
function everyFile() {
  const out = [];
  for (const p of base?.parts ?? data.code.parts) {
    out.push(p.file);
    for (const o of p.fork?.others ?? []) for (const q of o.parts) out.push(q.file);
  }
  return [...new Set(out)];
}
// A fork's switch: each way's name, in its colour, the one picked pressed.
function waySwitch(fork) {
  const seg = el('span', 'seg way-seg');
  fork.names.forEach((name, n) => {
    const b = el('button', '', name);
    b.type = 'button';
    b.style.setProperty('--way', WAY_COLOURS[n % WAY_COLOURS.length]);
    b.setAttribute('aria-pressed', n === fork.picked);
    b.addEventListener('click', (e) => { e.stopPropagation(); if (n !== fork.picked) setPick(fork, n); });
    seg.append(b);
  });
  seg.setAttribute('role', 'group');
  seg.setAttribute('aria-label', 'Which way it goes from here');
  return seg;
}
// An Explain | Code switch: `now`, which is pressed (neither, if null).
function modeSwitch(now, label, pick, small) {
  const seg = el('span', small ? 'seg part-seg' : 'seg');
  for (const [m, name] of [['explain', 'Explain'], ['code', 'Code']]) {
    const b = el('button', '', name);
    b.type = 'button';
    b.setAttribute('aria-pressed', now === m);
    b.addEventListener('click', (e) => { e.stopPropagation(); if (now !== m) pick(m); });
    seg.append(b);
  }
  seg.setAttribute('role', 'group');
  seg.setAttribute('aria-label', label);
  return seg;
}

// A column made longer or shorter (Explain or Code, Wrap) without losing the user's place (the
// user's ask, 2026-12-28): in that column, the part at the top of the view stays where it was, the
// same way through it if it was part read, its top where it was if it's below; then it glows a
// moment, for the eye to find it again.
// (A part switched itself, `n`: that part, its top kept where it was, so its switch stays under the
// pointer.)
function steady(file, redraw, n) {
  const col = [...stage.querySelectorAll('.col')].find((c) => c.getAttribute('aria-label') === file);
  const view = cols.getBoundingClientRect(), top = view.top + (laid?.topH ?? 0) * zoom;
  const parts = col ? [...col.querySelectorAll('.part')] : [];
  const p = n != null ? parts.find((x) => x.dataset.n === `${n}`) : parts.find((x) => x.getBoundingClientRect().bottom > top + 4);
  let anchor = null;
  if (p) {
    const r = p.getBoundingClientRect();
    anchor = { n: p.dataset.n, through: n == null && r.top < top ? (top - r.top) / r.height : null, offset: r.top - top };
  }
  redraw();
  if (!anchor) return;
  const now = [...stage.querySelectorAll('.col')].find((c) => c.getAttribute('aria-label') === file)?.querySelector(`.part[data-n="${anchor.n}"]`);
  if (!now) return;
  const r = now.getBoundingClientRect();
  const want = anchor.through != null ? r.top + anchor.through * r.height - top : r.top - top - anchor.offset;
  cols.scrollTop += want;
  showView?.();
  now.classList.remove('kept-place');
  void now.offsetWidth;
  now.classList.add('kept-place');
  now.addEventListener('animationend', () => now.classList.remove('kept-place'), { once: true });
}
// Each column's long lines wrapped, or cut short at its edge (the user's ask, 2026-12-28), kept too.
const wraps = () => kept('code-wraps', {})[DOC] ?? {};
function setWrap(file, on) {
  const all = kept('code-wraps', {});
  all[DOC] = { ...(all[DOC] ?? {}), [file]: on };
  keep('code-wraps', all);
  steady(file, draw);
}

function head(file, i, one) {
  const { code } = data, f = data.files[file] ?? {};
  const top = el('div', 'top'), h = el('div', 'head');
  const dot = el('i', 'dot');
  dot.style.background = FILE_COLOURS[i % FILE_COLOURS.length];
  const path = el('span', 'path mono'), slash = file.lastIndexOf('/');
  // (Shown from its end, as the name's what matters: the folders give way first.)
  path.append(...(slash >= 0 ? [el('span', '', file.slice(0, slash + 1))] : []), el('b', '', file.slice(slash + 1)));
  const n = code.parts.filter((p) => p.file === file).length;
  const sub = el('span', 'sub', [f.total != null && `${f.total} lines`, code.kind === 'map' ? `${n} parts${code.flows.length ? `, ${code.flows.length} flows through it` : ''}` : one ? 'in the order it runs' : null].filter(Boolean).join(' · '));
  // (Beside it, in Code only: its long lines wrapped.)
  const wrap = el('button', 'wrap-lines', 'Wrap');
  wrap.type = 'button';
  wrap.hidden = !data.code.parts.some((p, n) => p.file === file && modeOf(n, file) === 'code');
  wrap.setAttribute('aria-pressed', !!wraps()[file]);
  wrap.setAttribute('aria-label', `${file}: wrap long lines`);
  wrap.addEventListener('click', () => setWrap(file, !wraps()[file]));
  h.append(dot, path, sub, wrap);
  top.append(h);
  // A map's flows, each its colour; a part in several striped in all of theirs (the user's, 2026-12-23).
  if (code.kind === 'map' && code.flows.length) {
    const key = el('div', 'key');
    code.flows.forEach((name, i) => { const s = el('span'), dotted = el('i'); dotted.style.background = FLOW_COLOURS[i % FLOW_COLOURS.length]; s.append(dotted, name); key.append(s); });
    if (code.parts.some((p) => p.flows.length > 1)) { const s = el('span', 'many'), stripes = el('i'); stripes.style.background = paint(FLOW_COLOURS.slice(0, 3), 3); s.append(stripes, 'in more than one'); key.append(s); }
    top.append(key);
  }
  return top;
}

// A part: its title (and where it came from, for what runs), then what it does beside its lines,
// or its code with the lines round it.
function partEl(p, i, file, mode) {
  const { code } = data, part = el('div', 'part');
  part.dataset.n = i;
  const colours = p.flows.map((f) => FLOW_COLOURS[f % FLOW_COLOURS.length]);
  if (code.kind === 'map') { const band = el('div', 'band'); band.style.background = paint(colours) ?? 'var(--none)'; part.append(band); }
  const title = el('div', 'title'), way = el('span', 'way');
  title.append(way, el('b', '', p.title));
  if (code.kind === 'order') {
    const from = cameFrom(code.parts[i - 1], p, code.start, data.vias?.[i]);
    if (from.way) way.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ARROWS[from.way]}"/></svg>`;
    title.append(el('em', '', from.note));
  }
  if (colours.length) { const dots = el('span', 'flows'); for (const c of colours) { const d = el('i'); d.style.background = c; dots.append(d); } dots.setAttribute('aria-label', `In ${p.flows.map((f) => code.flows[f]).join(', ')}`); title.append(dots); }
  title.append(modeSwitch(mode, `${p.title}: explain or show its code`, (m) => setPartMode(i, file, m), true));
  part.append(title);
  const f = data.files[file] ?? {};
  if (mode === 'code' && f.lines) {
    const box = el('div', 'code mono');
    // (What it's inside of, when it starts below its signature: that, then a gap, as an editor
    // keeps it in sight: the user's ask, 2026-12-28.)
    // Over several lines, it's folded to its first when it was in sight in a part before (going back
    // into a function, far down it), whole the first time; a button on its first line folds or
    // unfolds it, kept for each part (the user's ask, 2026-12-28).
    // (Running on further down from the part before, in the same function: no signature again, just
    // how many lines were skipped, the user's ask, 2026-12-28.)
    const before = code.parts[i - 1], onDown = data.vias?.[i] === 'next' && before?.file === file && before.to < p.from;
    const sig = onDown ? null : data.sigs?.[i];
    if (onDown) {
      const skipped = Math.max(1, p.from - 2) - (before.to + 2) - 1;
      if (skipped > 0) {
        const row = el('div', 'skip');
        row.append(el('span', 'n', '⋮'), el('span', 't', `${skipped} line${skipped === 1 ? '' : 's'} skipped`));
        box.append(row);
      }
    }
    if (sig) {
      const many = sig[1] > sig[0], open = !many || (sigsOpen()[keyOf(i)] ?? !sigSeen(i, sig, file));
      for (let n = sig[0]; n <= (open ? sig[1] : sig[0]); n++) {
        const row = el('div', 'sig');
        row.append(el('span', 'n', n), coloured(f.lines[n] ?? '', f.tokens?.[n]));
        if (many && n === sig[0]) row.append(foldButton(open, (o) => setSigOpen(i, file, o)));
        box.append(row);
      }
      const row = el('div', 'gap');
      row.append(el('span', 'n', '⋮'), el('span', 't', ''));
      box.append(row);
    }
    // (The call to the next part, all its lines when it runs over several: marked, and the line to
    // that part leaves from their middle, the user's choice, 2026-12-28.)
    // (Or where it branches, for a fork: that line.)
    const via = data.vias?.[i + 1], callTo = via?.branch ? via.line : via?.line ? callEnd(f, via.line, via.calls) : null;
    const prev = code.parts[i - 1], next = code.parts[i + 1], joins = (a, b) => a && b && a.file === b.file && a.to + 1 === b.from;
    // (Back from a call: the call it comes back from, just above it, marked as where it was left, the
    // user's ask, 2026-12-28; shown, if it's a few lines up, however far.)
    const ret = data.vias?.[i]?.returns;
    let back = null;
    if (ret) for (let j = i - 1; j >= 1 && !back; j--) { const v = data.vias?.[j]; if (v?.line && v.calls === ret && code.parts[j - 1].file === file && v.line < p.from && f.lines[v.line] != null) back = [v.line, callEnd(f, v.line, v.calls), v.calls]; }
    // (Far up: the call, then how many lines were skipped to where it carries on.)
    const far = back && p.from - 2 - back[1] > 1;
    if (far) {
      for (let n = back[0]; n <= back[1]; n++) {
        const row = el('div', 'back');
        row.dataset.n = n;
        row.dataset.tip = `${back[2]}() returns here, and this carries on below it`;
        row.append(el('span', 'n', n), coloured(f.lines[n] ?? '', f.tokens?.[n]));
        if (n === back[0]) markCall(row, back[2]);
        box.append(row);
      }
      const skipped = p.from - 2 - back[1] - 1, row = el('div', 'skip');
      row.append(el('span', 'n', '⋮'), el('span', 't', `${skipped} line${skipped === 1 ? '' : 's'} skipped`));
      box.append(row);
    }
    const shownBefore = joins(prev, p) ? 0 : back && !far ? Math.max(2, p.from - back[0]) : 2;
    for (const r of codeRows(f.lines, p.from, p.to, f.total, { before: shownBefore, after: joins(p, next) ? 0 : 2 })) {
      const left = back && !far && !r.gap && r.n >= back[0] && r.n <= back[1];
      const row = el('div', r.gap ? 'gap' : left ? 'back' : r.faded ? 'faded' : '');
      if (!r.gap) row.dataset.n = r.n;
      if (callTo && !r.gap && r.n >= via.line && r.n <= callTo) row.classList.add('via');
      row.append(el('span', 'n', r.gap ? '⋮' : r.n), r.gap ? el('span', 't', '') : coloured(r.text, f.tokens?.[r.n]));
      if (!r.gap && r.n === via?.line && callTo && via.calls) markCall(row, via.calls);
      if (left && r.n === back[0]) markCall(row, back[2]);
      // (What it is, said on hovering it, in a tip of our own, never a title: the user's ask,
      // 2026-12-28, the words over and under it gone.)
      if (left) row.dataset.tip = `${back[2]}() returns here, and this carries on below it`;
      box.append(row);
    }
    part.append(box);
  } else if (mode === 'code' && f.problem) {
    // (Its lines can't be read: why, in their place.)
    const box = el('div', 'code mono');
    box.append(el('div', 'faded', `Its lines can’t be shown: ${f.problem}.`));
    part.append(box);
  } else {
    const box = el('div', 'explain'), nums = el('div', 'nums mono'), words = el('div', 'words', p.explain);
    box.append(nums, words);
    part.append(box);
  }
  // (No title shown on hovering: the user's choice, 2026-12-28. Its lines are beside it already.)
  part.addEventListener('click', (e) => {
    // (A caret put in its code, or code picked out, isn't the part picked.)
    if (e.target.closest?.('.code .t, .code .n') || !getSelection().isCollapsed && part.contains(getSelection().anchorNode)) { e.stopPropagation(); return; }
    picked = picked === i ? -1 : i; mark(); e.stopPropagation();
  });
  return part;
}
// A line of code, each token its own colour, and a name's binding kept on it, for the caret to find
// what else means it (the syntax crate: src/code.rs's syntax_of). `tokens`: [start, end, kind,
// binding], in the line's UTF-16 units.
function coloured(text, tokens) {
  const line = el('span', 't');
  if (!tokens?.length) { line.textContent = text; return line; }
  let at = 0;
  for (const [s, e, kind, b] of tokens) {
    if (s > at) line.append(text.slice(at, s));
    const t = el('span', `k-${kind}`, text.slice(s, e));
    if (b != null) t.dataset.b = b;
    line.append(t);
    at = e;
  }
  if (at < text.length) line.append(text.slice(at));
  return line;
}
// The last line of the call to `name` on line `n` of a file: where the brackets opened after it
// close, not counting those in strings or comments (as its tokens say); `n` if none open there.
function callEnd(f, n, name) {
  const skip = new Set(['str', 'com', 're', 'esc']);
  let depth = 0, opened = false;
  for (let k = n; k <= Math.min(f.total ?? n, n + 300); k++) {
    const text = f.lines[k];
    if (text == null) return k > n ? k - 1 : n;
    const masked = [...text];
    for (const [s, e, kind] of f.tokens?.[k] ?? []) if (skip.has(kind)) for (let j = s; j < e; j++) masked[j] = ' ';
    let from = 0;
    if (k === n) { const at = text.indexOf(name); if (at < 0) return n; from = at + name.length; }
    for (let j = from; j < masked.length; j++) {
      const c = masked[j];
      if (c === '(' || c === '[' || c === '{') { depth++; opened = true; } else if (c === ')' || c === ']' || c === '}') { depth--; if (opened && depth <= 0) return k; }
      // (Nothing opened straight after the name on its line: no more to it than that line.)
      else if (!opened && k === n && c !== ' ' && c !== '<' && c !== '>' && !/[\w.?!]/.test(c)) return n;
    }
    if (!opened) return n;
  }
  return n;
}
// Behind each marked call, one block over all its lines, in from the column's left edge (CALL_IN, as
// code.html's .call-block) so a line within the file runs down beside it.
const CALL_IN = 24;
function callBlocks() {
  for (const box of stage.querySelectorAll('.part .code')) {
    for (const b of box.querySelectorAll(':scope > .call-block, :scope > .back-block')) b.remove();
    // (And the call a part comes back from, as its own, quieter block.)
    for (const [cls, kind] of [['via', 'call-block'], ['back', 'back-block']]) {
      const rows = box.querySelectorAll(`:scope > .${cls}`);
      if (!rows.length) continue;
      const a = rows[0], b = rows[rows.length - 1], block = el('div', kind);
      Object.assign(block.style, { top: `${a.offsetTop}px`, height: `${b.offsetTop + b.offsetHeight - a.offsetTop}px` });
      // (Saying what it is: the call execution came back from, carrying on under it.)
      box.prepend(block);
    }
  }
}
// A part's first line that runs (src/code.rs's firsts: past a signature it starts with).
const firstOf = (i) => data.firsts?.[i] ?? data.code.parts[i].from;
// The middle of a part's line n, from the part's top (or null, not shown).
function rowOf(part, n) {
  const r = part.querySelector(`.code > div[data-n="${n}"]`);
  return r ? r.parentElement.offsetTop + r.offsetTop + r.offsetHeight / 2 : null;
}
// The middle of a part's marked call, all its lines, from the part's top (or null).
function callMid(part) {
  const rows = part.querySelectorAll('.code .via');
  if (!rows.length) return null;
  const a = rows[0], b = rows[rows.length - 1], top = (r) => r.parentElement.offsetTop + r.offsetTop;
  return (top(a) + top(b) + b.offsetHeight) / 2;
}
// The name a marked line calls, picked out in it.
function markCall(row, name) {
  const t = [...row.querySelectorAll('.t span')].find((s) => s.textContent === name);
  t?.classList.add('call');
}

// Its line numbers, one to a row, as many as its explanation's lines allow (drawn once that's laid out).
function number(part, p) {
  const nums = part.querySelector('.nums');
  if (!nums) return;
  const rows = Math.max(1, Math.round(part.querySelector('.words').offsetHeight / ROW));
  nums.replaceChildren(...gutter(p.from, p.to, Math.max(rows, 2)).map((x) => el('div', x === '⋮' ? 'gap' : '', x)));
}
function mark() {
  for (const part of stage.querySelectorAll('.part')) part.classList.toggle('on', +part.dataset.n === picked);
  for (const m of sizer.querySelectorAll('.fmap i')) m.classList.toggle('on', +m.dataset.n === picked);
}

function draw() {
  const { code } = data, files = everyFile(), one = files.length === 1, mode = modes(), going = new Set(filesOf(code));
  // (A map's is the whole file, in its order, so it's the scroll bar; an order's only what runs,
  // jumping about its files, so it has a scroll bar of its own: the user's choice, 2026-12-28.)
  // (First, as whether it has its own changes the width there is for the columns.)
  cols.classList.toggle('map-scrolls', code.kind === 'map');
  const scroll = { x: cols.scrollLeft, y: cols.scrollTop };
  stage.replaceChildren();
  const columns = files.map((file, i) => {
    const col = el('section', `col${one ? ' one' : ''}`), main = el('div', 'main'), parts = el('div', 'parts'), map = el('div', 'fmap');
    col.setAttribute('aria-label', file);
    col.classList.toggle('wrapped', !!wraps()[file]);
    col.classList.toggle('aside', !going.has(file));
    col.style.setProperty('--edge', FILE_COLOURS[i % FILE_COLOURS.length]);
    main.append(parts, map);
    const grip = el('i', 'grip');
    grip.dataset.file = file;
    col.append(head(file, i, one), main, grip);
    // (A width the user gave it, dragging its edge.)
    if (widths[file]) col.style.flex = `0 0 ${widths[file]}px`;
    stage.append(col);
    return { file, col, parts, map, colour: FILE_COLOURS[i % FILE_COLOURS.length] };
  });
  // Each column as wide as most of its lines need, not one width for all (the user's ask,
  // 2026-12-28), more if there's room, past that sideways; and never narrower than a fork's switch in
  // it, which hung over its edge.
  for (const c of columns) {
    c.col.style.setProperty('--col-w', `${naturalWidth(c.file)}px`);
    // (By every switch it could show, whichever ways are picked, so it's the same width each way.)
    const forks = (base?.parts ?? []).filter((p) => p.file === c.file && p.fork?.others?.length).map((p) => ({ key: '', picked: 0, names: [p.fork.taken, ...p.fork.others.map((o) => o.when)] }));
    const most = Math.max(0, ...forks.map(switchWidth));
    c.col.style.minWidth = most ? `${Math.max(MIN_COL, most + 2 * SWITCH_IN)}px` : '';
  }
  // (Before the parts are measured: their words wrap to the width they're given.)
  fillWidth();
  const alt = shades(code.parts);
  const els = code.parts.map((p, i) => {
    const c = columns.find((x) => x.file === p.file), part = partEl(p, i, p.file, modeOf(i, p.file, mode));
    if (alt[i]) part.classList.add('alt');
    // (In one way of a fork: tinted its colour.)
    const way = data.ways?.[i];
    if (way) { part.classList.add('in-way'); part.style.setProperty('--way', WAY_COLOURS[way.n % WAY_COLOURS.length]); }
    c.parts.append(part);
    number(part, p);
    return part;
  });
  callBlocks();
  // (A part reached by a call shown in the one before: its title level with that call.)
  const titleMid = 13;
  // (In code, its first line that runs level with it instead, the line straight into that: the
  // user's ask, 2026-12-28.)
  const pulls = code.parts.map((p, i) => {
    const at = i ? callMid(els[i - 1]) : null;
    if (at == null || !data.vias?.[i]?.calls || code.parts[i - 1].file === p.file) return null;
    // (An explained one, its top just under the call, the line across and down into it, never back
    // up: the user's rule, 2026-12-28, that execution always runs down.)
    if (!els[i].querySelector('.code')) return at + 14;
    const r = rowOf(els[i], firstOf(i));
    return r != null ? at - r : at - titleMid;
  });
  // (Every part apart from the one before in its file, with its line between, even running on
  // from the very next line, explained or code: the user's asks, 2026-12-28.)
  const spaced = code.parts.map((p, i) => { const o = code.parts[i - 1]; return !!(o && o.file === p.file); });
  // (Under a fork, room for its switch.)
  for (const f of data.forks ?? []) if (f.from < code.parts.length) spaced[f.from] = FORK_GAP;
  const { tops, height } = stack(code.parts, els.map((e) => e.offsetHeight), GAP, pulls, spaced);
  els.forEach((e, i) => { e.style.top = `${tops[i]}px`; });
  // Each fork's switch, under where it branches, kept in sight as its ways' parts are scrolled by
  // (the user's ask, 2026-12-28): sticky, in a lane as long as they are, out of the zoomed stage
  // (where nothing sticks: in #sizer, as the pinned heads are), placed in zoomed units.
  for (const l of lanes) l.el.remove();
  lanes = [];
  for (const f of data.forks ?? []) {
    const c = columns.find((x) => x.file === code.parts[f.at].file), top = tops[f.at] + els[f.at].offsetHeight;
    let end = top + FORK_GAP;
    for (let k = f.from; k <= f.to; k++) end = Math.max(end, tops[k] + els[k].offsetHeight);
    const lane = el('div', 'way-lane');
    lane.dataset.key = f.key;
    lane.style.setProperty('--at', `${top}px`);
    lane.style.setProperty('--long', `${end - top}px`);

    lane.append(waySwitch(f));
    sizer.append(lane);
    lanes.push({ el: lane, col: c.col, at: top, long: end - top, depth: f.depth ?? 0 });
  }
  for (const c of columns) c.parts.style.height = `${height + 24}px`;
  const topH = columns[0].col.querySelector('.top').offsetHeight;
  sizer.style.setProperty('--top-h', `${topH}px`);
  // Each column's map: its file, the parts in it marked where they are.
  for (const c of columns) {
    const total = data.files[c.file]?.total || Math.max(...code.parts.filter((p) => p.file === c.file).map((p) => p.to));
    code.parts.forEach((p, i) => {
      if (p.file !== c.file) return;
      const m = el('i');
      m.dataset.n = i;
      m.style.top = `${(100 * (p.from - 1)) / total}%`;
      m.style.height = `${(100 * (p.to - p.from + 1)) / total}%`;
      m.style.background = code.kind === 'map' ? paint(p.flows.map((f) => FLOW_COLOURS[f % FLOW_COLOURS.length]), 4) ?? 'var(--none)' : c.colour;
      c.map.append(m);
    });
    c.total = total;
    c.spans = code.parts.flatMap((p, i) => (p.file === c.file ? [{ from: p.from, to: p.to, y: tops[i], h: els[i].offsetHeight, n: i }] : []));
  }
  mapped = columns;
  pinUp(columns);
  // What runs going from one file to another: links(), drawn again as columns are dragged wider.
  laid = { tops, els, columns, topH, height, titleMid };
  links();
  mark();
  markAsked();
  same = null;
  drawPicked();
  fitSizer();
  cols.scrollLeft = scroll.x;
  cols.scrollTop = scroll.y;
  showView();
}

// The lines from one file's part to the next's (laid: what draw() laid out). From the line that calls
// it, or, back from a call, the part's last line that runs (not the faded lines after it: the user's
// find, 2026-12-28), in code; straight across to the next part's title when it's level with it, or
// across into its column and down inside it to the title (the user's choice, 2026-12-28). From a
// part's end when it's explained, not shown.
let laid = null;
function links() {
  over.querySelector('#links')?.remove();
  const { code } = data;
  if (!laid) return;
  const { tops, els, columns, topH, height, titleMid } = laid;
  const ns = 'http://www.w3.org/2000/svg', svg = document.createElementNS(ns, 'svg');
  svg.id = 'links';
  svg.setAttribute('width', stage.scrollWidth);
  svg.setAttribute('height', height + topH + 24);
  // Each its own line, with dashes moving along it the way it runs (the user's ask, 2026-12-28; no
  // arrowheads, which bent badly on tight corners: their choice, the same day).
  const line = (d) => { for (const c of ['under', 'runs']) { const p = document.createElementNS(ns, 'path'); p.setAttribute('d', d); p.setAttribute('class', c); svg.append(p); } };
  code.parts.forEach((p, i) => {
    const q = code.parts[i + 1];
    if (!q) return;
    const a = columns.find((x) => x.file === p.file), b = columns.find((x) => x.file === q.file);
    const y1 = topH + tops[i + 1], xb = b.col.offsetLeft + 39;
    // (An explained part, no code in it, is joined at its top's middle and left from its bottom's:
    // the user's choice, 2026-12-28.)
    const explained = (e) => !e.querySelector('.code'), sr = stage.getBoundingClientRect();
    const mid = (e) => { const r = e.getBoundingClientRect(); return Math.round((r.left + r.width / 2 - sr.left) / zoom); };
    const into = explained(els[i + 1]) ? mid(els[i + 1]) : null;
    // (Back from a call, the call marked in the next part: the line goes on past its title to just
    // under that call, where it carries on, the user's ask, 2026-12-28.)
    const backAt = els[i + 1].querySelector('.code > .back-block'), landRow = backAt && els[i + 1].querySelector(`.code > div[data-n="${q.from}"]`);
    // (Straight down the column's edge, the marked call's block reaching out to it, the line its
    // edge: the user's asks, 2026-12-28.)
    const land = landRow ? { x: b.col.offsetLeft + CALL_IN, y: topH + tops[i + 1] + landRow.parentElement.offsetTop + landRow.offsetTop + landRow.offsetHeight / 2, top: topH + tops[i + 1] + backAt.parentElement.offsetTop + backAt.offsetTop } : null;
    const landing = land && `V${land.y}H${land.x}`;
    // (From an explained part into code: to its first line that runs, not its title, the user's
    // ask, 2026-12-28; past the call it comes back from, if it marks one.)
    const firstRow = into == null ? els[i + 1].querySelector(`.code > div[data-n="${firstOf(i + 1)}"]`) : null;
    const toFirst = firstRow && `H${b.col.offsetLeft + 12}V${topH + tops[i + 1] + firstRow.parentElement.offsetTop + firstRow.offsetTop + firstRow.offsetHeight / 2}H${b.col.offsetLeft + CALL_IN}`;
    if (q.file === p.file) {
      // To what's next in the same file: down its column's left edge to the next part's title, or
      // over its top into its middle when it's explained (the user's asks, 2026-12-28: what runs on
      // joined too, as calls are), the very next line's too.
      const inAt = a.col.offsetLeft + CALL_IN;
      const last = els[i].querySelector(`.code > div[data-n="${p.to}"]`), lastMid = last && last.parentElement.offsetTop + last.offsetTop + last.offsetHeight / 2;
      // (From an explained part, straight down out of its bottom's middle, as between files: going
      // round by the column's edge drew a box in the gap, the user's find, 2026-12-28.)
      if (explained(els[i])) {
        const x0 = mid(els[i]), y0 = topH + tops[i] + els[i].offsetHeight, ym = Math.round((y0 + y1) / 2), x1 = into ?? xb;
        if (y1 > y0) line(toFirst ? `M${x0} ${y0}V${ym}${toFirst}` : x0 === x1 ? `M${x0} ${y0}V${y1}` : `M${x0} ${y0}V${ym}H${x1}V${y1}`);
        return;
      }
      // (Beside the call's block, never through it, which would look like one line of it joined:
      // the user's find, 2026-12-28.)
      // (From a call, or back from one, its line; on down the file, from the part's end, pointing at
      // no line of it, which looked like a call: the user's find, 2026-12-28. Execution always runs
      // on down the column, the code moved down for it, never back up: theirs too.)
      const xg = a.col.offsetLeft + 12, at = callMid(els[i]) ?? (data.vias?.[i + 1]?.returns ? lastMid : null);
      // (Code running on into code further down, no line: the code reads on, its skip marked, and a
      // line from no line of it looked wrong, the user's find, 2026-12-28.)
      // (Code running on into the next part, no call between: across the gap, its bottom's middle to
      // the next one's top, as explained parts are joined, the user's ask, 2026-12-28; not from the
      // column's edge, which pointed at no line of it.)
      if (at == null) {
        const x0 = mid(els[i]), y0 = topH + tops[i] + els[i].offsetHeight, ym = Math.round((y0 + y1) / 2), x1 = into ?? mid(els[i + 1]);
        if (y1 > y0) line(x0 === x1 ? `M${x0} ${y0}V${y1}` : `M${x0} ${y0}V${ym}H${x1}V${y1}`);
        return;
      }
      const start = at != null ? `M${inAt} ${topH + tops[i] + at}H${xg}` : `M${xg} ${topH + tops[i] + els[i].offsetHeight}`;
      line(into != null ? `${start}V${y1 - 12}H${into}V${y1}` : land ? `${start}${landing}` : toFirst ? `${start}${toFirst}` : `${start}V${y1 + titleMid}H${xb}`);
      return;
    }
    const from = els[i].querySelector('.code .via') ?? els[i].querySelector(`.code > div[data-n="${p.to}"]`);
    if (from) {
      const yv = topH + tops[i] + (callMid(els[i]) ?? from.parentElement.offsetTop + from.offsetTop + from.offsetHeight / 2), right = b.col.offsetLeft > a.col.offsetLeft;
      // (Out of the call's block on the side its line leaves by, its moving edge on that side too:
      // the user's ask, 2026-12-28.)
      const blk = els[i].querySelector('.call-block');
      blk?.classList.toggle('out-right', right);
      const xs = right ? (blk ? Math.round((blk.getBoundingClientRect().right - sr.left) / zoom) : a.col.offsetLeft + (a.room ?? a.map).offsetLeft - 6) : a.col.offsetLeft + (blk ? CALL_IN : 6);
      // (Into an explained part from above: over its top when the call's level with it or below.)
      if (into != null) line(yv < y1 - 12 ? `M${xs} ${yv}H${into}V${y1}` : `M${xs} ${yv}H${b.col.offsetLeft + 14}V${y1 - 12}H${into}V${y1}`);
      else if (land && land.top > yv) line(`M${xs} ${yv}H${b.col.offsetLeft + 12}${landing}`);
      else if (firstRow) {
        const fy = topH + tops[i + 1] + rowOf(els[i + 1], firstOf(i + 1)), fx = b.col.offsetLeft + CALL_IN;
        line(Math.abs(fy - yv) < 2 ? `M${xs} ${yv}H${fx}` : fy > yv ? `M${xs} ${yv}H${b.col.offsetLeft + 12}V${fy}H${fx}` : `M${xs} ${yv}H${xb}V${y1}`);
      } else line(Math.abs(y1 + titleMid - yv) < 2 ? `M${xs} ${yv}H${xb}` : `M${xs} ${yv}H${xb}V${y1}`);
    } else {
      const x0 = explained(els[i]) ? mid(els[i]) : a.col.offsetLeft + 39, y0 = topH + tops[i] + els[i].offsetHeight, ym = Math.round((y0 + y1) / 2);
      line(toFirst && explained(els[i]) ? `M${x0} ${y0}V${ym}${toFirst}` : land && into == null ? `M${x0} ${y0}V${ym}H${b.col.offsetLeft + 12}${landing}` : `M${x0} ${y0}V${ym}H${into ?? xb}V${y1}`);
    }
  });
  over.append(svg);
}

// Columns made wider or narrower by dragging their right edges (the user's ask, 2026-12-28): one
// column, or with Shift held every one at once, the card scrolling sideways as far as they need;
// never under the width a column starts at. A double click puts it back (with Shift, all of them).
// Kept for each card.
const MIN_COL = 340, SWITCH_IN = 24; // (the least room either side of a switch)
// How wide a column needs to be for most of its lines (four in five) to show whole: its lines the
// card has, by how many characters, in the code's own font, with its numbers and map beside them.
let charW = 0;
function naturalWidth(file) {
  const f = data.files[file];
  const lens = Object.values(f?.lines ?? {}).map((l) => l.replace(/\t/g, '  ').trimEnd().length).filter((n) => n > 0).sort((a, b) => a - b);
  if (!lens.length) return MIN_COL;
  if (!charW) { const c = document.createElement('canvas').getContext('2d'); c.font = '11.5px ui-monospace, Menlo, monospace'; charW = c.measureText('0'.repeat(100)).width / 100; }
  const most = lens[Math.floor(lens.length * 0.8)];
  return Math.min(1000, Math.max(MIN_COL, Math.ceil(78 + most * charW + 12 + 20)));
}
// A fork's switch's width, laid out once out of sight.
function switchWidth(f) {
  // (In a lane, as it's drawn, its type and buttons styled as there.)
  const lane = el('div', 'way-lane'), s = waySwitch(f);
  lane.style.cssText = 'visibility: hidden; height: auto; width: max-content;';
  lane.append(s);
  sizer.append(lane);
  const w = s.offsetWidth;
  lane.remove();
  return w;
}
let linking = false;
const WIDTHS = `code-widths:${DOC}`;
let widths = DOC ? kept(WIDTHS, {}) : {};
function setWidth(col, w) { col.style.flex = `0 0 ${w}px`; }
stage.addEventListener('pointerdown', (e) => {
  const grip = e.target.closest?.('.grip');
  if (!grip || e.button !== 0) return;
  e.preventDefault();
  e.stopPropagation();
  const col = grip.closest('.col'), start = { x: e.clientX, w: col.getBoundingClientRect().width / zoom };
  const all = [...stage.querySelectorAll('.col')];
  try { grip.setPointerCapture(e.pointerId); } catch { /* (a pointer already gone) */ }
  document.documentElement.classList.add('resizing');
  let w = start.w, each = false;
  const move = (m) => {
    w = Math.max(MIN_COL, parseFloat(col.style.minWidth) || 0, Math.round(start.w + (m.clientX - start.x) / zoom));
    each = m.shiftKey;
    for (const c of all) if (c === col || each) setWidth(c, w);
    // (The lines between parts follow, as the columns move.)
    if (!linking) { linking = true; requestAnimationFrame(() => { linking = false; fitSizer(); links(); }); }
    // (Those let go of with Shift, back to what they were.)
    if (!each) for (const c of all) if (c !== col) c.style.flex = widths[c.getAttribute('aria-label')] ? `0 0 ${widths[c.getAttribute('aria-label')]}px` : '';
  };
  const done = () => {
    grip.removeEventListener('pointermove', move);
    document.documentElement.classList.remove('resizing');
    for (const c of all) if (c === col || each) widths[c.getAttribute('aria-label')] = w;
    keep(WIDTHS, widths);
    draw();
  };
  grip.addEventListener('pointermove', move);
  grip.addEventListener('pointerup', done, { once: true });
  grip.addEventListener('pointercancel', done, { once: true });
}, true);
stage.addEventListener('dblclick', (e) => {
  const grip = e.target.closest?.('.grip');
  if (!grip) return;
  if (e.shiftKey) widths = {}; else delete widths[grip.dataset.file];
  keep(WIDTHS, widths);
  draw();
});

// A caret in a file's code, or a name picked out in it: everything in that file that means the same
// lit up, in its code and on its map (the user's ask, 2026-12-28: that variable in its scope, not
// every word spelled the same). Put down when the caret's elsewhere, or with Escape.
let same = null; // { col, b }
function sameAt() {
  const s = getSelection();
  if (!s.rangeCount) return null;
  const node = s.anchorNode, line = node?.parentElement?.closest?.('.code .t');
  if (!line) return null;
  // The token the caret's in, or just after (at a name's end, as an editor has it).
  let t = node.nodeType === 3 ? node.parentElement : node.childNodes[s.anchorOffset] ?? node;
  if (!t?.dataset?.b && node.nodeType === 3 && s.anchorOffset === 0) t = (t.dataset ? t : node).previousSibling;
  if (!t?.dataset?.b && node.nodeType === 3 && s.anchorOffset === node.length) t = node.parentElement?.dataset?.b ? node.parentElement : node.nextSibling;
  if (!t?.dataset?.b) return null;
  return { col: t.closest('.col'), b: t.dataset.b };
}
function showSame(now) {
  if (same && now && same.col === now.col && same.b === now.b) return;
  for (const t of stage.querySelectorAll('.same')) t.classList.remove('same');
  for (const r of sizer.querySelectorAll('.fmap .ref')) r.remove();
  same = now;
  if (!now?.col) return;
  for (const t of now.col.querySelectorAll(`.code [data-b="${now.b}"]`)) t.classList.add('same');
  const c = mapped.find((x) => x.col === now.col);
  for (const n of data.files[c?.file]?.refs?.[now.b] ?? []) {
    const r = el('b', 'ref');
    r.style.top = `${(100 * (n - 0.5)) / c.total}%`;
    c.map.append(r);
  }
}
document.addEventListener('selectionchange', () => { showSame(sameAt()); drawPicked(); });

// A thread about some of the code, by a long press (the user's choice, 2026-12-28): on a name, about
// that name; elsewhere on a line, its statement; on a part's explanation or title, the whole part.
// Its card (code-ref.js) picks whole statements, a level at a time, from there.
const NOT_NAMES = new Set(['com', 'str', 'esc', 'pun', 'op', 'num', 're']);
// On a file's head, the whole file; on a part's explanation, its words, from the sentence pressed
// (the user's choice, 2026-12-28: changed by a passage's pins, within that part's explanation).
function pressedAt(target, x, y) {
  const pin = target?.closest?.('.pincol');
  if (pin?.dataset.file && target.closest('.top') && !DRAFT) {
    const file = pin.dataset.file, total = data.files[file]?.total;
    // (The file itself, by its path: the user's choice, 2026-12-28.)
    return total ? { file, from: 1, to: total, token: null, whole: true, on: target.closest('.top').getBoundingClientRect() } : null;
  }
  const part = target?.closest?.('.part'), file = part?.closest('.col')?.getAttribute('aria-label');
  const p = part && data?.code.parts[+part.dataset.n];
  if (!p || !file || DRAFT) return null;
  const row = target.closest('.code > div[data-n]');
  if (row) {
    const n = +row.dataset.n, line = row.querySelector('.t'), tok = target.closest('.t > span');
    let token = null;
    if (tok && !NOT_NAMES.has(tok.className.replace(/^k-/, '')) && /\w/.test(tok.textContent)) {
      let start = 0;
      for (const c of line.childNodes) { if (c === tok) break; start += c.textContent.length; }
      token = { line: n, start, end: start + tok.textContent.length, text: tok.textContent };
    }
    return { file, from: n, to: n, token, on: (tok ?? line).getBoundingClientRect() };
  }
  if (target.closest('.code')) return null; // (a gap, or a fold)
  // (On its explanation, the sentence pressed; on its title, what it shows: all its explanation in
  // Explain, its code in Code, the user's choice, 2026-12-28.)
  const words = target.closest('.explain .words') ?? (target.closest('.title') && part.querySelector('.explain .words'));
  if (words && p.explain) {
    const r = !target.closest('.title') && document.caretRangeFromPoint?.(x, y);
    const at = r && words.contains(r.startContainer) ? r.startOffset : null;
    const { start, end } = at == null ? { start: 0, end: p.explain.length } : sentenceAt(p.explain, at);
    return { file, from: p.from, to: p.to, token: null, said: { title: p.title, start, end, text: p.explain.slice(start, end) }, explain: p.explain, on: words.getBoundingClientRect() };
  }
  return { file, from: p.from, to: p.to, token: null, on: part.getBoundingClientRect() };
}
function askAbout(at) {
  const { file, from, to, token, said, whole, on } = at, lines = data.files[file]?.lines ?? {};
  lastPress = at;
  // (The whole file's lines aren't here: its thread's card reads them, as it does for the levels.)
  const text = to - from > 400 ? '' : Array.from({ length: to - from + 1 }, (_, k) => lines[from + k] ?? '').join('\n');
  pressed = [{ file, from, to, token, said }];
  if (whole) {
    pressed = null;
    markAsked();
    return emitTo('main', 'passage-open', { view: VIEW, wide: innerWidth, on: { left: on.left, right: on.right, top: on.top, bottom: on.bottom }, thread: null,
      take: { from: VIEW, about: { doc: DOC, kind: 'code', title: data.code.title ?? 'Code', repo: data.code.repo ?? REPO, commit: data.code.commit ?? COMMIT, parts: [{ file, from, to, text: '', whole: true }] },
        among: { file } } });
  }
  if (said) {
    markAsked();
    return emitTo('main', 'passage-open', { view: VIEW, wide: innerWidth, on: { left: on.left, right: on.right, top: on.top, bottom: on.bottom }, thread: null,
      take: { from: VIEW, about: { doc: DOC, kind: 'code', title: data.code.title ?? 'Code', repo: data.code.repo ?? REPO, commit: data.code.commit ?? COMMIT, parts: [{ file, from, to, text, said }] },
        among: { said: { text: at.explain } } } });
  }
  markAsked();
  emitTo('main', 'passage-open', { view: VIEW, wide: innerWidth, on: { left: on.left, right: on.right, top: on.top, bottom: on.bottom }, thread: null,
    take: { from: VIEW, about: { doc: DOC, kind: 'code', title: data.code.title ?? 'Code', repo: data.code.repo ?? REPO, commit: data.code.commit ?? COMMIT, parts: [{ file, from, to, text, ...(token && { token }) }] },
      among: { code: { id: DOC, file, from, to, token } } } });
}
if (DOC) longPress({
  view: VIEW, on: cols,
  can: (down) => !down.target.closest?.('button, .way-lane, .fmap, a'),
  highlighted: () => null,
  guess: (x, y, target) => pressedAt(target, x, y),
  picked: (at) => askAbout(at),
});
// What a thread being started is about (`pressed`), marked in the card: its lines, and the name if it's about one.
let pressed = null;
function markAsked() {
  for (const e of stage.querySelectorAll('.asked, .asked-name')) e.classList.remove('asked', 'asked-name', 'asked-first', 'asked-last');
  CSS.highlights?.delete('asked');
  for (const a of pressed ?? []) {
    // (Words of an explanation: marked in it, as a passage is.)
    if (a.said) {
      const i = data.code.parts.findIndex((p) => p.file === a.file && p.from === a.from && p.to === a.to);
      const words = stage.querySelector(`.part[data-n="${i}"] .explain .words`)?.firstChild;
      if (words && window.Highlight) {
        const r = document.createRange();
        r.setStart(words, Math.min(a.said.start, words.length));
        r.setEnd(words, Math.min(a.said.end, words.length));
        CSS.highlights.set('asked', new Highlight(r));
      }
      continue;
    }
    const col = [...stage.querySelectorAll('.col')].find((c) => c.getAttribute('aria-label') === a.file);
    for (const row of col?.querySelectorAll('.code > div[data-n]') ?? []) {
      const n = +row.dataset.n;
      if (n < a.from || n > a.to) continue;
      if (a.token) {
        if (n !== a.token.line) continue;
        let at = 0;
        for (const c of row.querySelector('.t').childNodes) { if (at === a.token.start && c.nodeType === 1) { c.classList.add('asked-name'); break; } at += c.textContent.length; }
        continue;
      }
      row.classList.add('asked');
      if (n === a.from || !row.previousElementSibling?.classList.contains('asked')) row.classList.add('asked-first');
    }
    for (const row of col?.querySelectorAll('.code > div.asked') ?? []) if (!row.nextElementSibling?.classList.contains('asked')) row.classList.add('asked-last');
  }
}
// (Asked again once the card's back from filling the window, from where it was pressed, in sight.)
let lastPress = null;
listen('passage-again', ({ payload }) => {
  if (payload.view !== VIEW || !lastPress) return;
  const c = mapped.find((x) => x.file === lastPress.file);
  if (c) scrollToY(yOfLine(c.spans, lastPress.token?.line ?? lastPress.from) - viewRange().h / 3);
  requestAnimationFrame(() => {
    const row = [...stage.querySelectorAll('.col')].find((x) => x.getAttribute('aria-label') === lastPress.file)?.querySelector(`.code > div[data-n="${lastPress.token?.line ?? lastPress.from}"]`);
    askAbout({ ...lastPress, on: (row ?? cols).getBoundingClientRect() });
  });
});
listen('passage-moved', ({ payload }) => { if (payload.view === VIEW) { pressed = payload.parts; markAsked(); } });
listen('passage-done', ({ payload }) => { if (payload.view === VIEW) { pressed = null; markAsked(); } });
// Its place, asked of a thread about it: the card in front, its first line in sight, marked.
listen('passage-show', ({ payload }) => {
  if (payload.doc !== DOC || payload.kind !== 'code') return;
  window.__TAURI__.event.emit('passage-here', { card: payload.card });
  emitTo('main', 'card-front', { view: VIEW });
  const [p] = payload.parts, c = mapped.find((x) => x.file === p.file);
  if (c) { scrollToY(yOfLine(c.spans, p.token?.line ?? p.from) - viewRange().h / 3); showView(); }
  asked = payload.parts;
  markAsked();
  setTimeout(() => { asked = null; markAsked(); }, 2500);
});

// What's picked out of the code, drawn as the old code editor drew it (the user's ask, 2026-12-28;
// its selection-renderer.ts, as VS Code's): each line's stretch to its text's end, a character more
// where it goes on to the next line, its outer corners rounded and its inner bends curved; never
// the line numbers. (The page's own selection is there, unseen, for copying.)
const ROUND = 3;
function drawPicked() {
  for (const p of stage.querySelectorAll('.code > .pick')) p.remove();
  const s = getSelection();
  if (!s.rangeCount || s.isCollapsed) return;
  const range = s.getRangeAt(0);
  for (const box of stage.querySelectorAll('.code')) {
    if (!range.intersectsNode(box)) continue;
    const at = box.getBoundingClientRect(), scale = at.width / box.offsetWidth || 1;
    const lines = [...box.querySelectorAll(':scope > div > .t')].filter((t) => range.intersectsNode(t));
    const bits = [];
    for (const t of lines) {
      const r = document.createRange();
      r.selectNodeContents(t);
      if (range.compareBoundaryPoints(Range.START_TO_START, r) > 0) r.setStart(range.startContainer, range.startOffset);
      const goesOn = range.compareBoundaryPoints(Range.END_TO_END, r) > 0;
      if (!goesOn) r.setEnd(range.endContainer, range.endOffset);
      const em = parseFloat(getComputedStyle(t).fontSize) * 0.6;
      // (Its rows: one, or more when wrapped.)
      const rows = [];
      for (const q of r.getClientRects()) {
        if (q.width === 0 && r.toString()) continue;
        const row = rows.find((x) => Math.abs(x.top - q.top) < 4);
        if (row) { row.left = Math.min(row.left, q.left); row.right = Math.max(row.right, q.right); } else rows.push({ top: q.top, bottom: q.bottom, left: q.left, right: q.right });
      }
      const line = t.getBoundingClientRect(), lh = 18 * scale;
      // (Each a whole row tall, so the rows meet: a row's the line's, or a wrapped line's part.)
      for (const q of rows) { const k = Math.max(0, Math.floor((q.top + 2 - line.top) / lh)); q.top = line.top + k * lh; q.bottom = q.top + lh; }
      for (let i = rows.length - 1; i > 0; i--) for (let j = 0; j < i; j++) if (Math.abs(rows[j].top - rows[i].top) < 1) { rows[j].left = Math.min(rows[j].left, rows[i].left); rows[j].right = Math.max(rows[j].right, rows[i].right); rows.splice(i, 1); break; }
      if (!rows.length) { if (!goesOn) continue; const x = r.getBoundingClientRect().left || line.left; rows.push({ top: line.top, bottom: line.top + lh, left: x, right: x }); }
      rows.sort((a, b) => a.top - b.top);
      if (goesOn) rows[rows.length - 1].right += em * scale;
      for (const q of rows) bits.push({ top: (q.top - at.top) / scale, height: (q.bottom - q.top) / scale, left: (q.left - at.left) / scale, right: Math.min(q.right, line.right) / scale - at.left / scale });
    }
    bits.forEach((b, i) => {
      const up = bits[i - 1] && Math.abs(bits[i - 1].top + bits[i - 1].height - b.top) < 2 ? bits[i - 1] : null;
      const down = bits[i + 1] && Math.abs(b.top + b.height - bits[i + 1].top) < 2 ? bits[i + 1] : null;
      const d = el('i', 'pick');
      Object.assign(d.style, { top: `${b.top}px`, left: `${b.left}px`, width: `${Math.max(1, b.right - b.left)}px`, height: `${b.height}px` });
      // Its corners: rounded where nothing's beside them (outside), square where the next is level.
      const round = (other, edge, outward) => !other || (outward ? other[edge] !== b[edge] && (edge === 'left' ? other.left > b.left : other.right < b.right) : false);
      d.style.borderRadius = [round(up, 'left', true), round(up, 'right', true), round(down, 'right', true), round(down, 'left', true)].map((r) => (r ? `${ROUND}px` : '0')).join(' ');
      box.append(d);
      // Inside bends: where the line above or below reaches past this one, a curve filling the corner.
      const bend = (other, side, vert) => {
        if (!other || !(side === 'left' ? other.left < b.left - 0.5 : other.right > b.right + 0.5)) return;
        const c = el('i', `pick bend ${side} ${vert}`);
        Object.assign(c.style, { top: `${vert === 'top' ? b.top : b.top + b.height - ROUND}px`, left: `${side === 'left' ? b.left - ROUND : b.right}px` });
        box.append(c);
      };
      bend(up, 'left', 'top'); bend(up, 'right', 'top'); bend(down, 'left', 'bottom'); bend(down, 'right', 'bottom');
    });
  }
}

// A line's number pressed: its line picked out; with Shift, every line from what's picked to it.
stage.addEventListener('mousedown', (e) => {
  const n = e.target.closest?.('.code .n');
  const t = n?.parentElement.querySelector('.t');
  if (!t || e.button !== 0) return;
  e.preventDefault();
  const s = getSelection(), r = document.createRange();
  r.selectNodeContents(t);
  if (e.shiftKey && s.rangeCount && stage.contains(s.anchorNode)) {
    const from = s.getRangeAt(0);
    if (from.compareBoundaryPoints(Range.START_TO_START, r) <= 0) r.setStart(from.startContainer, from.startOffset); else r.setEnd(from.endContainer, from.endOffset);
  }
  s.removeAllRanges();
  s.addRange(r);
});
addEventListener('keydown', (e) => { if (e.key === 'Escape' && same) { getSelection().removeAllRanges(); showSame(null); } });

// The file map shows where the view is (the user's choice, 2026-12-28): the parts on screen lit up,
// the rest dimmed. On a map card it's the scroll bar too, dragged to move the view, a press on it
// off the parts in view bringing that line to the middle, and the card's own vertical scroll bar
// isn't shown (code.html), so there's one strip.
function viewRange() {
  const top = cols.scrollTop / zoom;
  const h = cols.clientHeight / zoom - (laid?.topH ?? 37);
  return { top, bottom: top + h, h };
}
function showView() {
  const { top, bottom } = viewRange();
  for (const c of mapped) {
    const seen = new Set(seenParts(c.spans, top, bottom));
    for (const m of c.map.children) m.classList.toggle('seen', seen.has(+m.dataset.n));
  }
}
// (Once the scrolling's settled a moment, and faded in and out: lit straight away, zoomed out many
// parts came and went at once, their long marks flashing as lines down the maps, the user's find,
// 2026-12-28.)
let viewing = 0;
cols.addEventListener('scroll', () => { clearTimeout(viewing); viewing = setTimeout(showView, 90); }, { passive: true });
cols.addEventListener('scroll', letGo, { passive: true });

// The stage, scaled by the zoom: what's scrolled sized as it's seen, filling the card at least; and
// the columns' heads and maps kept in sight as it's scrolled, as sticky would.
// The furthest out it zooms: every column across the card, none of it empty beside them (the user's
// choice, 2026-12-28), or 100% when they're already narrower than it.
function widest() {
  let w = 0;
  for (const c of stage.children) if (c.id !== 'links') w = Math.max(w, c.offsetLeft + c.offsetWidth);
  // (Not while the card has no size, folded away, say: that would be no zoom at all.)
  return cols.clientWidth && w ? Math.min(1, cols.clientWidth / w) : Math.min(1, zoom);
}
// The lines' dashes the same size on the screen, moving as fast, at any zoom (the user's ask,
// 2026-12-28: scaled with the card, they were smaller zoomed out at the same beat, so ran faster
// for their size): in the card's units, by 1/zoom.
const dashStyle = document.head.appendChild(document.createElement('style'));
let dashFor = 0;
function dashes() {
  const z = Math.round(zoom * 100) / 100;
  if (z === dashFor) return;
  dashFor = z;
  const k = 1 / z, name = `runs-${Math.round(z * 100)}`;
  // (Still where motion's reduced, as code.html has it.)
  dashStyle.textContent = `#links path.runs { stroke-dasharray: ${3 * k} ${13 * k}; } @media (prefers-reduced-motion: no-preference) { #links path.runs { animation-name: ${name}; } } @keyframes ${name} { to { stroke-dashoffset: ${-16 * k}; } }`;
}
// As wide as its columns at their own widths, or, if they'd leave room, as the card is at its usual
// size, the columns sharing what's left (the user's ask, 2026-12-28: one file was a narrow column
// with the card empty beside it). Zoomed out, it's narrower than the card, as before.
function fillWidth() {
  stage.style.width = '0px';
  let w = 0;
  for (const c of stage.children) if (c.id !== 'links') w = Math.max(w, c.offsetLeft + c.offsetWidth);
  stage.style.width = `${Math.max(w, cols.clientWidth)}px`;
}
function fitSizer() {
  dashes();
  // As wide as its columns at their own widths, set (WebKit makes it as wide as what's in them, set
  // apart, which is next to nothing: so nothing scrolled sideways and a pinch couldn't keep its
  // point, the user found, 2026-12-28).
  fillWidth();
  const least = widest();
  if (zoom < least - 1e-4) { zoom = least; document.documentElement.style.setProperty('--zoom', zoom); tellState(); }
  // (Not as wide as the card at least: its columns grew to fill that, zoomed out, so it was never
  // wider than the card and a pinch couldn't keep its point, the user found, 2026-12-28. They fill
  // it at their usual size already, and zoom no further out than that.)
  stage.style.minHeight = `${cols.clientHeight / zoom}px`;
  sizer.style.width = `${Math.max(stage.offsetWidth * zoom, hold?.w ?? 0)}px`;
  sizer.style.height = `${Math.max(stage.offsetHeight * zoom, hold?.h ?? 0)}px`;
  // (The maps as tall as what's seen of the card, to its bottom edge.)
  sizer.style.setProperty('--view-h', `${cols.clientHeight}px`);
  placePins();
}
// Each column's head and map, out of it to the pinned layer (#pins), a space of their size left.
function pinUp(columns) {
  pins.replaceChildren();
  mapPins.replaceChildren();
  for (const c of columns) {
    const top = c.col.querySelector(':scope > .top'), room = el('div', 'top-room');
    room.style.height = `${top.offsetHeight}px`;
    top.replaceWith(room);
    c.room = el('div', 'fmap-room');
    c.map.replaceWith(c.room);
    c.pin = el('div', `pincol${c.col.classList.contains('aside') ? ' aside' : ''}`);
    c.pin.dataset.file = c.file;
    c.pin.append(top);
    pins.append(c.pin);
    c.mapPin = el('div', `pincol${c.col.classList.contains('aside') ? ' aside' : ''}`);
    c.mapPin.append(c.map);
    mapPins.append(c.mapPin);
  }
  placePins();
}
let lanes = [];
// Where each switch sticks: under those of the forks it's inside that are stuck there too, as tall
// as they're drawn at this zoom, and otherwise right under the heads. (Not a fixed step for each
// fork it's inside, which held one well down into the code with none stuck above it: the user's
// find, 2026-12-28.)
function stackLanes() {
  const line = cols.scrollTop / zoom; // (the top of what's seen, in the parts' own units)
  for (const l of lanes) {
    let stack = 0;
    for (const o of lanes) {
      if (o === l || o.col !== l.col || o.depth >= l.depth || o.at > l.at || o.at + o.long < l.at) continue;
      // (Stuck: its lane runs past the top of what's seen.)
      if (o.at < line + (6 + stack) / zoom && o.at + o.long > line) stack += (o.el.firstElementChild.offsetHeight + 4) * zoom;
    }
    l.el.style.setProperty('--stack', `${stack}px`);
  }
}
let stacking = 0;
cols.addEventListener('scroll', () => { cancelAnimationFrame(stacking); stacking = requestAnimationFrame(stackLanes); }, { passive: true });
function placePins() {
  for (const c of mapped) for (const p of [c.pin, c.mapPin]) if (p) { p.style.left = `${c.col.offsetLeft}px`; p.style.width = `${c.col.clientWidth}px`; }
  // (Centred in its column, the user's choice, 2026-12-28: by the column's width and its own, both
  // at the card's usual size.)
  for (const l of lanes) {
    l.el.style.setProperty('--left', `${l.col.offsetLeft}px`);
    const seg = l.el.firstElementChild;
    l.el.style.setProperty('--in', `${Math.max(0, (l.col.offsetWidth - seg.offsetWidth) / 2)}px`);
  }
  stackLanes();
}
// The line of the file at a point on a column's map.
const lineAt = (c, y) => (c.total * (y - c.map.getBoundingClientRect().top)) / c.map.getBoundingClientRect().height;
const scrollToY = (y) => { cols.scrollTop = Math.max(0, y) * zoom; };
sizer.addEventListener('pointerdown', (e) => {
  const c = mapped.find((x) => x.map.contains(e.target));
  if (!c || e.button !== 0 || !cols.classList.contains('map-scrolls')) return;
  e.preventDefault();
  e.stopPropagation();
  // (Pressed off the parts in view: that line to the middle first. Then dragged, the view moves as far
  // down the card as the pointer moves down the map, in proportion.)
  if (!e.target.classList.contains('seen')) { scrollToY(yOfLine(c.spans, lineAt(c, e.clientY)) - viewRange().h / 2); showView(); }
  const from = { y: e.clientY, scroll: cols.scrollTop }, per = cols.scrollHeight / c.map.getBoundingClientRect().height;
  try { c.map.setPointerCapture(e.pointerId); } catch { /* (a pointer already gone) */ }
  c.map.classList.add('dragging');
  const move = (m) => { cols.scrollTop = from.scroll + (m.clientY - from.y) * per; showView(); };
  const done = () => { c.map.classList.remove('dragging'); c.map.removeEventListener('pointermove', move); };
  c.map.addEventListener('pointermove', move);
  c.map.addEventListener('pointerup', done, { once: true });
  c.map.addEventListener('pointercancel', done, { once: true });
});
// (A press on the map isn't a click on the card, which would put down the part picked.)
// A tip of our own (no title, ever: the user's rule, 2026-12-28), for what's marked with data-tip,
// over it, where the pointer is along it, once it's rested there a moment.
const tip = document.getElementById('tip');
let tipFor = null, tipWait = 0;
const dropTip = () => { clearTimeout(tipWait); tipFor = null; tip.hidden = true; };
sizer.addEventListener('pointermove', (e) => {
  const t = e.target.closest?.('[data-tip]');
  if (t === tipFor) return;
  dropTip();
  if (!t) return;
  tipFor = t;
  tipWait = setTimeout(() => {
    tip.textContent = t.dataset.tip;
    tip.hidden = false;
    const r = t.getBoundingClientRect(), w = tip.offsetWidth, h = tip.offsetHeight;
    const x = Math.min(Math.max(8, e.clientX - w / 2), innerWidth - w - 8);
    const y = r.top - h - 6 >= 4 ? r.top - h - 6 : r.bottom + 6;
    Object.assign(tip.style, { left: `${Math.round(x)}px`, top: `${Math.round(y)}px` });
  }, 350);
});
sizer.addEventListener('pointerleave', dropTip);
cols.addEventListener('scroll', dropTip, { passive: true });
sizer.addEventListener('click', (e) => { if (cols.classList.contains('map-scrolls') && mapped.some((x) => x.map.contains(e.target))) e.stopPropagation(); }, true);
cols.addEventListener('click', () => { if (picked >= 0) { picked = -1; mark(); } });
let sizing = 0;
addEventListener('resize', () => { if (!data) return; cancelAnimationFrame(sizing); sizing = requestAnimationFrame(draw); });

// Zoomed as a canvas is (the user's ask, 2026-12-28): a pinch, or ⌘ and scrolling, about the pointer,
// what's under it staying there; far out to see many columns at once; the steps from the card's menu,
// ⌘+ and ⌘−, or the control in its corner, with Fit, every column across the card. Said to the
// window's page, and kept for the card.
const STEPS = [0.15, 0.2, 0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];
function tellState() { emitTo('main', 'pdf-state', { view: VIEW, zoom, pages: 1, layout: 'single' }); const z = document.getElementById('zoom-now'); if (z) z.textContent = `${Math.round(zoom * 100)}%`; }
let keeping = 0;
function setZoom(to, at) {
  const r = cols.getBoundingClientRect(), p = at ?? { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  const z = Math.min(STEPS.at(-1), Math.max(widest(), to));
  if (Math.abs(z - zoom) < 1e-4) return;
  // (The point under it, in the card's own units, kept where it is.)
  const x = (cols.scrollLeft + p.x - r.left) / zoom, y = (cols.scrollTop + p.y - r.top) / zoom;
  zoom = z;
  document.documentElement.style.setProperty('--zoom', zoom);
  fitSizer();
  cols.scrollLeft = x * zoom - (p.x - r.left);
  cols.scrollTop = y * zoom - (p.y - r.top);
  showView();
  tellState();
  clearTimeout(keeping);
  keeping = setTimeout(() => { const places = kept('pdf-places', {}); keep('pdf-places', Object.fromEntries(Object.entries({ ...places, [DOC]: { zoom, at: Date.now() } }).sort((a, b) => b[1].at - a[1].at).slice(0, 100))); }, 300);
}
const fit = () => setZoom(widest(), { x: cols.getBoundingClientRect().left, y: cols.getBoundingClientRect().top });
function act(action) {
  if (action === 'zoom-in') setZoom(STEPS.find((z) => z > zoom + 1e-3) ?? zoom);
  else if (action === 'zoom-out') setZoom(STEPS.findLast((z) => z < zoom - 1e-3) ?? widest());
  else if (action === 'zoom-reset') setZoom(1);
  else if (action === 'zoom-fit') fit();
}
// (A step at a time, however far a mouse's wheel turns in one go: a trackpad's are small.)
pinches(cols, () => zoom, (z, at) => { if (DOC) setZoom(zoom * Math.min(1.25, Math.max(0.8, z / zoom)), at); });
// (Dragged on what's empty, the card moves, as a canvas does.)
cols.addEventListener('pointerdown', (e) => {
  if (e.button !== 0 || e.target.closest('.part, .grip, .fmap, .top, button, a, #home')) return;
  e.preventDefault();
  const from = { x: e.clientX, y: e.clientY, l: cols.scrollLeft, t: cols.scrollTop };
  cols.classList.add('panning');
  try { cols.setPointerCapture(e.pointerId); } catch { /* (a pointer already gone) */ }
  const move = (m) => { cols.scrollLeft = from.l - (m.clientX - from.x); cols.scrollTop = from.t - (m.clientY - from.y); };
  const done = () => { cols.classList.remove('panning'); cols.removeEventListener('pointermove', move); };
  cols.addEventListener('pointermove', move);
  cols.addEventListener('pointerup', done, { once: true });
  cols.addEventListener('pointercancel', done, { once: true });
});
for (const [id, action] of [['zoom-out', 'zoom-out'], ['zoom-in', 'zoom-in'], ['zoom-fit', 'zoom-fit'], ['zoom-now', 'zoom-reset']]) document.getElementById(id)?.addEventListener('click', () => act(action));
listen('pdf-act', ({ payload }) => { if (payload.view === VIEW) act(payload.action); });
addEventListener('keydown', (e) => {
  if (document.querySelector('dialog[open]') || !e.metaKey || e.ctrlKey || e.altKey) return;
  const does = { '=': 'zoom-in', '+': 'zoom-in', '-': 'zoom-out', 0: 'zoom-reset' }[e.key.toLowerCase()];
  if (!does) return;
  e.preventDefault();
  act(does);
});
// (Suggestions on passages aren't for code cards: src/reading.rs says so before asking.)
listen('card-ask', ({ payload }) => {
  if (payload.view !== VIEW) return;
  invoke('card_answer', { id: payload.id, said: { problem: 'suggestions aren’t for code cards' } });
});

// Still being written by the AI: drawn again as each part comes in, kept where it's looked at, and
// said in its head (the user's ask, 2026-12-28). Its parts aren't checked until it's made.
const DRAFT = DOC?.startsWith('draft:') ? DOC.slice(6) : null;
let drafted = 0;
if (DRAFT) listen('code-draft', ({ payload }) => {
  if (payload?.task !== DRAFT || !data) return;
  cancelAnimationFrame(drafted);
  drafted = requestAnimationFrame(async () => {
    try {
      const was = { x: cols.scrollLeft, y: cols.scrollTop };
      data = await invoke('code_draft', { task: DRAFT });
      base = { parts: data.code.parts, vias: data.vias, sigs: data.sigs, firsts: data.firsts, alts: data.alts ?? {} };
      relay();
      draw();
      cols.scrollLeft = was.x;
      cols.scrollTop = was.y;
    } catch {}
  });
});
async function openCard() {
  cols.hidden = false;
  try {
    data = DRAFT ? await invoke('code_draft', { task: DRAFT }) : await invoke('code_read', { id: DOC });
    base = { parts: data.code.parts, vias: data.vias, sigs: data.sigs, firsts: data.firsts, alts: data.alts ?? {} };
    relay();
    zoom = kept('pdf-places', {})[DOC]?.zoom;
    if (!(zoom > 0.01)) zoom = 1;
    document.documentElement.style.setProperty('--zoom', zoom);
    document.getElementById('zooms').hidden = false;
    draw();
    drawCleared();
    drawOld();
    tellState();
    cols.focus({ preventScroll: true });
  } catch (error) {
    cols.hidden = true;
    home.hidden = false;
    home.replaceChildren(el('p', '', `This can’t be shown: ${error?.message ?? error}`));
  }
}

// Its repository's copy cleared from this Mac, as nothing kept needed it (tidy.rs): what it says is
// still shown, and its code can be downloaded again, at the commit it's of (the user's choice,
// 2026-12-23: what's cleared automatically is only the data).
const gone = document.getElementById('gone');
// Made before what the card's asked for last changed (src/code.rs's FORMAT): it may be missing what's
// been fixed or added since, said by a pill in its head, its words in a tip on hovering it, shown
// here under the head (the user's choice, 2026-12-28: not a notice at the card's foot).
let oldSaid = '';
function drawOld() {
  const c = data?.code;
  // (None said: 2 if it has what 2 brought, forks or branches left out, as a card made just before
  // cards were marked had.)
  const made = c?.format ?? (c?.skipped || base?.parts?.some((p) => p.fork) ? 2 : 1);
  const by = c?.app ? `openp41ge ${c.app}` : 'an older openp41ge';
  const notice = DRAFT ? { label: 'Being written', tip: 'Your AI is still writing this card. Its parts are shown as they come, and checked against the code once it’s done, so they may still change.' }
    : DOC && made < (data?.format ?? 1) ? { label: 'Older card', tip: `Made with ${by}, before code cards could show where what runs branches: it may be missing what’s been fixed or added since. Ask your AI to make it again.` } : null;
  const key = JSON.stringify(notice);
  if (key === oldSaid) return;
  oldSaid = key;
  emitTo('main', 'card-notice', { view: VIEW, notice });
}
// (Hovering the pill in the head: its words here, under the pill, along the card's top.)
listen('notice-tip', ({ payload }) => {
  if (payload?.view !== VIEW) return;
  clearTimeout(tipWait);
  tipFor = null;
  if (!payload.show || !oldSaid || oldSaid === 'null') { tip.hidden = true; return; }
  tip.textContent = JSON.parse(oldSaid).tip;
  tip.hidden = false;
  const w = tip.offsetWidth, x = Math.min(Math.max(8, payload.at * innerWidth - w / 2), innerWidth - w - 8);
  Object.assign(tip.style, { left: `${Math.round(x)}px`, top: '6px' });
});
function drawCleared(r = data?.repo) {
  const cleared = r && r.state !== 'ready';
  gone.hidden = !cleared;
  if (!cleared) return;
  const again = el('button', 'small go', r.state === 'downloading' ? 'Downloading…' : 'Download Again');
  again.type = 'button';
  again.setAttribute('aria-label', `Download ${r.name} again from ${r.from}, at ${short(r.commit)}`);
  again.addEventListener('click', async () => {
    if (r.state === 'downloading') return;
    try { await invoke('repo_again', { id: r.id, card: DOC }); } catch (error) { ask('It couldn’t be downloaded again', `${error}`); }
  });
  const words = r.state === 'downloading' ? `Downloading ${r.name} again, at ${short(r.commit)}…` : r.problem ? `Its code isn’t on this Mac: ${r.problem}.` : 'Its code was cleared from this Mac to save space, as no card that’s kept needed it. Its parts are still here.';
  gone.replaceChildren(el('span', '', words), again);
}
listen('repos-changed', ({ payload }) => {
  if (!DOC || !data?.repo) return;
  const r = (payload ?? []).find((x) => x.id === data.repo.id);
  if (!r) return;
  // (Back: shown with its code.)
  if (r.state === 'ready' && data.repo.state !== 'ready') return openCard();
  data.repo = r;
  drawCleared(r);
});

// --- The repositories and the code cards ----------------------------------------------------------

// With no code card in it: the repositories downloaded and the code cards made, in columns as the
// other lists' (columns.js), from the wireframes the user approved on 2026-12-23. By where each came
// from, stacked as folders are (Repositories › GitHub › openp41ge), then a repository's branches, a
// branch's commits (the newest first, older ones loading as it's scrolled to its end) and the code
// cards made at a commit. Every column the same width, the row scrolling sideways, every other one
// tinted (the user's choices, 2026-12-23). A commit chosen is the one the AI reads, should it be asked
// to fill this card (`code-chosen`, to the window).

// What the user calls this card to their AI, as the AI's told (reading.rs's card_number): its number,
// kept with it for good, which the window tells it (bar.html's numberOf; the user's choice,
// 2026-12-25). (The user's choice, 2026-12-23: the AI opens a repository in a card, never the user,
// who's told the card's number to give it.) Each place it's shown changes with it.
let NUMBER = '';
const numberHere = () => el('span', 'card-number', NUMBER);
listen('card-number', ({ payload }) => {
  if (payload?.view !== VIEW || !payload.number || payload.number === NUMBER) return;
  NUMBER = payload.number;
  for (const n of document.querySelectorAll('.card-number')) n.textContent = NUMBER;
});
emitTo('main', 'card-number-ask', { view: VIEW });
const list = document.getElementById('list');
let repos = [], cards = [];
listen('repos-changed', async ({ payload }) => { repos = await invoke('repos').catch(() => payload ?? []); if (!DOC) drawList(); });
// A repository the AI opened in this card, or what it made, put in it (reading.rs): shown here.
listen('fill-card', ({ payload }) => {
  if (payload?.view !== VIEW || DOC) return;
  if (payload.kind === 'codes' && payload.repo) location.href = `code.html?${new URLSearchParams({ repo: payload.repo })}`;
  if (payload.kind === 'code') location.href = `code.html?${new URLSearchParams({ name: payload.name, doc: payload.doc })}`;
});
listen('library-changed', async () => { if (DOC) return; cards = await invoke('code_cards').catch(() => cards); drawList(); });

// A block of text to copy, with its button top right, which says it's copied for a moment.
const COPY = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h8"/></svg>';
const COPIED = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
// (Its words, and a number in them that may change: copied as they are then.)
function copyable(...parts) {
  const box = el('div', 'eg'), b = el('button');
  b.type = 'button';
  b.innerHTML = COPY;
  b.setAttribute('aria-label', 'Copy');
  let back = 0;
  b.addEventListener('click', async (e) => {
    e.stopPropagation();
    try { await navigator.clipboard.writeText(copied(pre)); } catch { return; }
    b.innerHTML = COPIED;
    b.setAttribute('aria-label', 'Copied');
    clearTimeout(back);
    back = setTimeout(() => { b.innerHTML = COPY; b.setAttribute('aria-label', 'Copy'); }, 1500);
  });
  const pre = el('pre', 'mono');
  pre.append(...parts);
  box.append(pre, b);
  return box;
}
// A part of an example the user puts their own words in, shown as a blank to fill (the user's find,
// 2026-12-27: the examples' made-up words read as the app's own suggestion). Left out of what's
// copied, with a full stop just after it, so the user types their own straight in, with nothing to
// delete first (the user's choice, 2026-12-27).
const copied = (pre) => [...pre.childNodes].map((n) => (n.classList?.contains('blank') ? '\u0000' : n.textContent)).join('')
  .replace(/\u0000\./g, '\u0000').replace(/ ?\u0000 ?/g, ' ').replace(/ {2,}/g, ' ').trimStart();
const blank = (words) => { const s = el('span', 'blank', `[${words}]`); return s; };
const numbered = () => { const b = el('b', 'number mono card-number', NUMBER); b.setAttribute('aria-label', 'This card’s number, for your AI'); return b; };

const svg = (paths) => `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;
const ICONS = {
  site: svg('<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>'),
  mac: svg('<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>'),
  owner: svg('<circle cx="12" cy="8" r="3.5"/><path d="M5 20a7 7 0 0 1 14 0"/>'),
  folder: svg('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/>'),
  repo: svg('<path d="M5 4.5A1.5 1.5 0 0 1 6.5 3H19v15H6.5A1.5 1.5 0 0 0 5 19.5Zm0 15A1.5 1.5 0 0 0 6.5 21H19v-3"/>'),
  branch: svg('<circle cx="6" cy="5" r="2"/><circle cx="6" cy="19" r="2"/><circle cx="18" cy="7" r="2"/><path d="M6 7v10M18 9a6 6 0 0 1-6 6H6"/>'),
  code: svg('<path d="m8 7-5 5 5 5M16 7l5 5-5 5"/>'),
  arrow: svg('<path d="M5 12h14M13 6l6 6-6 6"/>'),
  open: svg('<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>'),
  plus: svg('<path d="M12 5v14M5 12h14"/>'),
  latest: svg('<path d="M20 11a8 8 0 1 0-2.3 5.7M20 5v6h-6"/>'),
  down: svg('<path d="M12 4v13M6 11l6 6 6-6M5 20h14"/>'),
};
const icon = (name) => { const s = el('span', 'glyph'); s.innerHTML = ICONS[name]; return s; };
const SITES = { 'github.com': 'GitHub', 'gitlab.com': 'GitLab', 'bitbucket.org': 'Bitbucket', 'codeberg.org': 'Codeberg' };
const siteName = (site) => SITES[site] ?? site;
const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const AGO = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });
function ago(ms) {
  const s = (ms - Date.now()) / 1000;
  for (const [unit, n] of [['year', 31536000], ['month', 2592000], ['week', 604800], ['day', 86400], ['hour', 3600], ['minute', 60]]) if (Math.abs(s) >= n) return AGO.format(Math.round(s / n), unit);
  return 'just now';
}

// The repositories, each the newest downloaded from its address (another of the same address, as it
// was once, is the same repository: its code cards are listed with it, by their commits).
const placeKey = (r) => `${r.site}\u0000${r.owner}\u0000${r.name}`;
function repositories() {
  const by = new Map();
  for (const r of repos) {
    const key = placeKey(r);
    const all = by.get(key) ?? { key, site: r.site, owner: r.owner, name: r.name, entries: [] };
    all.entries.push(r);
    by.set(key, all);
  }
  for (const one of by.values()) {
    // (The one to show: ready, the newest; or as the newest is.)
    one.entries.sort((a, b) => b.at - a.at);
    one.main = one.entries.find((r) => r.state === 'ready') ?? one.entries[0];
    const ids = new Set(one.entries.map((r) => r.id));
    one.cards = cards.filter((c) => ids.has(c.repo));
  }
  return [...by.values()];
}

// What's chosen, kept for the card (the user's to choose, nothing chosen for them but the commit the
// AI opened it at).
// (Each card its own: by its view.)
const CHOSEN = `code-list:${VIEW}`;
let chosen = kept(CHOSEN, {});
const choose = (what) => { chosen = what; keep(CHOSEN, chosen); drawList(); };
let told = '';
function tellChosen() {
  const one = repositories().find((r) => r.key === chosen.repo);
  const at = one?.main.state === 'ready' && chosen.commit ? { repo: one.main.id, commit: chosen.commit } : { repo: null, commit: null };
  const key = JSON.stringify(at);
  if (key === told) return;
  told = key;
  emitTo('main', 'code-chosen', { view: VIEW, ...at });
}

// Each repository's branches, and each branch's commits as far as they've been read.
const branches = new Map(), commits = new Map();
async function readBranches(r) {
  if (branches.has(r.id)) return;
  branches.set(r.id, null);
  try { branches.set(r.id, await invoke('repo_branches', { id: r.id })); } catch (error) { branches.set(r.id, { problem: `${error}` }); }
  drawList();
}
async function readCommits(r, branch) {
  const key = `${r.id}\u0000${branch}`;
  const was = commits.get(key) ?? { all: [], more: true, reading: false };
  if (was.reading || !was.more) return;
  commits.set(key, { ...was, reading: true });
  try {
    const got = await invoke('repo_commits', { id: r.id, branch, skip: was.all.length });
    commits.set(key, { all: [...was.all, ...got.commits], more: got.more, reading: false });
  } catch (error) { commits.set(key, { ...was, more: false, reading: false, problem: `${error}` }); }
  drawList();
}
async function getLatest(r) {
  if (getting) return;
  getting = r.id;
  drawList();
  try {
    await invoke('repo_latest', { id: r.id });
    branches.delete(r.id);
    for (const key of [...commits.keys()]) if (key.startsWith(`${r.id}\u0000`)) commits.delete(key);
  } catch (error) { ask(`${error}`); }
  getting = null;
  drawList();
}
let getting = null;

// The columns, as the PDF list's.
const browser = createColumnBrowser({
  el: list,
  chooses: (row) => row.dataset.leads === 'true',
  onCrumb: (key) => {
    const [kind] = key.split(':');
    if (kind === 'root') choose({});
    if (kind === 'site') choose({ site: chosen.site });
  },
});
const columns = new Map();
function column(key, title, fill, tools = []) {
  let c = columns.get(key);
  if (!c) {
    c = { el: el('section', 'column'), head: el('div', 'head'), title: el('h2'), tools: el('div', 'tools'), list: el('ul', 'list') };
    c.head.append(c.title);
    c.el.append(c.head, c.tools, c.list);
    columns.set(key, c);
  }
  c.title.textContent = title;
  c.el.setAttribute('aria-label', title);
  c.tools.replaceChildren(...tools);
  const at = c.list.scrollTop;
  c.list.replaceChildren();
  fill(c.list);
  c.list.scrollTop = at;
  return { key, el: c.el, list: c.list };
}
function row(listEl, { glyph, title, pill, meta, pressed = false, leads = true, act, menu, mono }) {
  const item = el('li', 'item'), r = el('button', 'row'), head = el('div', 'title');
  r.type = 'button';
  if (glyph) head.append(icon(glyph));
  head.append(el('span', '', title));
  if (pill) head.append(el('i', 'pill', pill));
  const m = el('div', 'meta');
  if (mono) m.append(el('span', 'mono', mono), meta ? ` · ${meta}` : ''); else m.textContent = meta ?? '';
  r.append(head, m);
  const arrow = icon(leads ? 'arrow' : 'open');
  arrow.classList.add('arrow');
  r.append(arrow);
  r.dataset.leads = leads;
  r.setAttribute('aria-pressed', pressed);
  r.addEventListener('click', act);
  if (menu) item.addEventListener('contextmenu', (e) => { e.preventDefault(); e.stopPropagation(); openMenu(e, menu); });
  item.append(r);
  listEl.append(item);
}
const words = (listEl, ...parts) => { const p = el('li', 'say'); p.append(...parts); listEl.append(p); return p; };
function toolButton(label, glyph, act, busy) {
  const b = el('button', 'tool-text');
  b.type = 'button';
  b.append(icon(glyph), busy ? `${label}…` : label);
  b.disabled = !!busy;
  b.addEventListener('click', act);
  return b;
}
const openCode = (c) => { location.href = `code.html?${new URLSearchParams({ name: c.name, doc: c.draft })}`; };
const deleteMenu = (c) => [['Delete…', () => ask(`Delete “${c.name}”?`, 'Any card showing it closes. This can’t be undone.', ['Delete', () => invoke('library_change', { what: { do: 'delete', id: c.id } }).catch((error) => ask(`${error}`))]), true]];

function drawList() {
  if (DOC) return;
  list.hidden = false;
  const all = repositories();
  const shown = [];
  // Where each came from: its site, its owner, it.
  const sites = [...new Set(all.map((r) => r.site))].sort((a, b) => (a === 'This Mac') - (b === 'This Mac') || siteName(a).localeCompare(siteName(b)));
  if (!sites.includes(chosen.site)) chosen = {};
  shown.push({ ...column('root:', 'Repositories', (l) => {
    if (!all.length) {
      words(l, 'Code cards are made by your AI, which explains a repository’s code in parts: a file’s, or what runs, in order, across files.');
      const say = words(l, 'In a thread in this tab, ask it to open a repository in card ', numbered(), ', from its web address or a folder on this Mac, and what you’d like to understand.');
      say.classList.add('lead');
      const eg = el('li', 'say');
      eg.append(copyable('Open ', blank('the repository’s address'), ' in card ', numberHere(), ', and show ', blank('what you’d like to understand, such as what runs when someone signs in'), '.'));
      l.append(eg);
      words(l, PRIVACY).classList.add('fine');
      return;
    }
    for (const site of sites) {
      const here = all.filter((r) => r.site === site);
      const owners = new Set(here.map((r) => r.owner)).size;
      row(l, { glyph: site === 'This Mac' ? 'mac' : 'site', title: siteName(site), meta: `${plural(owners, site === 'This Mac' ? 'folder' : 'owner')} · ${plural(here.length, 'repository', 'repositories')}`, pressed: chosen.site === site, act: () => choose({ site }) });
    }
    words(l, 'For another, ask your AI in a thread in this tab to open one in card ', numbered(), '.').classList.add('fine');
  }), stack: false });
  // (With none yet, what to do instead of a list: room to read it, no empty tools row above it, and
  // no scrollbar kept beside it.)
  columns.get('root:').el.classList.toggle('welcome', !all.length);
  if (chosen.site) {
    const here = all.filter((r) => r.site === chosen.site);
    const owners = [...new Set(here.map((r) => r.owner))].sort((a, b) => a.localeCompare(b));
    const mac = chosen.site === 'This Mac';
    shown.push({ ...column(`site:${chosen.site}`, siteName(chosen.site), (l) => {
      for (const owner of owners) row(l, { glyph: mac ? 'folder' : 'owner', title: owner || siteName(chosen.site), meta: plural(here.filter((r) => r.owner === owner).length, 'repository', 'repositories'), pressed: chosen.owner === owner, act: () => choose({ site: chosen.site, owner }) });
    }), stack: true });
    if (chosen.owner != null && owners.includes(chosen.owner)) {
      const theirs = here.filter((r) => r.owner === chosen.owner).sort((a, b) => a.name.localeCompare(b.name));
      shown.push({ ...column(`owner:${chosen.site}/${chosen.owner}`, chosen.owner.split('/').pop() || siteName(chosen.site), (l) => {
        for (const r of theirs) {
          const m = r.main;
          const state = m.state === 'downloading' ? 'Downloading…' : m.state === 'failed' ? `Couldn’t be downloaded: ${m.problem ?? 'git failed'}` : r.cards.length ? plural(r.cards.length, 'code card') : `Downloaded ${day(m.at)}`;
          row(l, { glyph: 'repo', title: r.name, pill: m.state === 'cleared' ? 'Cleared' : '', meta: m.state === 'cleared' && r.cards.length ? `Cleared · ${plural(r.cards.length, 'code card')}` : state, pressed: chosen.repo === r.key, act: () => choose({ site: chosen.site, owner: chosen.owner, repo: r.key }) });
        }
      }), stack: true });
      const one = theirs.find((r) => r.key === chosen.repo);
      if (one) repoColumns(one, shown);
    }
  }
  // (Every other column tinted, the stacked ones as one.)
  let n = 0;
  for (const c of shown) { if (!c.stack) n++; c.tint = n % 2 === 0; }
  for (const key of columns.keys()) if (!shown.some((c) => c.key === key)) columns.delete(key);
  browser.show(shown.map(({ list: _, ...c }) => c));
  tellChosen();
}

// A repository's branches, a branch's commits, and the code cards at a commit.
function repoColumns(one, shown) {
  const m = one.main;
  const cardsAt = (commit) => one.cards.filter((c) => c.commit === commit);
  if (m.state === 'ready') {
    readBranches(m);
    const got = branches.get(m.id);
    const latest = [toolButton('Get Latest', 'latest', () => getLatest(m), getting === m.id), el('span', 'when', `As of ${ago(m.fetched ?? m.at)}`)];
    shown.push({ ...column(`repo:${one.key}`, one.name, (l) => {
      if (!got) return;
      if (got.problem) return words(l, `Its branches can’t be read: ${got.problem}`);
      for (const b of got) row(l, { glyph: 'branch', title: b.name, meta: `${b.default ? 'Default · ' : ''}${ago(b.at)}`, pressed: chosen.branch === b.name, act: () => choose({ ...pick(), branch: b.name }) });
    }, latest), stack: false });
    const branch = got && !got.problem && got.find((b) => b.name === chosen.branch);
    if (!branch) return;
    const key = `${m.id}\u0000${branch.name}`;
    if (!commits.has(key)) readCommits(m, branch.name);
    const these = commits.get(key) ?? { all: [], more: true };
    const c = column(`branch:${one.key}/${branch.name}`, branch.name, (l) => {
      these.all.forEach((x, i) => {
        const n = cardsAt(x.commit).length;
        row(l, { title: x.subject || short(x.commit), mono: short(x.commit), meta: ago(x.at), pill: n ? plural(n, 'card') : i === 0 ? 'Newest' : '', pressed: chosen.commit === x.commit, act: () => choose({ ...pick(), branch: branch.name, commit: x.commit }) });
      });
      if (these.problem) words(l, `Its commits can’t be read: ${these.problem}`);
      else if (these.more) l.append(el('li', 'loading', 'Older commits…'));
    }, [el('span', 'when', 'Newest first')]);
    // (Scrolled to its end: the next commits.)
    if (!c.list.dataset.watched) {
      c.list.dataset.watched = 'true';
      c.list.addEventListener('scroll', () => { const k = c.list.dataset.key; const [id, b] = k.split('\u0000'); const r = repos.find((x) => x.id === id); if (r && c.list.scrollTop + c.list.clientHeight > c.list.scrollHeight - 120) readCommits(r, b); }, { passive: true });
    }
    c.list.dataset.key = key;
    shown.push({ ...c, stack: false });
    // (A short list's end in sight already.)
    requestAnimationFrame(() => { if (these.more && !these.reading && c.list.scrollHeight <= c.list.clientHeight + 120 && these.all.length) readCommits(m, branch.name); });
    if (chosen.commit) shown.push({ ...commitColumn(one, chosen.commit, true), stack: false });
    return;
  }
  if (m.state === 'cleared') {
    // Only what's kept of it: the commits its code cards are of, and Download Again.
    shown.push({ ...column(`repo:${one.key}`, one.name, (l) => {
      row(l, { glyph: 'branch', title: m.branch || 'Its commits', meta: 'All that’s known while it’s cleared', pressed: true, act: () => {} });
    }), stack: false });
    const known = [...new Map(one.cards.map((c) => [c.commit, c])).values()].sort((a, b) => (b.when ?? 0) - (a.when ?? 0));
    shown.push({ ...column(`cleared:${one.key}`, m.branch || 'Commits', (l) => {
      const say = el('li', 'note');
      const again = el('button', 'small go', m.problem ? 'Try Again' : 'Download Again');
      again.type = 'button';
      again.addEventListener('click', async () => { try { await invoke('repo_again', { id: m.id }); } catch (error) { ask('It couldn’t be downloaded again', `${error}`); } });
      say.append(el('p', '', m.problem ? `Its code isn’t on this Mac: ${m.problem}.` : 'Its code was cleared from this Mac to save space, as no card that’s kept needed it. These are the commits with code cards.'), again);
      l.append(say);
      for (const c of known) row(l, { title: c.subject || short(c.commit), mono: short(c.commit), meta: c.when ? ago(c.when) : '', pill: plural(cardsAt(c.commit).length, 'card'), pressed: chosen.commit === c.commit, act: () => choose({ ...pick(), commit: c.commit }) });
    }), stack: false });
    if (chosen.commit && known.some((c) => c.commit === chosen.commit)) shown.push({ ...commitColumn(one, chosen.commit, false), stack: false });
    return;
  }
  shown.push({ ...column(`repo:${one.key}`, one.name, (l) => {
    words(l, m.state === 'downloading' ? `Downloading it from ${m.from}…` : `It couldn’t be downloaded from ${m.from}: ${m.problem ?? 'git failed'}.`);
  }), stack: false });
}
const pick = () => ({ site: chosen.site, owner: chosen.owner, repo: chosen.repo });
// The code cards at a commit, the ones made before to look at again, and how to ask for another
// (only of a repository on this Mac): behind New Code Card at the column's top, open of itself while
// there are none yet (the user's choice, 2026-12-27: the list is what was made, kept).
const asking = new Set(); // the commits whose New Code Card is open, or shut when there are none yet
function commitColumn(one, commit, readable) {
  const key = `${one.key}/${commit}`, made = one.cards.filter((x) => x.commit === commit).sort((a, b) => b.added - a.added);
  const open = readable && (made.length ? asking.has(key) : !asking.has(key));
  const tools = readable ? [toolButton(open ? 'Hide' : 'New Code Card', open ? 'down' : 'plus', () => { if (asking.has(key)) asking.delete(key); else asking.add(key); drawList(); })] : [];
  return column(`commit:${key}`, `At ${short(commit)}`, (l) => {
    if (open) l.append(asked(commit, made.length > 0));
    for (const c of made) row(l, { glyph: 'code', title: c.name, meta: c.about ? c.about[0].toUpperCase() + c.about.slice(1) : `Made ${day(c.added)}`, leads: false, act: () => openCode(c), menu: deleteMenu(c) });
    if (!made.length && !open) words(l, 'Nothing’s been made at this commit yet.');
  }, tools);
}
function asked(commit, another) {
  const box = el('li', 'another');
  const say = el('p');
  say.append('Ask your AI in a thread in this tab, and it fills this card, ', numbered(), `, at ${short(commit)}:`);
  box.append(el('b', '', another ? 'Another of this commit' : 'A code card of this commit'), say, copyable('In card ', numberHere(), ', show ', blank('what you’d like to understand, such as a file’s parts, or what runs when something happens'), '.'), el('p', 'fine', PRIVACY));
  return box;
}

// Opened in this card by the AI, or reopened at a commit: its repository, branch and commit chosen.
function openedHere() {
  const r = repos.find((x) => x.id === REPO);
  if (!r) return;
  chosen = { site: r.site, owner: r.owner, repo: placeKey(r), branch: r.branch || null, commit: COMMIT || (r.state === 'ready' ? r.commit : null) || null };
  keep(CHOSEN, chosen);
}

let menu = null;
function closeMenu() { menu?.remove(); menu = null; }
function openMenu(event, items) {
  closeMenu();
  menu = el('div', 'menu');
  for (const it of items) {
    const b = el('button', it[2] ? 'danger' : '', it[0]);
    b.addEventListener('click', () => { closeMenu(); it[1](); });
    menu.append(b);
  }
  document.body.append(menu);
  menu.style.left = `${Math.max(8, Math.min(event.clientX, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(event.clientY, innerHeight - menu.offsetHeight - 8))}px`;
}
addEventListener('pointerdown', (e) => { if (menu && !menu.contains(e.target)) closeMenu(); }, true);
addEventListener('keydown', (e) => { if (menu && e.key === 'Escape') closeMenu(); });

if (DOC) openCard();
else {
  [repos, cards] = await Promise.all([invoke('repos').catch(() => []), invoke('code_cards').catch(() => [])]);
  if (REPO) openedHere();
  drawList();
  tellState();
}

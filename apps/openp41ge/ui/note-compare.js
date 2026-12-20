// A Markdown draft preview compared with the draft it was written from, as one page: what's new marked
// green where it is, and what's gone, in red and struck through, where it was (the user's go-ahead,
// 2026-12-20, where a PDF's are side by side: Markdown has no pages to keep level). Two drawn pages
// (written.js) are gone through together, block by block, then word by word in those that changed, so
// formatting and where a link goes count too, though neither changes a word.
import { createSteps } from './compare-steps.js';
import { diffLists } from './word-diff.js';

const node = (tag, className) => Object.assign(document.createElement(tag), className && { className });
const ALIKE = 0.4; // share of words two blocks have in common to be one, changed
const MOST_PAIRS = 20000;
const kids = (it) => [...it.childNodes].filter((n) => n.nodeType === 1);
const isLeaf = (it) => /^(P|H[1-6]|TH|TD|PRE|HR)$/.test(it.tagName) || it.className === 'words';
const space = (text, exact) => (exact ? text : text.replace(/\s+/g, ' '));
// What an element is, apart from what's in it.
const kind = (it) => `${it.tagName}${it.className ? `.${it.className}` : ''}${it.dataset?.to ? `>${it.dataset.to}` : ''}${it.tagName === 'INPUT' ? it.checked : ''}${it.tagName === 'OL' ? it.start : ''}`;
// And with it: the same for two that look the same.
function whole(it, exact = false) {
  if (it.nodeType === 3) return space(it.data, exact);
  return `<${kind(it)}|${[...it.childNodes].map((n) => whole(n, exact || it.tagName === 'PRE')).join('')}>`;
}
// (Text by text, as two cells' words would otherwise run into one.)
const textsIn = (it) => (it.nodeType === 3 ? [it.data] : [...it.childNodes].flatMap(textsIn));
const wordsIn = (it) => (textsIn(it).join(' ').toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []);
function alike(a, b) {
  if (a.tagName !== b.tagName) return 0;
  if (a.tagName === 'INPUT') return 1;
  // (A row that begins the same is the same one, however little else is: often all it has is numbers.)
  if (a.tagName === 'TR' && a.childNodes.length === b.childNodes.length && a.childNodes[0].textContent.trim() && whole(a.childNodes[0]) === whole(b.childNodes[0])) return 1;
  const left = new Map(), all = wordsIn(a), others = wordsIn(b);
  for (const w of all) left.set(w, (left.get(w) ?? 0) + 1);
  let same = 0;
  for (const w of others) if (left.get(w)) { left.set(w, left.get(w) - 1); same += 1; }
  return all.length + others.length ? (2 * same) / (all.length + others.length) : 1;
}
// Which of some blocks gone are which of some new, changed: in order, [[gone, new]], either alone if it's only that.
function pair(gone, fresh) {
  const n = gone.length, m = fresh.length, out = [];
  if (!n || !m || n * m > MOST_PAIRS) return [...gone.map((x) => [x, null]), ...fresh.map((y) => [null, y])];
  const score = gone.map((x) => fresh.map((y) => { const s = alike(x, y); return s >= ALIKE ? s : 0; }));
  const best = Array.from({ length: n + 1 }, () => new Float64Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) best[i][j] = Math.max(best[i + 1][j], best[i][j + 1], score[i][j] ? score[i][j] + best[i + 1][j + 1] : 0);
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (score[i][j] && best[i][j] === score[i][j] + best[i + 1][j + 1]) out.push([gone[i++], fresh[j++]]);
    else if (best[i][j] === best[i + 1][j]) out.push([gone[i++], null]);
    else out.push([null, fresh[j++]]);
  }
  while (i < n) out.push([gone[i++], null]);
  while (j < m) out.push([null, fresh[j++]]);
  return out;
}

// What's changed between two drawn pages, marked in the second, the first's words moved into it where
// they're gone. Gives each change's marks.
export function markChanges(before, after) {
  const changes = [];
  const mark = (it, how) => { it.className = `${it.className ? `${it.className} ` : ''}change ${how}`; return it; };
  function merge(a, b) {
    const old = kids(a), now = kids(b), was = changes.length;
    for (const { aStart, aEnd, bStart, bEnd } of diffLists(old.map((x) => whole(x)), now.map((x) => whole(x)))) {
      const pairs = pair(old.slice(aStart, aEnd), now.slice(bStart, bEnd));
      let run = [];
      const flush = () => { if (run.length) changes.push(run); run = []; };
      pairs.forEach(([x, y], i) => {
        if (x && y) { flush(); if (blend(x, y)) return; }
        if (x) { b.insertBefore(x, y ?? pairs.slice(i + 1).find((p) => p[1])?.[1] ?? now[bEnd] ?? null); run.push(mark(x, 'removed')); }
        if (y) run.push(mark(y, 'added'));
      });
      flush();
    }
    return changes.length > was;
  }
  // One changed into the other: false if there's no showing it within, so it's one gone and one new.
  function blend(x, y) {
    if (x.tagName === 'INPUT') { y.title = y.checked ? 'Ticked' : 'No longer ticked'; changes.push([mark(y, 'added')]); return true; }
    if (isLeaf(x)) return words(x, y);
    if (x.tagName === 'TABLE' && kids(x)[0]?.childNodes.length !== kids(y)[0]?.childNodes.length) return false;
    if (x.tagName !== 'TR') return merge(x, y);
    // (A row's cells are each in their column, whatever they say.)
    const was = changes.length, [old, now] = [kids(x), kids(y)];
    if (old.length !== now.length) return false;
    old.forEach((cell, i) => { if (whole(cell) !== whole(now[i])) words(cell, now[i]); });
    return changes.length > was;
  }
  function words(x, y) {
    const exact = y.tagName === 'PRE';
    const tokens = (leaf) => {
      const out = [];
      const walk = (it, chain, how) => {
        for (const n of it.childNodes) {
          if (n.nodeType === 3) for (const [data] of n.data.matchAll(/\s+|[\p{L}\p{N}]+|[^\s\p{L}\p{N}]/gu)) out.push({ data, chain, key: `${how}|${space(data, exact)}`, blank: !data.trim() });
          else if (n.childNodes.length) walk(n, [...chain, n], `${how}/${kind(n)}`);
          else out.push({ data: null, it: n, chain, key: `${how}<${kind(n)}>`, blank: true });
        }
      };
      walk(leaf, [], '');
      return out;
    };
    const a = tokens(x), b = tokens(y);
    // (Changes a word apart are one, which reads better than one word kept between them.)
    const edits = [];
    for (const e of diffLists(a.map((t) => t.key), b.map((t) => t.key))) {
      const last = edits.at(-1);
      if (last && a.slice(last.aEnd, e.aStart).filter((t) => !t.blank).length < 2) Object.assign(last, { aEnd: e.aEnd, bEnd: e.bEnd }); else edits.push({ ...e });
    }
    if (!edits.length) return false;
    y.replaceChildren();
    let last = null;
    const put = (t, into) => {
      if (last?.into !== into || last.chain !== t.chain) {
        let at = into;
        for (const c of t.chain) { const one = node(c.tagName.toLowerCase(), c.className); if (c.dataset?.to) { one.dataset.to = c.dataset.to; one.title = c.title; } at.append(one); at = one; }
        last = { into, chain: t.chain, at };
      }
      last.at.append(t.it ?? t.data);
    };
    let at = 0;
    for (const e of edits) {
      for (const t of b.slice(at, e.bStart)) put(t, y);
      at = e.bEnd;
      const marks = [['del', 'removed', a.slice(e.aStart, e.aEnd)], ['ins', 'added', b.slice(e.bStart, e.bEnd)]].filter(([, , all]) => all.length).map(([tag, how, all]) => {
        const one = mark(node(tag), how);
        y.append(one);
        for (const t of all) put(t, one);
        return one;
      });
      changes.push(marks);
    }
    for (const t of b.slice(at)) put(t, y);
    return true;
  }
  merge(before, after);
  return changes;
}

// `el`: where it's shown, and `track` the marks over its scrollbar; `read(id)` gives a draft, drawn.
export function createNoteCompare({ el, track, read }) {
  const steps = createSteps({ el, track });
  let ticket = 0; // closing or opening again stops what's under way
  new ResizeObserver(() => steps.draw()).observe(el);
  function close() {
    ticket++;
    steps.clear();
    el.replaceChildren();
  }
  // `before` and `after`: { id, name }.
  async function show(before, after) {
    close();
    const mine = ticket, paper = node('div', 'paper'), head = steps.begin(before.name, after.name);
    el.replaceChildren(paper, head);
    el.scrollTop = 0;
    try {
      const [was, now] = await Promise.all([before.id, after.id].map(read));
      if (mine !== ticket) return;
      const old = node('div');
      old.append(was);
      paper.append(now);
      steps.found(markChanges(old, paper), 'No changes');
    } catch (error) {
      if (mine === ticket) steps.failed();
      console.log(`not compared: ${error?.message ?? error}`);
    }
  }
  return { show, close, draw: steps.draw };
}

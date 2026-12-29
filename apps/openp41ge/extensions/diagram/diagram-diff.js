// Two drafts of a diagram compared, item by item (src/diagram.rs keeps every item's id for good), for
// diagram-draw.js to mark where each sits: added, removed or changed, never drawn twice (the user's
// choices, 2026-12-22, from the wireframes). Each marked item has its own switch, Before or After,
// and Changed too where its words were edited rather than replaced, or a quadrant's point moved.
import { diffLists } from '/_app/1/word-diff.js';

// Each kind's lists, and the fields that are words.
export const LISTS = {
  flow: ['nodes', 'links'],
  sequence: ['participants', 'messages', 'activations'],
  mindmap: ['branches', 'points'],
  timeline: ['events'],
  tree: ['nodes'],
  quadrant: ['points'],
};
const WORDS = ['label', 'description', 'when', 'role', 'center', 'subject', 'x_axis', 'y_axis', 'top_left', 'top_right', 'bottom_left', 'bottom_right'];
// The diagram's own fields, compared as one item, `@`.
export const TOP = { mindmap: ['center'], tree: ['subject'], quadrant: ['x_axis', 'y_axis', 'top_left', 'top_right', 'bottom_left', 'bottom_right', 'focus'] };
export const OWN = '@';

const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
const fieldsOf = (item) => Object.keys(item ?? {}).filter((k) => k !== 'id');

// The order of both lists in one: the new one's, with each item that's gone put back after the one
// it followed.
export function mergeOrder(before, after) {
  const now = new Set(after), out = [...after];
  let at = -1; // (where the last of before's still there is, in out)
  for (const id of before) {
    if (now.has(id)) { at = out.indexOf(id); continue; }
    out.splice(at + 1, 0, id);
    at += 1;
  }
  return out;
}

const tokens = (s) => `${s ?? ''}`.match(/\s+|[^\s]+/g) ?? [];
// A text's words as they changed: [{ text, kind: same | removed | added }], spaces kept with them.
export function wordSegments(before, after) {
  const a = tokens(before), b = tokens(after), out = [];
  const push = (text, kind) => { if (!text) return; const last = out.at(-1); if (last?.kind === kind) last.text += text; else out.push({ text, kind }); };
  let i = 0, j = 0;
  for (const e of diffLists(a, b)) {
    while (j < e.bStart) { push(b[j], 'same'); i++; j++; }
    push(a.slice(e.aStart, e.aEnd).join(''), 'removed');
    push(b.slice(e.bStart, e.bEnd).join(''), 'added');
    i = e.aEnd;
    j = e.bEnd;
  }
  while (j < b.length) push(b[j++], 'same');
  // (A space alone between two changes is kept as it is, not marked.)
  return out.map((s) => (s.kind !== 'same' && !s.text.trim() ? { ...s, kind: 'same' } : s));
}
// Edited, not replaced: at least a third of its words are still there (the user's ask, 2026-12-22:
// Changed only where it makes sense).
export function edited(before, after) {
  const a = tokens(before).filter((t) => t.trim()), b = tokens(after).filter((t) => t.trim());
  if (!a.length || !b.length) return false;
  let kept = b.length;
  for (const e of diffLists(a, b)) kept -= e.bEnd - e.bStart;
  return kept / Math.max(a.length, b.length) >= 1 / 3;
}

// What's changed: `order`, each list's ids in one order, and `marks`, by id: { sign: + | − | ~,
// list, before, after, changed (whether Changed is offered), fields (those whose words changed) }.
export function compareDiagrams(was, now) {
  const kind = now.kind, marks = new Map(), order = {};
  if (was.kind !== kind) throw new Error('they’re different kinds of diagram');
  for (const list of LISTS[kind] ?? []) {
    const before = new Map((was[list] ?? []).map((x) => [x.id, x])), after = new Map((now[list] ?? []).map((x) => [x.id, x]));
    order[list] = mergeOrder([...before.keys()], [...after.keys()]);
    for (const id of order[list]) {
      const a = before.get(id), b = after.get(id);
      if (!a) marks.set(id, { sign: '+', list, after: b });
      else if (!b) marks.set(id, { sign: '−', list, before: a });
      else {
        const keys = [...new Set([...fieldsOf(a), ...fieldsOf(b)])].filter((k) => !same(a[k], b[k]));
        if (keys.length) marks.set(id, { sign: '~', list, before: a, after: b, ...why(kind, keys, a, b) });
      }
    }
  }
  const top = (TOP[kind] ?? []).filter((k) => !same(was[k], now[k]));
  if (top.length) marks.set(OWN, { sign: '~', list: null, before: was, after: now, ...why(kind, top, was, now) });
  return { order, marks };
}
function why(kind, keys, a, b) {
  const words = keys.filter((k) => WORDS.includes(k));
  const moved = kind === 'quadrant' && keys.some((k) => k === 'x' || k === 'y');
  // (Changed: only its words, each edited, or a point moved; any other change shows Before and After.)
  const changed = moved ? keys.every((k) => k === 'x' || k === 'y' || (WORDS.includes(k) && edited(a[k], b[k]))) : words.length === keys.length && words.every((k) => !a[k] || !b[k] || edited(a[k], b[k])) && words.some((k) => a[k] && b[k]);
  return { changed, moved, fields: words };
}

// The views a marked item can be shown in.
export const viewsOf = (mark) => (mark.changed ? ['before', 'changed', 'after'] : ['before', 'after']);

// The diagram extension's AI tools and its data's checks (plans/2026-12-29-extension-format.md):
// plain functions, data in and out, run by the app in a view of their own with nothing to reach.
// Moved from the app's src/diagram.rs (2026-12-29), as it was.
//
// A diagram is { kind, <its own fields>, <its lists> }, each list's items with ids kept for good, so
// two drafts are compared item by item. Nothing about where things go is kept: the card lays each
// kind out itself. Six kinds (the user's choices, 2026-12-22, from the wireframes): flow, sequence,
// mind map, timeline, tree and quadrant. It's read, not drawn by hand: changing it is the AI's, which
// writes its next draft. `change` makes its changes, all or none.

/** The most items a diagram holds, all its lists together. */
const MOST_ITEMS = 2000;
/** The most a diagram's kept as, in characters. */
const MOST = 2 << 20;

// What a field holds: words (needed or not, at most so many characters), one of a few (the first if
// it's left out), another item's id (in a list, needed or not), yes or no, or from 0 to 1.
const text = (need, most) => ({ t: 'text', need, most });
const pick = (...options) => ({ t: 'pick', options });
const ref = (to, need) => ({ t: 'ref', to, need });
const FLAG = { t: 'flag' }, SHARE = { t: 'share' };
const LABEL = text(true, 300), ABOUT = text(false, 1000);

const KINDS = [
  { name: 'flow', top: [], lists: [
    { name: 'nodes', prefix: 'n', fields: [['label', LABEL], ['description', ABOUT], ['shape', pick('step', 'decision', 'start', 'end')]] },
    { name: 'links', prefix: 'l', fields: [['from', ref('nodes', true)], ['to', ref('nodes', true)], ['label', text(false, 120)]] },
  ] },
  { name: 'sequence', top: [], lists: [
    { name: 'participants', prefix: 'p', fields: [['label', LABEL], ['role', text(false, 40)], ['shape', pick('system', 'person')]] },
    { name: 'messages', prefix: 'm', fields: [['from', ref('participants', true)], ['to', ref('participants', true)], ['label', LABEL], ['reply', FLAG]] },
    { name: 'activations', prefix: 'a', fields: [['participant', ref('participants', true)], ['from', ref('messages', true)], ['to', ref('messages', true)]] },
  ] },
  { name: 'mindmap', top: [['center', LABEL]], lists: [
    { name: 'branches', prefix: 'b', fields: [['label', LABEL]] },
    { name: 'points', prefix: 't', fields: [['branch', ref('branches', true)], ['label', LABEL]] },
  ] },
  { name: 'timeline', top: [], lists: [
    { name: 'events', prefix: 'e', fields: [['when', text(true, 60)], ['label', LABEL], ['description', ABOUT]] },
  ] },
  { name: 'tree', top: [['subject', LABEL]], lists: [
    { name: 'nodes', prefix: 'n', fields: [['parent', ref('nodes', false)], ['label', LABEL]] },
  ] },
  { name: 'quadrant', top: [['x_axis', text(true, 120)], ['y_axis', text(true, 120)], ['top_left', text(false, 60)], ['top_right', text(false, 60)],
    ['bottom_left', text(false, 60)], ['bottom_right', text(false, 60)], ['focus', pick('', 'top_left', 'top_right', 'bottom_left', 'bottom_right')]], lists: [
    { name: 'points', prefix: 'q', fields: [['label', LABEL], ['x', SHARE], ['y', SHARE]] },
  ] },
];
export const KIND_NAMES = KINDS.map((k) => k.name);

const json = (v) => JSON.stringify(v);
const isObject = (v) => v != null && typeof v === 'object' && !Array.isArray(v);
const copy = (v) => structuredClone(v);
function kindOf(d) {
  const name = typeof d?.kind === 'string' ? d.kind : '';
  const k = KINDS.find((x) => x.name === name);
  if (!k) throw new Error(`${json(name)} isn’t a kind of diagram: they’re ${KIND_NAMES.join(', ')}`);
  return k;
}
const list = (d, what) => (Array.isArray(d?.[what]) ? d[what] : []);
const plainId = (id) => typeof id === 'string' && id.length > 0 && id.length <= 40 && /^[A-Za-z0-9_-]+$/.test(id);

function empty(kind) {
  const k = kindOf({ kind });
  const d = { kind };
  for (const l of k.lists) d[l.name] = [];
  return d;
}

/** The next id of a list, after every one there's been: n1, n2… (`last` keeps the highest of each,
 * so an id that's gone is never given again). */
function nextId(d, prefix) {
  let most = Number.isInteger(d.last?.[prefix]) ? d.last[prefix] : 0;
  for (const l of kindOf(d).lists.filter((l) => l.prefix === prefix)) {
    for (const x of list(d, l.name)) {
      const n = typeof x.id === 'string' && x.id.startsWith(prefix) ? x.id.slice(prefix.length) : '';
      if (/^\d+$/.test(n)) most = Math.max(most, Number(n));
    }
  }
  return `${prefix}${most + 1}`;
}
function rememberId(d, prefix, id) {
  const n = id.startsWith(prefix) ? id.slice(prefix.length) : '';
  if (!/^\d+$/.test(n)) return;
  if (!isObject(d.last)) d.last = {};
  if ((d.last[prefix] ?? 0) < Number(n)) d.last[prefix] = Number(n);
}
/** Where an item is: its list, and its place in it. */
function find(d, id) {
  for (const l of kindOf(d).lists) {
    const i = list(d, l.name).findIndex((x) => x.id === id);
    if (i >= 0) return [l.name, i];
  }
  return null;
}
function spec(k, name) {
  const l = k.lists.find((x) => x.name === name);
  if (!l) throw new Error(`a ${k.name} diagram has no list ${json(name)}: its lists are ${k.lists.map((x) => x.name).join(', ')}`);
  return l;
}
/** A field's value, cleaned, or why it can't be; null takes an optional one out. */
function valueOf(key, f, v) {
  switch (f.t) {
    case 'text': {
      if (v == null) { if (f.need) throw new Error(`${key} is needed`); return null; }
      if (typeof v === 'number') return String(v);
      if (typeof v !== 'string') throw new Error(`${key} should be words`);
      const s = v.split(/\s+/).filter(Boolean).join(' ');
      if (!s) { if (f.need) throw new Error(`${key} is needed`); return null; }
      if ([...s].length > f.most) throw new Error(`${key} is ${f.most} characters at most`);
      return s;
    }
    case 'pick':
      if (v == null) return null;
      if (typeof v === 'string' && f.options.includes(v)) return !v || v === f.options[0] ? null : v;
      throw new Error(`${key} is one of ${f.options.filter(Boolean).join(', ')}`);
    case 'ref': {
      const s = typeof v === 'string' ? v.trim() : '';
      if (s) return s;
      if (v == null || v === '') { if (f.need) throw new Error(`${key} is needed: an item’s id`); return null; }
      throw new Error(`${key} should be an item’s id`);
    }
    case 'flag':
      if (v == null || v === false) return null;
      if (v === true) return true;
      throw new Error(`${key} should be true or false`);
    case 'share':
      if (typeof v === 'number' && v >= 0 && v <= 1) return Math.round(v * 1000) / 1000;
      throw new Error(`${key} should be a number from 0 to 1`);
  }
  return null;
}
/** Fields set on an item (or the diagram's own), checked; others it doesn't have are refused. */
function setFields(on, fields, given, what) {
  for (const [key, v] of Object.entries(given)) {
    if (key === 'id') continue;
    const f = fields.find(([k]) => k === key)?.[1];
    if (!f) throw new Error(`${what} has no ${json(key)}: ${fields.length ? `it has ${fields.map(([k]) => k).join(', ')}` : 'nothing to set'}`);
    const value = valueOf(key, f, v);
    if (value == null) delete on[key]; else on[key] = value;
  }
}
/** Where in a list something goes: after an item, before one, or at the end. */
function placeIn(d, name, c) {
  const items = list(d, name);
  const at = (key) => {
    const id = typeof c[key] === 'string' && c[key] ? c[key] : null;
    if (!id) return null;
    const i = items.findIndex((x) => x.id === id);
    if (i < 0) throw new Error(`${key}: there’s no ${id} in ${name}`);
    return i;
  };
  const after = at('after'), before = at('before');
  return after != null ? after + 1 : before != null ? before : items.length;
}
/** Takes out an item, and what can't be without it: a flow's links to a node, a sequence's messages
 * to a participant and the bars they begin or end, a mind map's points of a branch, a tree's points
 * under one. */
function remove(d, id) {
  const where = find(d, id);
  if (!where) return;
  const [name, i] = where;
  d[name].splice(i, 1);
  const gone = [];
  for (const l of kindOf(d).lists) {
    for (const x of list(d, l.name)) if (l.fields.some(([key, f]) => f.t === 'ref' && f.to === name && x[key] === id)) gone.push(x.id);
  }
  for (const g of gone) remove(d, g);
}

/** Everything that must hold of a whole diagram: what's needed is there, ids are unique and what
 * refers to another item finds it. Throws why it doesn't. The app calls it on every draft. */
export function check(d) {
  const k = kindOf(d);
  const seen = new Set();
  let count = 0;
  for (const [key, f] of k.top) valueOf(key, f, d[key]);
  for (const l of k.lists) {
    for (const x of list(d, l.name)) {
      count += 1;
      const id = typeof x?.id === 'string' ? x.id : '';
      if (!plainId(id)) throw new Error(`an item of ${l.name} has no id`);
      if (seen.has(id)) throw new Error(`${id} is the id of two items`);
      seen.add(id);
      for (const [key, f] of l.fields) {
        try { valueOf(key, f, x[key]); } catch (e) { throw new Error(`${id}: ${e.message}`); }
        if (f.t === 'ref' && typeof x[key] === 'string' && !list(d, f.to).some((y) => y.id === x[key])) throw new Error(`${id}: ${key} ${x[key]} isn’t one of the ${f.to}`);
      }
    }
  }
  if (count > MOST_ITEMS) throw new Error(`a diagram holds ${MOST_ITEMS} things at most`);
  if (k.name === 'tree') {
    // (A point never under itself.)
    const nodes = list(d, 'nodes');
    for (const n of nodes) {
      let at = n;
      for (let i = 0; i <= nodes.length; i++) {
        const p = typeof at?.parent === 'string' ? at.parent : null;
        if (!p) break;
        if (p === n.id) throw new Error(`${n.id} would be under itself`);
        at = nodes.find((x) => x.id === p) ?? null;
      }
    }
  }
  if (k.name === 'sequence') {
    const messages = list(d, 'messages');
    const at = (id) => messages.findIndex((m) => m.id === id);
    for (const a of list(d, 'activations')) if (at(a.from) > at(a.to)) throw new Error(`${a.id}: its from message comes after its to`);
  }
  if (JSON.stringify(d, null, 2).length > MOST) throw new Error('that’s too big to keep');
  return true;
}
/** An item added to a list: its id the one given, if it's new, so later changes and items can refer
 * to it, or the next. */
function add(d, l, item, at) {
  if (!isObject(item)) throw new Error('an item should be an object of its fields');
  const given = typeof item.id === 'string' ? item.id.trim() : '';
  if (given && !plainId(given)) throw new Error(`${json(given)} isn’t an id: letters, numbers, - and _`);
  if (given && find(d, given)) throw new Error(`there’s already an item ${given}`);
  const id = given || nextId(d, l.prefix);
  const made = { id };
  setFields(made, l.fields, item, `an item of ${l.name}`);
  rememberId(d, l.prefix, id);
  if (!Array.isArray(d[l.name])) d[l.name] = [];
  d[l.name].splice(at, 0, made);
  return id;
}

/** A diagram made whole, as the AI gives it: its kind, its own fields and its lists, items with or
 * without ids. Gives it, or throws why it can't be. */
export function make(given) {
  const k = kindOf(given);
  const d = empty(k.name);
  const top = Object.fromEntries(Object.entries(given).filter(([key]) => key !== 'kind' && !k.lists.some((l) => l.name === key)));
  setFields(d, k.top, top, `a ${k.name} diagram`);
  for (const l of k.lists) {
    for (const item of list(given, l.name)) {
      try { add(d, l, item, list(d, l.name).length); } catch (e) { throw new Error(`${l.name}: ${e.message}`); }
    }
  }
  check(d);
  return d;
}

/** Changes made, in order, all or none: { do: add, list, item, after or before }, { do: set, id (none
 * for the diagram's own fields), fields }, { do: remove, id }, { do: move, id, after or before }.
 * Gives { data: it changed, added: the ids of what was added }. */
export function change(was, changes) {
  if (!Array.isArray(changes) || !changes.length) throw new Error('“changes” should say what to change');
  const k = kindOf(was);
  const d = copy(was);
  const added = [];
  changes.forEach((c, n) => {
    try {
      const id = typeof c?.id === 'string' && c.id.trim() ? c.id.trim() : null;
      const itemAt = () => { if (!id) throw new Error('id is needed'); const w = find(d, id); if (!w) throw new Error(`there’s no ${id}`); return w; };
      switch (c?.do) {
        case 'add': {
          const l = spec(k, typeof c.list === 'string' ? c.list : '');
          added.push(add(d, l, c.item, placeIn(d, l.name, c)));
          break;
        }
        case 'set': {
          if (!isObject(c.fields)) throw new Error('fields should be an object of what to set');
          if (!id) { setFields(d, k.top, c.fields, `a ${k.name} diagram`); break; }
          const [name, i] = itemAt();
          const item = copy(d[name][i]);
          setFields(item, spec(k, name).fields, c.fields, id);
          d[name][i] = item;
          break;
        }
        case 'remove': itemAt(); remove(d, id); break;
        case 'move': {
          const [name, i] = itemAt();
          if (c.after === c.id || c.before === c.id) throw new Error('an item can’t go beside itself');
          const [item] = d[name].splice(i, 1);
          d[name].splice(placeIn(d, name, c), 0, item);
          break;
        }
        default: throw new Error(`${json(c?.do ?? null)} isn’t a change: they’re add, set, remove and move`);
      }
    } catch (e) {
      throw new Error(`change ${n + 1} (${typeof c?.do === 'string' ? c.do : '?'}): ${e.message}. Nothing was changed`);
    }
  });
  try { check(d); } catch (e) { throw new Error(`${e.message}. Nothing was changed`); }
  return { data: d, added };
}

/** What a kind's fields and lists are, for the AI. */
function fieldsOf(k) {
  const field = ([key, f]) => f.t === 'text' ? (f.need ? key : `${key}?`)
    : f.t === 'pick' ? `${key}? (${f.options.filter(Boolean).join(' | ')})`
    : f.t === 'ref' ? `${key}${f.need ? '' : '?'} (an id of ${f.to})`
    : f.t === 'flag' ? `${key}? (true or false)` : `${key} (0 to 1)`;
  const own = k.top.length ? `Its own fields: ${k.top.map(field).join(', ')}. ` : '';
  return `${own}Its lists, each item with an id: ${k.lists.map((l) => `${l.name} { ${l.fields.map(field).join(', ')} }`).join('; ')}.`;
}
/** A diagram as the AI reads it: what each of its kind's fields are, then it, as JSON. */
export function read(d) {
  let k;
  try { k = kindOf(d); } catch { return 'It isn’t a diagram.'; }
  const { last, ...shown } = d;
  return `A ${k.name} diagram. ${fieldsOf(k)}\n\n${JSON.stringify(shown, null, 2)}`;
}
const WHAT = {
  flow: 'steps and decisions in order, top to bottom on an even grid; a link back to an earlier node is drawn dashed, as going back. The first node is its start',
  sequence: 'participants side by side and the messages between them in order, one row each, numbered; reply: true draws a message as an answer; an activation is a participant busy from one message to another',
  mindmap: 'a center with branches around it, each its own colour, and the points of each branch',
  timeline: 'events along a line in the order given; when is a date as 2027-01-04 (or with a time, 2027-01-04T10:00), or words such as Week 2',
  tree: 'a subject broken down: its parts are the nodes with no parent, each with the nodes under it, to any depth, in the order given',
  quadrant: 'points placed on two scales, x left to right and y bottom to top, each from 0 to 1, with a name for each quarter; focus shades one, as where to start',
};
/** What the app tells the AI of this extension's cards: what each kind is for and how it's drawn,
 * and the kinds' names. */
export function about() {
  return { kinds: KIND_NAMES, told: 'Its kinds:\n' + KINDS.map((k) => `- ${k.name}: ${WHAT[k.name]}. ${fieldsOf(k)}`).join('\n') };
}
/** Every word in a diagram, for the web addresses in them. */
export function words(d) {
  const out = [];
  const all = (v) => { if (typeof v === 'string') out.push(v); else if (Array.isArray(v)) v.forEach(all); else if (isObject(v)) Object.values(v).forEach(all); };
  all(d);
  return out.join('\n');
}
/** How big it is, in a few words: "a flow diagram, 8 nodes and 9 links". */
export function size(d) {
  let k;
  try { k = kindOf(d); } catch { return 'a diagram'; }
  const name = { mindmap: 'mind map', flow: 'flow diagram', sequence: 'sequence diagram' }[k.name] ?? k.name;
  const one = (l) => (l.endsWith('ches') ? l.slice(0, -2) : l.slice(0, -1));
  return `a ${name}, ${k.lists.map((l) => { const n = list(d, l.name).length; return `${n} ${n !== 1 ? l.name : one(l.name)}`; }).join(' and ')}`;
}

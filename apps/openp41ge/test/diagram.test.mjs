import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { register } from 'node:module';

// (The diagram is an extension's now: its scripts import the app's side from /_app/1/.)
register('./app-paths.mjs', import.meta.url);
const { compareDiagrams, edited, mergeOrder, OWN, viewsOf, wordSegments } = await import('../extensions/diagram/diagram-diff.js');

describe('comparing two drafts of a diagram', () => {
  test('a list keeps what went where it was', () => {
    assert.deepEqual(mergeOrder(['a', 'b', 'c'], ['a', 'c', 'd']), ['a', 'b', 'c', 'd']);
    assert.deepEqual(mergeOrder(['x', 'a'], ['a']), ['x', 'a']);
    assert.deepEqual(mergeOrder([], ['a']), ['a']);
  });

  test('items are added, removed and changed by id', () => {
    const was = { kind: 'flow', nodes: [{ id: 'a', label: 'Start', shape: 'start' }, { id: 'b', label: 'Send a code', description: 'valid 10 min' }, { id: 'c', label: 'Show a tour' }], links: [{ id: 'l1', from: 'a', to: 'b' }] };
    const now = { kind: 'flow', nodes: [{ id: 'a', label: 'Start', shape: 'start' }, { id: 'b', label: 'Send a code', description: 'valid 5 min' }, { id: 'd', label: 'Tries left?', shape: 'decision' }], links: [{ id: 'l1', from: 'a', to: 'b' }, { id: 'l2', from: 'b', to: 'd' }] };
    const { order, marks } = compareDiagrams(was, now);
    assert.deepEqual(order.nodes, ['a', 'b', 'c', 'd']);
    assert.equal(marks.has('a'), false);
    assert.equal(marks.get('c').sign, '−');
    assert.equal(marks.get('d').sign, '+');
    assert.equal(marks.get('l2').sign, '+');
    const b = marks.get('b');
    assert.equal(b.sign, '~');
    assert.deepEqual(b.fields, ['description']);
    assert.deepEqual(viewsOf(b), ['before', 'changed', 'after']);
  });

  test('Changed only where words were edited, or a point moved', () => {
    const one = (a, b) => compareDiagrams({ kind: 'flow', nodes: [{ id: 'n', ...a }], links: [] }, { kind: 'flow', nodes: [{ id: 'n', ...b }], links: [] }).marks.get('n');
    assert.equal(one({ label: 'Create an account' }, { label: 'Send a sign-up link' }).changed, false); // (replaced)
    assert.equal(one({ label: 'Practise answers' }, { label: 'Practise stories' }).changed, true);
    assert.equal(one({ label: 'Check', shape: 'step' }, { label: 'Check', shape: 'decision' }).changed, false); // (not words)
    const moved = compareDiagrams({ kind: 'quadrant', x_axis: 'x', y_axis: 'y', points: [{ id: 'q', label: 'Why us?', x: 0.7, y: 0.3 }] }, { kind: 'quadrant', x_axis: 'x', y_axis: 'y', points: [{ id: 'q', label: 'Why us?', x: 0.7, y: 0.6 }] }).marks.get('q');
    assert.equal(moved.moved, true);
    assert.equal(moved.changed, true);
  });

  test('the diagram’s own fields are one item', () => {
    const { marks } = compareDiagrams({ kind: 'mindmap', center: 'Git worktrees', branches: [], points: [] }, { kind: 'mindmap', center: 'Git worktrees, in short', branches: [], points: [] });
    assert.equal(marks.get(OWN).sign, '~');
    assert.deepEqual(marks.get(OWN).fields, ['center']);
    assert.throws(() => compareDiagrams({ kind: 'tree' }, { kind: 'flow' }));
  });

  test('words show what changed', () => {
    assert.deepEqual(wordSegments('By email, valid 10 min', 'By email, valid 5 min'), [{ text: 'By email, valid ', kind: 'same' }, { text: '10', kind: 'removed' }, { text: '5', kind: 'added' }, { text: ' min', kind: 'same' }]);
    assert.deepEqual(wordSegments('a', 'a'), [{ text: 'a', kind: 'same' }]);
    assert.equal(edited('Slashes nest', 'Slashes make folders'), true);
    assert.equal(edited('Show a tour', 'Check your email'), false);
    assert.equal(edited('', 'New'), false);
  });
});

describe('laying a diagram out', () => {
  test('a flow’s nodes go on a grid, top to bottom, a link back left out', async () => {
    const { flowGrid } = await import('../extensions/diagram/diagram-draw.js');
    const nodes = ['start', 'ask', 'yes', 'no', 'end'].map((id) => ({ id }));
    const links = [{ id: 'l1', from: 'start', to: 'ask' }, { id: 'l2', from: 'ask', to: 'yes' }, { id: 'l3', from: 'ask', to: 'no' }, { id: 'l4', from: 'yes', to: 'end' }, { id: 'l5', from: 'no', to: 'end' }, { id: 'l6', from: 'end', to: 'ask' }];
    const { place, back } = flowGrid(nodes, links);
    assert.deepEqual([...back], ['l6']);
    assert.deepEqual(['start', 'ask', 'yes', 'no', 'end'].map((id) => [place.get(id).row, place.get(id).col]), [[0, 0], [1, 0], [2, 0], [2, 1], [3, 0]]);
  });
  test('a timeline’s dates are said as days', async () => {
    const { dayOf } = await import('../extensions/diagram/diagram-draw.js');
    assert.equal(dayOf('2027-01-04').words, 'Mon 4 Jan');
    assert.equal(dayOf('2027-01-12T10:00').words, 'Tue 12 Jan, 10:00');
    assert.equal(dayOf('Week 2'), null);
    assert.equal(dayOf('2027-02-30'), null);
  });
});

// Its data's checks and the AI's changes (tools.js, moved from src/diagram.rs, its tests as they were).
describe('a diagram’s tools', async () => {
  const { make, change, read, size, check } = await import('../extensions/diagram/tools.js');
  const flow = () => make({ kind: 'flow', nodes: [
    { id: 'start', label: 'Start', shape: 'start' }, { label: 'Enter email', description: 'Checks it’s an address' },
    { label: 'Known account?', shape: 'decision' }], links: [{ from: 'start', to: 'n1' }, { from: 'n1', to: 'n2' }] });

  test('a diagram is made with ids', () => {
    const d = flow();
    assert.deepEqual(d.nodes.map((n) => n.id), ['start', 'n1', 'n2']);
    assert.equal(d.nodes[0].shape, 'start');
    assert.equal(d.nodes[1].shape, undefined); // (a step, as it's the first)
    assert.equal(d.links.length, 2);
    assert.throws(() => make({ kind: 'flow', nodes: [{ label: 'A' }], links: [{ from: 'n1', to: 'n9' }] }));
    assert.throws(() => make({ kind: 'pie' }));
    assert.throws(() => make({ kind: 'mindmap', branches: [] })); // (a center is needed)
  });

  test('changes are all or none', () => {
    const d = flow();
    const { data: next, added } = change(d, [
      { do: 'add', list: 'nodes', item: { id: 'code', label: 'Send a code' }, after: 'n2' },
      { do: 'add', list: 'links', item: { from: 'n2', to: 'code', label: 'yes' } },
      { do: 'set', id: 'n1', fields: { description: null, label: 'Enter your email' } },
    ]);
    assert.deepEqual(added, ['code', 'l3']);
    assert.equal(next.nodes[3].id, 'code');
    assert.equal(next.nodes[1].label, 'Enter your email');
    assert.equal(next.nodes[1].description, undefined);
    assert.throws(() => change(d, [{ do: 'remove', id: 'n1' }, { do: 'set', id: 'n9', fields: {} }]), /Nothing was changed/);
    assert.throws(() => change(d, [{ do: 'set', id: 'n1', fields: { colour: 'red' } }]));
    assert.throws(() => change(d, [{ do: 'set', id: 'n1', fields: { shape: 'circle' } }]));
    assert.equal(d.nodes.length, 3); // (the one changed is a copy)
  });

  test('what needs an item goes with it', () => {
    const { data: next } = change(flow(), [{ do: 'remove', id: 'n1' }]);
    assert.deepEqual(next.links, []);
    // (And its id is never given again.)
    const { data: again, added } = change(next, [{ do: 'add', list: 'nodes', item: { label: 'Again' } }]);
    assert.deepEqual(added, ['n3']);
    assert.equal(again.last.n, 3);
    const t = make({ kind: 'tree', subject: 'The interview', nodes: [{ id: 'a', label: 'Before' }, { id: 'b', parent: 'a', label: 'Research' }, { parent: 'b', label: 'News' }] });
    assert.deepEqual(change(t, [{ do: 'remove', id: 'a' }]).data.nodes, []);
    assert.throws(() => change(t, [{ do: 'set', id: 'a', fields: { parent: 'b' } }]));
  });

  test('items move and sequences hold', () => {
    const s = make({ kind: 'sequence', participants: [{ id: 'you', label: 'You', shape: 'person' }, { id: 'app', label: 'openp41ge' }],
      messages: [{ id: 'ask', from: 'you', to: 'app', label: 'Asks' }, { id: 'show', from: 'app', to: 'you', label: 'Shows', reply: true }],
      activations: [{ participant: 'app', from: 'ask', to: 'show' }] });
    assert.throws(() => change(s, [{ do: 'move', id: 'show', before: 'ask' }])); // (its activation would end before it begins)
    assert.equal(change(s, [{ do: 'remove', id: 'a1' }, { do: 'move', id: 'show', before: 'ask' }]).data.messages[0].id, 'show');
    const gone = change(s, [{ do: 'remove', id: 'app' }]).data;
    assert.deepEqual([gone.messages, gone.activations], [[], []]);
  });

  test('a quadrant is placed and read', () => {
    const q = make({ kind: 'quadrant', x_axis: 'How likely it’s asked', y_axis: 'How ready I am', focus: 'bottom_right', points: [{ label: 'Why us?', x: 0.7, y: 0.3 }] });
    assert.throws(() => change(q, [{ do: 'set', id: 'q1', fields: { x: 1.4 } }]));
    const set = change(q, [{ do: 'set', fields: { top_left: 'Keep it there' } }]).data;
    assert.equal(set.top_left, 'Keep it there');
    const told = read(set);
    assert.ok(told.startsWith('A quadrant diagram.') && told.includes('"q1"') && !told.includes('"last"'), told);
    assert.equal(size(set), 'a quadrant, 1 point');
    assert.ok(check(JSON.parse(JSON.stringify(set))));
    assert.throws(() => check({ columns: [] }));
  });
});

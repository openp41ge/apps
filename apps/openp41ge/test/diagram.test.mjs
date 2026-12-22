import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { compareDiagrams, edited, mergeOrder, OWN, viewsOf, wordSegments } from '../ui/diagram-diff.js';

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
    const { flowGrid } = await import('../ui/diagram-draw.js');
    const nodes = ['start', 'ask', 'yes', 'no', 'end'].map((id) => ({ id }));
    const links = [{ id: 'l1', from: 'start', to: 'ask' }, { id: 'l2', from: 'ask', to: 'yes' }, { id: 'l3', from: 'ask', to: 'no' }, { id: 'l4', from: 'yes', to: 'end' }, { id: 'l5', from: 'no', to: 'end' }, { id: 'l6', from: 'end', to: 'ask' }];
    const { place, back } = flowGrid(nodes, links);
    assert.deepEqual([...back], ['l6']);
    assert.deepEqual(['start', 'ask', 'yes', 'no', 'end'].map((id) => [place.get(id).row, place.get(id).col]), [[0, 0], [1, 0], [2, 0], [2, 1], [3, 0]]);
  });
  test('a timeline’s dates are said as days', async () => {
    const { dayOf } = await import('../ui/diagram-draw.js');
    assert.equal(dayOf('2027-01-04').words, 'Mon 4 Jan');
    assert.equal(dayOf('2027-01-12T10:00').words, 'Tue 12 Jan, 10:00');
    assert.equal(dayOf('Week 2'), null);
    assert.equal(dayOf('2027-02-30'), null);
  });
});

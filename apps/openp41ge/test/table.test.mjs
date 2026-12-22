// What table-draw.js finds changed between two drafts of a table (src/table.rs's).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { boardMove, cellWords, diffTables, inOrder, merged, sortedRows } from '../ui/table-draw.js';

const ids = (all) => all.map((x) => `${x.state[0]}${x.it.id}`);

test('what’s gone goes back where it was, before what took its place', () => {
  assert.deepEqual(ids(merged([{ id: 'a' }, { id: 'b' }, { id: 'c' }], [{ id: 'a' }, { id: 'd' }, { id: 'c' }])), ['sa', 'rb', 'ad', 'sc']);
  assert.deepEqual(ids(merged([{ id: 'a' }, { id: 'b' }], [{ id: 'b' }])), ['ra', 'sb']);
  assert.deepEqual(ids(merged([{ id: 'a' }], [])), ['ra']);
});

test('cells changed, and a column whose type changed shown as another', () => {
  const before = { columns: [{ id: 'c1', name: 'Task', type: 'text' }, { id: 'c2', name: 'Notes', type: 'text' }], rows: [{ id: 'r1', cells: { c1: 'Pack', c2: 'Soon' } }, { id: 'r2', cells: { c1: 'Go' } }] };
  const after = { columns: [{ id: 'c1', name: 'What', type: 'text' }, { id: 'c2', name: 'Priority', type: 'choice', options: ['High'] }], rows: [{ id: 'r1', cells: { c1: 'Pack bags', c2: 'High' } }, { id: 'r3', cells: { c1: 'Rest' } }] };
  const { columns, rows } = diffTables(before, after);
  assert.deepEqual(columns.map((c) => [c.state, c.it.name, c.renamed]), [['same', 'What', true], ['removed', 'Notes', false], ['added', 'Priority', false]]);
  assert.deepEqual(rows.map((r) => [r.state, r.it.id, r.cells.map((c) => c.changed)]), [['same', 'r1', [true, false, false]], ['removed', 'r2', [false, false, false]], ['added', 'r3', [false, false, false]]]);
});

test('a thread’s cells are told by their row’s name and column, in the order they’re read', () => {
  const words = { columns: [{ id: 'c1', name: 'Task' }, { id: 'c2', name: 'Status' }], rows: [{ id: 'r1', cells: { c1: 'Flights', c2: '' } }, { id: 'r2', cells: { c1: '', c2: 'Done' } }] };
  assert.equal(cellWords(words, 'r1', 'c2'), '“Flights”, Status: (empty)');
  assert.equal(cellWords(words, 'r2', 'c2'), '“Untitled”, Status: Done');
  assert.equal(cellWords(words, 'r9', 'c2'), '');
  assert.deepEqual(inOrder([{ row: 'r2', column: 'c1' }, { row: 'r1', column: 'c2' }, { row: 'r1', column: 'c1' }], words).map((c) => c.row + c.column), ['r1c1', 'r1c2', 'r2c1']);
});

test('a row moved on the board changes its lane, and its place only if that moves', () => {
  const t = { columns: [{ id: 'c1', name: 'Task', type: 'text' }, { id: 'c2', name: 'Status', type: 'choice', options: ['To do', 'Done'] }],
    rows: [{ id: 'r1', cells: { c2: 'To do' } }, { id: 'r2', cells: { c2: 'Done' } }, { id: 'r3', cells: { c2: 'To do' } }, { id: 'r4', cells: { c2: 'Odd' } }] };
  // Into an empty spot of another lane: only its value.
  assert.deepEqual(boardMove(t, 'c2', 'r1', 'Done', 'r2', null), [{ do: 'set', row: 'r1', column: 'c2', value: 'Done' }, { do: 'move_row', row: 'r1', after: 'r2' }]);
  assert.deepEqual(boardMove(t, 'c2', 'r3', 'Done', 'r2', null), [{ do: 'set', row: 'r3', column: 'c2', value: 'Done' }]);
  // Above the first in its lane: before it, so after the row before that, or at the top.
  assert.deepEqual(boardMove(t, 'c2', 'r3', 'To do', null, 'r1'), [{ do: 'move_row', row: 'r3', after: null }]);
  assert.deepEqual(boardMove(t, 'c2', 'r1', 'To do', null, 'r3'), [{ do: 'move_row', row: 'r1', after: 'r2' }]);
  // Where it was: nothing. A value that's no option is in the lane of none.
  assert.deepEqual(boardMove(t, 'c2', 'r1', 'To do', null, 'r3').length && boardMove(t, 'c2', 'r1', 'To do', null, null), []);
  assert.deepEqual(boardMove(t, 'c2', 'r4', '', null, null), []);
  assert.deepEqual(boardMove(t, 'c2', 'r2', '', null, null), [{ do: 'set', row: 'r2', column: 'c2', value: null }]);
});

test('rows sorted by a column, as shown: empty cells last either way, the same kept in order', () => {
  const t = {
    columns: [{ id: 'n', type: 'text' }, { id: 'h', type: 'number' }, { id: 's', type: 'choice', options: ['To do', 'Doing', 'Done'] }],
    rows: [
      { id: 'a', cells: { n: 'Task 10', h: 2, s: 'Done' } },
      { id: 'b', cells: { n: 'task 9', s: 'To do' } },
      { id: 'c', cells: { n: 'Task 2', h: 10, s: 'Doing' } },
      { id: 'd', cells: { h: 2 } },
    ],
  };
  const ids = (by, dir) => sortedRows(t, by, dir).map((r) => r.id).join('');
  assert.equal(ids('n', 'asc'), 'cbad');
  assert.equal(ids('n', 'desc'), 'abcd');
  assert.equal(ids('h', 'asc'), 'adcb');
  assert.equal(ids('h', 'desc'), 'cadb');
  assert.equal(ids('s', 'asc'), 'bcad');
  assert.equal(ids('gone', 'asc'), 'abcd');
});

// What table-draw.js finds changed between two drafts of a table (src/table.rs's).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cellWords, diffTables, inOrder, merged } from '../ui/table-draw.js';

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

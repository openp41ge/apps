// How a code card is laid out (ui/code-lay.js): its line numbers, where a part came from, its
// flows' colours, where each part goes, and the code it shows.
import test from 'node:test';
import assert from 'node:assert/strict';
import { cameFrom, codeRows, filesOf, gutter, paint, shades, stack } from '../ui/code-lay.js';

test('line numbers are one to a row, never a range on one', () => {
  assert.deepEqual(gutter(33, 37, 2), ['33', '⋮', '37']);
  assert.deepEqual(gutter(10, 11, 2), ['10', '11']);
  assert.deepEqual(gutter(5, 5, 2), ['5']);
  assert.deepEqual(gutter(280, 300, 4), ['280', '281', '282', '⋮', '300']);
  assert.deepEqual(gutter(1, 3, 3), ['1', '2', '3']);
});

test('a part says where it came from', () => {
  const a = { file: 'm.rs', from: 280, to: 284 };
  assert.deepEqual(cameFrom(null, a, 'a message sent'), { way: 'start', note: 'where it starts: a message sent' });
  assert.equal(cameFrom(a, { file: 'm.rs', from: 285, to: 292 }).note, 'next, from line 284');
  assert.equal(cameFrom(a, { file: 'm.rs', from: 751, to: 760 }).way, 'down');
  assert.deepEqual(cameFrom({ file: 'm.rs', from: 751, to: 760 }, { file: 'm.rs', from: 618, to: 650 }), { way: 'up', note: 'back up, from line 760' });
  assert.deepEqual(cameFrom({ file: 'ui/thread.js', from: 1, to: 9 }, a), { way: null, note: 'from thread.js, line 9' });
});

test('a part in several flows is striped in all their colours', () => {
  assert.equal(paint([]), null);
  assert.equal(paint(['#111']), '#111');
  assert.equal(paint(['#111', '#222']), 'repeating-linear-gradient(135deg, #111 0px 6px, #222 6px 12px)');
});

test('parts go one after another, with a gap only where the order goes to another file', () => {
  const parts = [{ file: 'a' }, { file: 'a' }, { file: 'b' }, { file: 'a' }];
  assert.deepEqual(stack(parts, [50, 60, 40, 30], 14), { tops: [0, 50, 124, 178], height: 208 });
  assert.deepEqual(filesOf({ parts }), ['a', 'b']);
  assert.deepEqual(shades(parts), [0, 1, 0, 0]);
});

test('code is shown with two lines either side, and a gap where lines were left out', () => {
  const lines = { 1: 'a', 2: 'b', 3: 'c', 4: 'd', 5: 'e', 9: 'i', 10: 'j' };
  assert.deepEqual(codeRows(lines, 3, 3, 10), [{ n: 1, text: 'a', faded: true }, { n: 2, text: 'b', faded: true }, { n: 3, text: 'c', faded: false }, { n: 4, text: 'd', faded: true }, { n: 5, text: 'e', faded: true }]);
  assert.deepEqual(codeRows(lines, 3, 10, 10).map((r) => r.n ?? '⋮'), [1, 2, 3, 4, 5, '⋮', 9, 10]);
  assert.deepEqual(codeRows({ 1: 'x' }, 1, 1, 1), [{ n: 1, text: 'x', faded: false }]);
  assert.deepEqual(codeRows(lines, 3, 3, 10, { before: 0, after: 1 }).map((r) => r.n), [3, 4]);
});

test('the file map shows the lines in view, and finds where a line is drawn', async () => {
  const { linesInView, yOfLine } = await import('../ui/code-lay.js');
  // Lines 1-10 drawn 0-100, lines 21-30 drawn 120-220 (lines 11-20 in no part).
  const spans = [{ from: 1, to: 10, y: 0, h: 100 }, { from: 21, to: 30, y: 120, h: 100 }];
  assert.deepEqual(linesInView(spans, 0, 100), [{ from: 0, to: 10 }]);
  // (Lines 11-20 in no part: two stretches, too far apart to be one.)
  assert.deepEqual(linesInView(spans, 50, 170), [{ from: 5, to: 10 }, { from: 20, to: 25 }]);
  assert.deepEqual(linesInView(spans, 300, 400), []);
  // A map's parts, following on: one stretch.
  const map = [{ from: 1, to: 10, y: 0, h: 100 }, { from: 11, to: 20, y: 100, h: 100 }, { from: 22, to: 30, y: 200, h: 90 }];
  assert.deepEqual(linesInView(map, 50, 250), [{ from: 5, to: 26 }]);
  // A flow's, back up the file: each its own.
  const flow = [{ from: 50, to: 59, y: 0, h: 100 }, { from: 1, to: 10, y: 100, h: 100 }];
  assert.deepEqual(linesInView(flow, 0, 200), [{ from: 49, to: 59 }, { from: 0, to: 10 }]);
  assert.equal(yOfLine(spans, 5), 50);
  assert.equal(yOfLine(spans, 25), 170);
  assert.equal(yOfLine(spans, 12), 100); // nearer the first part's end
  assert.equal(yOfLine(spans, 19), 120); // nearer the second's start
  assert.equal(yOfLine([], 3), 0);
  const { lineBetween } = await import('../ui/code-lay.js');
  assert.equal(lineBetween(spans, 110), 10); // past the first part
  assert.equal(lineBetween([{ from: 21, to: 30, y: 120, h: 100 }], 0), 20); // before the only one
});

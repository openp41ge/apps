// How a code card is laid out (ui/code-lay.js): its line numbers, where a part came from, its
// flows' colours, where each part goes, and the code it shows.
import test from 'node:test';
import assert from 'node:assert/strict';
import { cameFrom, codeRows, filesOf, gutter, paint, shades, stack, waysOf } from '../ui/code-lay.js';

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
  assert.deepEqual(cameFrom({ file: 'm.rs', from: 751, to: 760 }, { file: 'm.rs', from: 618, to: 650 }), { way: 'up', note: 'back up' });
  assert.deepEqual(cameFrom({ file: 'm.rs', from: 751, to: 760 }, { file: 'm.rs', from: 618, to: 650 }, null, { line: 755, calls: 'go', into: 'go' }), { way: 'up', note: 'go(), called on line 755' });
  assert.equal(cameFrom({ file: 'b.ts', from: 1, to: 9 }, { file: 'm.rs', from: 290, to: 300 }, null, { returns: 'load' }).note, 'back in m.rs, after load() returns');
  assert.deepEqual(cameFrom({ file: 'ui/thread.js', from: 1, to: 9 }, a), { way: null, note: 'then in m.rs' });
  assert.deepEqual(cameFrom({ file: 'ui/thread.js', from: 1, to: 9 }, a, null, { line: 4, calls: 'send', into: 'send() → post' }), { way: null, note: 'send() → post(), called on thread.js line 4' });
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

test('the file map lights the parts in view, and finds where a line is drawn', async () => {
  const { seenParts, yOfLine } = await import('../ui/code-lay.js');
  // Lines 1-10 drawn 0-100, lines 21-30 drawn 120-220 (lines 11-20 in no part).
  const spans = [{ from: 1, to: 10, y: 0, h: 100, n: 0 }, { from: 21, to: 30, y: 120, h: 100, n: 3 }];
  assert.deepEqual(seenParts(spans, 0, 100), [0]);
  assert.deepEqual(seenParts(spans, 50, 170), [0, 3]);
  assert.deepEqual(seenParts(spans, 100, 120), []);
  assert.deepEqual(seenParts(spans, 300, 400), []);
  assert.equal(yOfLine(spans, 5), 50);
  assert.equal(yOfLine(spans, 25), 170);
  assert.equal(yOfLine(spans, 12), 100); // nearer the first part's end
  assert.equal(yOfLine(spans, 19), 120); // nearer the second's start
  assert.equal(yOfLine([], 3), 0);
});

test('a fork shows the way picked, its parts in place of the others', () => {
  const p = (from, to, extra = {}) => ({ file: 'a.js', from, to, title: `${from}`, explain: '', flows: [], ...extra });
  const others = [{ when: 'it isn’t', parts: [p(7, 8, { via: { branch: 'it isn’t', line: 3 } })] }];
  const parts = [p(11, 12), p(1, 3, { fork: { line: 3, taken: 'it’s found', count: 1, others } }), p(4, 5), p(13, 13)];
  const vias = [null, { line: 12, calls: 'load' }, { branch: 'it’s found', line: 3 }, { returns: 'load' }];
  const alts = { 1: [{ sigs: [[1, 1]], firsts: [7] }] };
  const own = waysOf(parts, { vias, alts });
  assert.deepEqual(own.parts.map((x) => x.from), [11, 1, 4, 13]);
  assert.deepEqual(own.forks, [{ at: 1, key: '#1', names: ['it’s found', 'it isn’t'], picked: 0, from: 2, to: 2, depth: 0 }]);
  assert.deepEqual(own.ways, [null, null, { fork: '#1', n: 0 }, null]);
  const other = waysOf(parts, { vias, alts }, { '#1': 1 });
  assert.deepEqual(other.parts.map((x) => x.from), [11, 1, 7, 13]);
  assert.deepEqual(other.keys, ['#0', '#1', '#1.1.0', '#3']);
  assert.deepEqual(other.vias[2], { branch: 'it isn’t', line: 3 });
  assert.deepEqual(other.vias[3], { returns: 'load' });
  assert.deepEqual(other.sigs[2], [1, 1]);
  assert.equal(cameFrom(parts[1], parts[2], '', other.vias[2]).note, 'when it isn’t');
  // (A gap of its own for a fork's switch.)
  assert.deepEqual(stack([p(1, 1), p(5, 5)], [10, 10], 14, [], [false, 30]).tops, [0, 40]);
});

test("a fork inside another fork's way is shown too, the innermost way its parts' colour", () => {
  const p = (from, extra = {}) => ({ file: 'a.js', from, to: from, title: `${from}`, explain: '', flows: [], ...extra });
  const inner = { line: 3, taken: 'b', count: 1, others: [{ when: 'not b', parts: [p(30)] }] };
  const parts = [p(1, { fork: { line: 1, taken: 'a', count: 3, others: [{ when: 'not a', parts: [p(20)] }] } }), p(2), p(3, { fork: inner }), p(4), p(5)];
  const own = waysOf(parts);
  assert.deepEqual(own.parts.map((x) => x.from), [1, 2, 3, 4, 5]);
  assert.deepEqual(own.forks.map((f) => [f.key, f.from, f.to, f.depth]), [['#0', 1, 3, 0], ['#2', 3, 3, 1]]);
  assert.deepEqual(own.ways.map((w) => w?.fork ?? null), [null, '#0', '#0', '#2', null]);
  assert.deepEqual(waysOf(parts, {}, { '#2': 1 }).parts.map((x) => x.from), [1, 2, 3, 30, 5]);
  assert.deepEqual(waysOf(parts, {}, { '#0': 1 }).parts.map((x) => x.from), [1, 20, 5]);
});

// A thread's code card (code-ref.js): levels of statements, stepped into, picked whole.
import { levelPath, partsOf, rowsOver, shownLines } from '../ui/code-ref.js';
test('code is picked a statement at a time, at the level that holds it', () => {
  // (1 const a; 2–8 a for loop, its block 3–7 holding an if, 4–6, whose block is 5.)
  const inner = [{ f: 5, t: 5, in: [] }];
  const loop = [{ f: 3, t: 3, in: [] }, { f: 4, t: 6, in: [{ f: 5, t: 5, rows: inner }] }, { f: 7, t: 7, in: [] }];
  const top = [{ f: 1, t: 1, in: [] }, { f: 2, t: 8, in: [{ f: 3, t: 7, rows: loop }] }];
  assert.equal(levelPath(top, 5, 5).length, 3);
  assert.equal(levelPath(top, 3, 4).at(-1).rows, loop);
  assert.equal(levelPath(top, 1, 3).length, 1);
  assert.deepEqual(rowsOver(loop, 4, 7), [1, 2]);
  const lines = ['a', 'for', 'x', 'if', 'go', '}', 'y', '}'];
  assert.deepEqual(partsOf(loop, new Set([2, 0]), lines, 'f.ts'), [{ file: 'f.ts', from: 3, to: 3, text: 'x' }, { file: 'f.ts', from: 7, to: 7, text: 'y' }]);
  assert.deepEqual(partsOf(loop, new Set([1, 0]), lines, 'f.ts'), [{ file: 'f.ts', from: 3, to: 6, text: 'x\nif\ngo\n}' }]);
  assert.deepEqual(shownLines(top[1]).map((s) => s.n ?? 'fold'), [2, 'fold', 8]);
});
test('a long press on an explanation starts at its sentence', async () => {
  const { sentenceAt } = await import('../ui/code-lay.js');
  const text = 'Asks next.ts for it. Then waits!  Last one';
  assert.deepEqual(sentenceAt(text, 3), { start: 0, end: 20 });
  assert.deepEqual(sentenceAt(text, 22), { start: 21, end: 32 });
  assert.deepEqual(sentenceAt(text, 40), { start: 34, end: 42 });
});

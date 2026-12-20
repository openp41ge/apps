// A Markdown card's text, drawn (ui/written.js), on as little of a page as it needs.
import assert from 'node:assert/strict';
import { test } from 'node:test';

class Text { nodeType = 3; constructor(data) { this.data = data; } get textContent() { return this.data; } }
class El {
  nodeType = 1; childNodes = []; dataset = {}; className = '';
  constructor(tag) { this.tagName = tag.toUpperCase(); if (tag === '#') this.nodeType = 11; }
  add(at, all) { for (const n of all) { const some = typeof n === 'string' ? [new Text(n)] : n.nodeType === 11 ? n.childNodes.splice(0) : [n]; for (const one of some) { one.parent?.take(one); one.parent = this; this.childNodes.splice(at, 0, one); at += 1; } } }
  take(n) { const at = this.childNodes.indexOf(n); if (at >= 0) this.childNodes.splice(at, 1); return at; }
  append(...all) { this.add(this.childNodes.length, all); }
  prepend(...all) { this.add(0, all); }
  replaceWith(...all) { const p = this.parent, at = p.take(this); p.add(at, all); }
  setAttribute() {}
  insertBefore(n, at) { n.parent?.take(n); this.add(at ? this.childNodes.indexOf(at) : this.childNodes.length, [n]); }
  replaceChildren(...all) { this.childNodes = []; this.append(...all); }
  get firstChild() { return this.childNodes[0] ?? null; }
  get firstElementChild() { return this.childNodes.find((n) => n.nodeType === 1) ?? null; }
  get nextElementSibling() { const all = this.parent.childNodes; return all.slice(all.indexOf(this) + 1).find((n) => n.nodeType === 1) ?? null; }
  get textContent() { return this.childNodes.map((n) => n.textContent).join(''); }
  set textContent(t) { this.childNodes = []; if (t !== '') this.append(String(t)); }
}
globalThis.document = { createElement: (t) => new El(t), createDocumentFragment: () => new El('#') };
const { drawn, plain } = await import('../ui/written.js');
const { markChanges } = await import('../ui/note-compare.js');

const draw = (text) => { const page = new El('div'); page.append(drawn(text.split('\n'))); return page; };
const all = (node) => [node, ...(node.childNodes ?? []).flatMap(all)];
const tagged = (page, tag) => all(page).filter((n) => n.tagName === tag);
const words = (page, tag) => tagged(page, tag).map((n) => n.textContent);

const SAMPLE = `---
title: A trip
---

# The *trip*
Straight under, **bold
over two lines** and \`code\`, 2 \\* 3 and a [link](https://x.org/a_b) or <https://y.org>.
Next line.  
After a break.

 - one
 - two
   more of it
   - under it

     a paragraph
 - [x] done

9. nine
10. ten
    - deep

> quoted
> - item
>
> more

| a | b |
|---|:-:|
| 1 | x \\| y |

\`\`\`make
all:
\tgo
\`\`\`
***
![pic](p.png) ***both*** [file](docs/a.md)

Under
-----
the end`;

const page = draw(SAMPLE);

test('every block is drawn as what it is', () => {
  assert.deepEqual(page.childNodes.map((n) => n.tagName), ['PRE', 'H1', 'P', 'UL', 'OL', 'BLOCKQUOTE', 'DIV', 'PRE', 'HR', 'P', 'H2', 'P']);
  assert.equal(page.childNodes[0].textContent, 'title: A trip');
});
test('what formats the words never shows', () => {
  const text = tagged(page, 'P').map((p) => p.textContent).join(' ');
  assert.ok(!/\*\*|`|\]\(|<http/.test(text), text);
  assert.ok(text.includes('2 * 3'));
  assert.deepEqual(words(page, 'STRONG'), ['bold\nover two lines', 'both']);
});
test('links are by name, and a picture is only a link', () => {
  assert.deepEqual(tagged(page, 'A').map((a) => [a.textContent, a.dataset.to, a.className]), [['link', 'https://x.org/a_b', ''], ['https://y.org', 'https://y.org', ''], ['pic', 'p.png', 'nowhere'], ['file', 'docs/a.md', 'nowhere']]);
  assert.equal(tagged(page, 'IMG').length, 0);
});
test('an item’s words are apart from what’s under it', () => {
  assert.deepEqual(all(page).filter((n) => n.className === 'words').map((n) => n.textContent), ['one', 'two\nmore of it', 'under it', 'done', 'nine', 'ten', 'deep', 'item']);
  assert.deepEqual(tagged(page, 'INPUT').map((n) => n.checked), [true]);
});
test('cells and code are as they’re written', () => {
  assert.deepEqual(words(page, 'TD'), ['1', 'x | y']);
  assert.equal(page.childNodes[7].textContent, 'all:\n\tgo');
});
test('each heading has a name of its own', () => {
  assert.deepEqual(draw('# What’s left\n## Two\n## Two').childNodes.map((h) => h.dataset.part), ['whats-left', 'two', 'two-1']);
});

test('a suggestion’s wording is read without its marks, and loses nothing else', () => {
  assert.equal(plain('**Two** [days](https://x.org) in `Rome`, snake_case, 2 * 3 * 4'), 'Two days in Rome, snake_case, 2 * 3 * 4');
  assert.equal(plain('1. January 2026'), '1. January 2026');
});

// --- A draft compared with the one before (ui/note-compare.js) ---
// What's marked, each change as its marks: '-gone' or '+new'; and the page with all of it, in order.
function compared(before, after) {
  const [a, b] = [draw(before), draw(after)], changes = markChanges(a, b);
  return { page: b, says: changes.map((marks) => marks.map((m) => `${/removed/.test(m.className) ? '-' : '+'}${m.textContent}`)) };
}
const without = (node, how) => (node.nodeType === 3 ? node.data : new RegExp(`\\b${how}\\b`).test(node.className) ? '' : node.childNodes.map((n) => without(n, how)).join(''));

test('the same text has nothing marked', () => {
  const { page: same, says } = compared(SAMPLE, SAMPLE);
  assert.deepEqual(says, []);
  assert.equal(same.textContent, page.textContent);
});
test('words changed are marked where they are, the old before the new', () => {
  const { page: one, says } = compared('We meet at **nine** on Monday, in Rome.', 'We meet at **ten** on Monday, in Rome itself.');
  assert.deepEqual(says, [['-nine', '+ten'], ['+ itself']]);
  assert.equal(one.textContent, 'We meet at nineten on Monday, in Rome itself.');
  assert.deepEqual(words(one, 'STRONG'), ['nine', 'ten']);
});
test('a block gone or new is marked whole, in its place', () => {
  const { page: one, says } = compared('# A\n\nFirst of all this.\n\nThen that other thing.\n\nEnd.', '# A\n\nThen that other thing.\n\nSomething new here.\n\nEnd.');
  assert.deepEqual(says, [['-First of all this.'], ['+Something new here.']]);
  assert.deepEqual(one.childNodes.map((n) => n.textContent), ['A', 'First of all this.', 'Then that other thing.', 'Something new here.', 'End.']);
});
test('a link going somewhere else is a change, and so is formatting', () => {
  assert.deepEqual(compared('See [the plan](https://a.org) now.', 'See [the plan](https://b.org) now.').says, [['-the plan', '+the plan']]);
  assert.deepEqual(compared('It is very late.', 'It is **very** late.').says, [['-very', '+very']]);
});
test('items, ticks and cells are changed by themselves', () => {
  assert.deepEqual(compared('- [ ] book the train\n- [ ] pack', '- [x] book the train\n- [ ] pack\n- [ ] sleep').says.map((c) => c.length), [1, 1]);
  assert.deepEqual(compared('| a | b | c |\n|---|---|---|\n| Tue | York | 3 |', '| a | b | c |\n|---|---|---|\n| Tue | Leeds | 4 |').says, [['-York', '+Leeds'], ['-3', '+4']]);
  assert.deepEqual(compared('| a | b |\n|---|---|\n| 1 | 2 |', '| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |').says.map((c) => c.length), [2]);
});
test('what’s marked is the whole of both, whatever changed', () => {
  const next = SAMPLE.replace('# The *trip*', '# Our *trip*').replace(' - one\n', '').replace('9. nine', '3. nine').replace('| 1 |', '| 2 |').replace('\tgo', '\tstop').replace('***both***', '**both**').replace('> more', '> less\n\nA new one.');
  const { page: one, says } = compared(SAMPLE, next), flat = (t) => t.replace(/\s+/g, '');
  assert.ok(says.length >= 7, JSON.stringify(says));
  assert.equal(flat(without(one, 'removed')), flat(draw(next).textContent));
  assert.equal([...flat(without(one, 'added'))].sort().join(''), [...flat(page.textContent)].sort().join(''));
});

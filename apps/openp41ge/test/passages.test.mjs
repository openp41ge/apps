// What a long press on a PDF is taken to be about (ui/passages.js), on the reference PDFs: pressed on
// some words, the passage it finds. `node --test test/passages.test.mjs`.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { blocksOf, breaksOf, passageAt, readingOrder, sentencesOf } from '../ui/passages.js';
import { getDocument } from '../ui/reader/read/viewer.js';

async function page(file, n = 1) {
  const doc = await getDocument({ data: new Uint8Array(readFileSync(new URL(`fixtures/reference/${file}.pdf`, import.meta.url))) }).promise;
  const p = await doc.getPage(n), content = await p.getTextContent();
  const text = content.items.filter((i) => typeof i.str === 'string').map((i) => i.str + (i.hasEOL ? '\n' : '')).join('');
  const blocks = blocksOf(content, p.getViewport({ scale: 1 }).transform);
  const plain = (a) => text.slice(a.start, a.end).replace(/\s+/g, ' ').trim();
  // Pressed in the middle of these words, where they're first found.
  const press = (words) => {
    const at = text.indexOf(words) + words.length / 2;
    assert.ok(at >= words.length / 2, `“${words}” is on the page`);
    for (const { lines } of blocks) for (const l of lines) for (const r of l.runs) {
      if (at >= r.start && at < r.end) { const found = passageAt(text, blocks, r.x0 + ((at - r.start) / r.str.length) * (r.x1 - r.x0), r.y - r.h / 3); return found && plain(found); }
    }
  };
  return { text, blocks, press, all: blocks.map(plain) };
}

test('a sentence, however many lines and fonts it runs over', async () => {
  for (const by of ['word', 'libreoffice']) {
    const { press } = await page(`${by}/letter`);
    assert.match(press('Engineering Lead'), /^I am writing to apply for the role of Engineering Lead advertised on your website\.$/);
    assert.match(press('spent twelve'), /^In short: I have spent twelve years .*\.$/);
    assert.match(press('its meaning'), /carries its meaning even before the words do\.$/);
    assert.equal(press('A centred line'), 'A centred line, in red.');
    assert.equal(press('Dear Ms'), 'Dear Ms Taylor,');
    assert.equal(press('Yours'), 'Yours sincerely,');
  }
});
test('a heading stops at its end', async () => {
  for (const by of ['word', 'libreoffice']) {
    const { press } = await page(`${by}/sections`);
    assert.equal(press('Portrait'), 'Portrait section');
    assert.equal(press('Good documents'), 'Good documents are read quickly.');
  }
});
test('a footnote’s number ends nothing and is no part of it; each line of a contents list is itself', async () => {
  const { press } = await page('word/footnotes');
  assert.equal(press('A claim'), 'A claim that needs a source.');
  assert.equal(press('Another'), 'Another one.');
  const styles = await page('word/styles');
  assert.ok(styles.blocks.every((b) => b.lines.length === 1));
});
test('a list item is itself, without its bullet', async () => {
  for (const by of ['word', 'libreoffice']) {
    const { press } = await page(`${by}/lists`);
    for (const item of ['A notebook', 'one blue', 'spare refills', 'Your badge', 'Steps:', 'Sign in at reception']) assert.equal(press(item), item);
  }
  const { press } = await page('powerpoint/deck', 2);
  assert.equal(press('What we found'), 'What we found');
  assert.equal(press('Revenue grew'), 'Revenue grew in every region');
  assert.equal(press('biggest change'), 'Support response times fell from a day and a half to under six hours, the biggest change of the year, and customers noticed');
});
test('a table cell is itself', async () => {
  const { press } = await page('libreoffice/table');
  for (const cell of ['Region', 'North', '£1,200', '£1,020']) assert.equal(press(cell), cell);
  assert.equal(press('coastal towns'), 'South, including the islands and the coastal towns');
  const sheet = await page('excel/budget');
  for (const cell of ['Salaries', '£310.25', '15 Nov 2023']) assert.equal(sheet.press(cell), cell);
});
// Pieces of text as the reader gives them: [words, x, how far down, size, width, font, ends a line].
const drawn = (...all) => {
  const items = all.map(([str, x, down, h, width, fontName = 'A', hasEOL = true]) => ({ str, width, height: h, fontName, hasEOL, transform: [h, 0, 0, h, x, 800 - down] }));
  const text = items.map((i) => i.str + (i.hasEOL ? '\n' : '')).join('');
  return blocksOf({ items }, [1, 0, 0, -1, 0, 800]).map((b) => text.slice(b.start, b.end).replace(/\n/g, ' '));
};
test('a word drawn in pieces, its “fi” apart, starts no paragraph', () => {
  assert.deepEqual(drawn(['Senior developer with fifteen years', 22, 100, 8.6, 154], ['building travel, e-commerce and', 22, 112, 8.6, 125], ['fi', 22, 124, 8.6, 6, 'A', false], ['nancial-services products in Vue,', 28, 124, 8.6, 126], ['and more.', 22, 136, 8.6, 40]),
    ['Senior developer with fifteen years building travel, e-commerce and financial-services products in Vue, and more.']);
});
test('a name over its web address is two things', () => {
  assert.deepEqual(drawn(['SmartDoc', 22, 100, 8.7, 42, 'Bold'], ['smartdoc.example', 22, 112, 7.9, 75, 'A'], ['An app for reading documents.', 22, 124, 8.4, 150, 'B']), ['SmartDoc', 'smartdoc.example', 'An app for reading documents.']);
});
test('nothing where there’s nothing near', async () => {
  const { text, blocks } = await page('word/letter');
  assert.equal(passageAt(text, blocks, 300, 800), null);
});
test('full stops that end nothing', () => {
  const text = 'Ask Dr. Smith, e.g. on Mondays. He wrote 3.5 pages with J. Brown. Did he?';
  assert.deepEqual(sentencesOf(text, { start: 0, end: text.length }).map(([a, b]) => text.slice(a, b)), ['Ask Dr. Smith, e.g. on Mondays.', 'He wrote 3.5 pages with J. Brown.', 'Did he?']);
});
test('every block lies within the page’s text, in order', async () => {
  for (const f of ['word/footnotes', 'word/headers', 'excel/long', 'excel/wide', 'libreoffice/styles', 'libreoffice/deck']) {
    const { text, blocks, all } = await page(f);
    assert.ok(blocks.length && all.every(Boolean), f);
    for (const b of blocks) assert.ok(b.start < b.end && b.end <= text.length, f);
  }
});
test('lines run on in a paragraph, and break where one ends', async () => {
  const { text, blocks } = await page('word/letter');
  const breaks = breaksOf(text, blocks), plain = [...text].map((c, i) => (c === '\n' && !breaks.includes(i) ? ' ' : c)).join('');
  assert.ok(breaks.every((i) => text[i] === '\n'));
  assert.match(plain, /\n *Dear Ms Taylor, *\n/);
  assert.match(plain, /I have spent twelve years/);
});
test('a page drawn out of order is read down each of its columns', () => {
  // [words, x, y, width], drawn headings first, then what's under them.
  const at = [['Name', 20, 40, 60], ['Contact', 20, 60, 60], ['Skills', 20, 80, 60], ['Work', 120, 40, 60], ['First job', 120, 60, 70], ['Second job', 120, 100, 70], ['2021', 260, 60, 30], ['did one thing', 130, 78, 200], ['did another', 130, 118, 200]];
  const content = { items: at.map(([str, x, y, width]) => ({ str, transform: [10, 0, 0, 10, x, -y], width, height: 10, fontName: 'f', hasEOL: true })) };
  const text = content.items.map((i) => `${i.str}\n`).join('');
  assert.deepEqual(readingOrder(content, [1, 0, 0, -1, 0, 0]).map(([a, b]) => text.slice(a, b)), ['Name', 'Contact', 'Skills', 'Work', 'First job', '2021', 'did one thing', 'Second job', 'did another']);
});

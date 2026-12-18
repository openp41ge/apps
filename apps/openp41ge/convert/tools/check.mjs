// Checks the converter against Office's own PDFs of the same documents (made with Office 16 for
// Mac, set to British English; SmartDoc's packages/pdf/test/fixtures): as many pages, every line of
// Office's broken in the same place on the same page, and within a point of where Office has it.
//
//   cargo build --release --example convert && node tools/check.mjs
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const pdf = path.join(here, '../../../smartdoc/packages/pdf');
const fixtures = path.join(pdf, 'test/fixtures');
const { getDocument } = await import(path.join(pdf, 'read/viewer.js'));
const out = mkdtempSync(path.join(tmpdir(), 'openp41ge-convert-'));

// Each page's lines: { x, y, text (without its spaces) }, from the page's top left.
async function linesOf(file) {
  const doc = await getDocument({ data: readFileSync(file) }).promise;
  const pages = [];
  for (let n = 1; n <= doc.numPages; n++) {
    const page = await doc.getPage(n);
    const rows = [];
    for (const item of (await page.getTextContent()).items) {
      if (!item.str?.trim()) continue;
      const y = page.view[3] - item.transform[5];
      let row = rows.find((r) => Math.abs(r.y - y) <= 2);
      if (!row) rows.push((row = { y, items: [] }));
      row.items.push({ x: item.transform[4], str: item.str });
    }
    pages.push(rows.map(({ y, items }) => {
      items.sort((a, b) => a.x - b.x);
      return { y, x: items[0].x, text: items.map((i) => i.str).join('').replace(/\s+/g, '') };
    }));
  }
  return pages;
}

let wrong = 0;
for (const [app, kind, within] of [['word', 'docx', 0.99], ['excel', 'xlsx', 1.01], ['powerpoint', 'pptx', 1.01]]) {
  for (const reference of readdirSync(path.join(fixtures, 'reference', app)).filter((f) => f.endsWith('.pdf'))) {
    const name = reference.replace(/pdf$/, kind);
    const ours = path.join(out, `${name}.pdf`);
    execFileSync(path.join(here, '../target/release/examples/convert'), [path.join(fixtures, kind, name), ours, 'en_GB']);
    const [a, b] = [await linesOf(ours), await linesOf(path.join(fixtures, 'reference', app, reference))];
    const problems = a.length === b.length ? [] : [`${a.length} pages, not ${b.length}`];
    let lines = 0;
    let furthest = 0;
    b.forEach((theirs, p) => {
      const pool = [...(a[p] ?? [])];
      for (const line of theirs) {
        lines++;
        const match = pool.filter((l) => l.text === line.text).sort((x, y) => Math.abs(x.y - line.y) - Math.abs(y.y - line.y))[0];
        if (!match) { problems.push(`page ${p + 1}: “${line.text.slice(0, 40)}” isn’t a line`); continue; }
        pool.splice(pool.indexOf(match), 1);
        const off = Math.max(Math.abs(match.x - line.x), Math.abs(match.y - line.y));
        furthest = Math.max(furthest, off);
        if (off > within) problems.push(`page ${p + 1}: “${line.text.slice(0, 40)}” is ${off.toFixed(2)}pt out`);
      }
    });
    console.log(`${problems.length ? '✗' : '✓'} ${name}: ${b.length} pages, ${lines} lines, the furthest ${furthest.toFixed(2)}pt out`);
    for (const p of problems.slice(0, 8)) console.log(`    ${p}`);
    wrong += problems.length ? 1 : 0;
  }
}
rmSync(out, { recursive: true });
process.exit(wrong ? 1 : 0);

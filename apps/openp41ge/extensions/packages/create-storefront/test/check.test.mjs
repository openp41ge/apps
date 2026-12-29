import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, mkdtempSync, mkdirSync, writeFileSync, symlinkSync, rmSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { checkManifest, checkFolder, checkStorefront } from '../check.js';

const here = new URL('.', import.meta.url).pathname;
const { base, cases } = JSON.parse(readFileSync(join(here, 'cases.json'), 'utf8'));

test('each rule, as openp41ge applies it', () => {
  for (const c of cases) {
    const said = checkManifest({ ...base, ...c.change });
    if (c.refused === null) assert.equal(said, null, JSON.stringify(c.change));
    else assert.ok(said?.includes(c.refused), `${JSON.stringify(c.change)}: ${said}`);
  }
});

test('a new storefront is made, and passes its own check', () => {
  const at = mkdtempSync(join(tmpdir(), 'storefront-'));
  try {
    const made = join(at, 'my-cards');
    execFileSync(process.execPath, [join(here, '..', 'bin.js'), made, '--name', 'My cards', '--publisher', 'Someone'], { stdio: 'pipe' });
    const front = JSON.parse(readFileSync(join(made, 'storefront.json'), 'utf8'));
    assert.equal(front.name, 'My cards');
    assert.ok(readdirSync(made).includes('quote'));
    assert.equal(JSON.parse(readFileSync(join(made, 'quote', 'extension.json'), 'utf8')).id, 'someone.quote');
    assert.deepEqual(checkStorefront(made).problems, []);
    // (And from the command, which says so.)
    assert.match(execFileSync(process.execPath, [join(here, '..', 'bin.js'), 'check', made], { encoding: 'utf8' }), /1 extension, ready/);
  } finally { rmSync(at, { recursive: true, force: true }); }
});

test('what a storefront’s check finds', () => {
  const at = mkdtempSync(join(tmpdir(), 'storefront-'));
  try {
    writeFileSync(join(at, 'storefront.json'), '{}');
    for (const [name, kind] of [['one', 'note2'], ['two', 'note2']]) {
      mkdirSync(join(at, name));
      writeFileSync(join(at, name, 'extension.json'), JSON.stringify({ ...base, id: `x.${name}`, data: { kind }, tools: [] }));
      writeFileSync(join(at, name, 'card.html'), '');
    }
    symlinkSync('/etc/hosts', join(at, 'two', 'hosts'));
    const { problems } = checkStorefront(at);
    assert.deepEqual(problems.map((p) => p[0]), ['storefront.json', 'two', 'two']);
    assert.ok(problems.some((p) => p[1].includes('is a link')));
    assert.ok(problems.some((p) => p[1].includes('“note2”, is one’s too')));
    assert.ok(checkFolder(join(at, 'one')).length === 0);
    // (Exits 1, for a script to stop on.)
    assert.throws(() => execFileSync(process.execPath, [join(here, '..', 'bin.js'), 'check', at], { stdio: 'pipe' }));
  } finally { rmSync(at, { recursive: true, force: true }); }
});

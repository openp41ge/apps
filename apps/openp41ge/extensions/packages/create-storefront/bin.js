#!/usr/bin/env node
// npm create @openp41ge/storefront <folder>   makes a new storefront
// npx @openp41ge/create-storefront check [<folder>]   checks one as openp41ge will
import { createInterface } from 'node:readline/promises';
import { relative } from 'node:path';
import { create } from './create.js';
import { checkStorefront } from './check.js';

const args = process.argv.slice(2);
const flag = (name) => { const i = args.indexOf(`--${name}`); if (i < 0) return undefined; const v = args[i + 1]; args.splice(i, 2); return v; };

async function main() {
  if (args[0] === 'check') {
    const at = args[1] ?? '.';
    const { problems, extensions } = checkStorefront(at);
    for (const [where, what] of problems) console.log(`${where}: ${what}`);
    if (problems.length) { console.log(`\n${problems.length} problem${problems.length === 1 ? '' : 's'}: openp41ge won’t install what has one.`); process.exitCode = 1; return; }
    console.log(`${extensions} extension${extensions === 1 ? '' : 's'}, ready for openp41ge.`);
    return;
  }
  let [name, publisher, summary] = [flag('name'), flag('publisher'), flag('summary')];
  let at = args[0];
  if (!at || args.includes('--help')) {
    if (args.includes('--help')) { console.log('npm create @openp41ge/storefront <folder> [--name …] [--publisher …] [--summary …]\nnpx @openp41ge/create-storefront check [<folder>]'); return; }
  }
  // (Asked for, in a terminal, what wasn't given.)
  if (process.stdin.isTTY && (!at || !name || !publisher)) {
    const rl = createInterface({ input: process.stdin, output: process.stdout });
    at ||= (await rl.question('Folder to make it in: ')).trim();
    name ||= (await rl.question('Its name, which openp41ge’s store tab shows: ')).trim();
    publisher ||= (await rl.question('Who publishes it: ')).trim();
    rl.close();
  }
  if (!at) { console.error('Give a folder to make it in: npm create @openp41ge/storefront <folder>'); process.exitCode = 1; return; }
  const made = create(at, { name, publisher, summary });
  const rel = relative(process.cwd(), made.dir) || '.';
  console.log(`Made “${made.name}” in ${rel}, with an example extension, quote/.

Next:
  cd ${rel}
  npx @openp41ge/create-storefront check
  git add -A && git commit -m "Start ${made.name}"
  git remote add origin <your repository's address> && git push -u origin HEAD

Then in openp41ge, Store › Add Storefront…, with that address (or this folder, to try it first).`);
}
main().catch((e) => { console.error(e.message); process.exitCode = 1; });

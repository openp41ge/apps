// Makes a new storefront: the template, its names filled in, as a git repository ready to push.
import { cpSync, existsSync, readdirSync, readFileSync, writeFileSync, renameSync, statSync } from 'node:fs';
import { join, basename, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';

const TEMPLATE = new URL('./template/', import.meta.url).pathname;
// (A publisher's name as the start of an id: lower case, letters and digits.)
const idOf = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '') || 'me';
const json = (s) => JSON.stringify(s).slice(1, -1);

export function create(at, { name, publisher, summary }) {
  const dir = resolve(at);
  if (existsSync(dir) && readdirSync(dir).length) throw new Error(`${dir} isn’t empty`);
  cpSync(TEMPLATE, dir, { recursive: true });
  // (npm leaves out a package's .gitignore, so it's kept without its dot.)
  renameSync(join(dir, 'gitignore'), join(dir, '.gitignore'));
  const fill = { name: name || basename(dir), publisher: publisher || 'Me', summary: summary || 'Kinds of card for openp41ge.', publisherId: idOf(publisher || 'me') };
  const walk = (d) => {
    for (const f of readdirSync(d)) {
      const p = join(d, f);
      if (statSync(p).isDirectory()) { walk(p); continue; }
      if (!/\.(json|md)$/.test(f)) continue;
      // (Into JSON, as JSON's text; into Markdown, as it is.)
      const text = readFileSync(p, 'utf8').replace(/\{\{(\w+)\}\}/g, (_, k) => (f.endsWith('.json') ? json(fill[k] ?? '') : fill[k] ?? ''));
      writeFileSync(p, text);
    }
  };
  walk(dir);
  try { execFileSync('git', ['init', '--quiet', dir], { stdio: 'ignore' }); } catch { /* (No git: it's a folder, to make one of.) */ }
  return { dir, ...fill };
}

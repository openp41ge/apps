// What openp41ge checks before it installs an extension (its src/extension.rs, `checked` and
// `install`), so a storefront's author sees it first. test/cases.json holds examples of each rule,
// which the app's tests and this package's both run: change a rule in both, or a test fails.
import { readFileSync, readdirSync, lstatSync, existsSync } from 'node:fs';
import { join } from 'node:path';

/** The kinds of card that are openp41ge's own, and names it keeps for itself. */
export const APP_KINDS = ['pdf', 'note', 'notes', 'table', 'tables', 'code', 'codes', 'diagrams', 'web', 'start', 'thread', 'threads', 'topic', 'home', 'settings', 'store', 'markdown', 'repo'];
export const MOST_FILES = 400;
export const MOST_BYTES = 25 * 1024 * 1024;
const plain = (s) => typeof s === 'string' && s.length > 0 && s.length <= 80 && !s.startsWith('.') && /^[A-Za-z0-9._-]+$/.test(s);

/** What's wrong with a manifest (extension.json), as openp41ge says it, or null. */
export function checkManifest(m) {
  if (!m || typeof m !== 'object') return 'its extension.json isn’t a JSON object';
  if (!plain(m.id) || m.id.startsWith('p-')) return 'its id isn’t plain (letters, digits, dots, dashes)';
  if (!plain(m.version)) return 'its version isn’t plain';
  if (m.app !== 1) return `${m.id} is made for another version of openp41ge`;
  const kind = m.data?.kind;
  if (typeof kind !== 'string' || !kind || kind.length > 40 || !/^[a-z0-9]+$/.test(kind)) return 'its kind of card isn’t plain (lower-case letters and digits)';
  if (APP_KINDS.includes(kind)) return `“${kind}” cards are the app’s own`;
  for (const t of Array.isArray(m.tools) ? m.tools : []) {
    const name = typeof t?.name === 'string' ? t.name : '';
    const verb = name.endsWith(`_${kind}`) ? name.slice(0, -kind.length - 1) : '';
    if (!verb || !/^[a-z]+$/.test(verb)) return `its AI tool “${name}” isn’t named for its kind, as a verb and _${kind}`;
    if (!['read', 'change', 'make'].includes(t.does)) return `its AI tool “${name}” doesn’t say whether it reads, changes or makes`;
  }
  return null;
}

/** What's wrong with an extension's folder: its manifest, then its files (plain ones only are
 * installed, so a link is reported; so many and so big at most). Its problems, none if it's fine. */
export function checkFolder(dir) {
  const problems = [];
  let m = null;
  try { m = JSON.parse(readFileSync(join(dir, 'extension.json'), 'utf8')); } catch (e) { return [`its extension.json can’t be read: ${e.message}`]; }
  const said = checkManifest(m);
  if (said) problems.push(said);
  let files = 0, bytes = 0;
  const walk = (d) => {
    for (const name of readdirSync(d)) {
      if (name.startsWith('.')) continue;
      const p = join(d, name), s = lstatSync(p);
      if (s.isSymbolicLink()) problems.push(`${p.slice(dir.length + 1)} is a link, which isn’t installed`);
      else if (s.isDirectory()) walk(p);
      else if (s.isFile()) { files += 1; bytes += s.size; }
    }
  };
  walk(dir);
  if (files > MOST_FILES) problems.push(`it has more than ${MOST_FILES} files`);
  if (bytes > MOST_BYTES) problems.push('it’s bigger than 25 MB');
  const page = m?.card ?? 'card.html';
  if (!existsSync(join(dir, page))) problems.push(`its card’s page, ${page}, isn’t there`);
  if (m?.tools?.length && !existsSync(join(dir, 'tools.js'))) problems.push('it declares AI tools, but has no tools.js');
  return problems;
}

/** A whole storefront: its storefront.json, then each extension (a folder with an extension.json),
 * and no two taking the same id or kind. { problems: [[where, what]], extensions: n }. */
export function checkStorefront(root) {
  const problems = [];
  let front = null;
  try { front = JSON.parse(readFileSync(join(root, 'storefront.json'), 'utf8')); } catch (e) { problems.push(['storefront.json', `it can’t be read: ${e.message}`]); }
  if (front && (typeof front.name !== 'string' || !front.name.trim())) problems.push(['storefront.json', 'it has no name, which openp41ge names its store tab by']);
  const seen = { id: new Map(), kind: new Map() };
  let n = 0;
  for (const name of readdirSync(root).sort()) {
    const dir = join(root, name);
    if (name.startsWith('.') || !lstatSync(dir).isDirectory() || !existsSync(join(dir, 'extension.json'))) continue;
    n += 1;
    if (!plain(name)) problems.push([name, 'its folder’s name isn’t plain (letters, digits, dots, dashes)']);
    for (const p of checkFolder(dir)) problems.push([name, p]);
    let m = null;
    try { m = JSON.parse(readFileSync(join(dir, 'extension.json'), 'utf8')); } catch { continue; }
    for (const [what, value] of [['id', m.id], ['kind', m.data?.kind]]) {
      if (!value) continue;
      if (seen[what].has(value)) problems.push([name, `its ${what}, “${value}”, is ${seen[what].get(value)}’s too`]);
      else seen[what].set(value, name);
    }
  }
  return { problems, extensions: n };
}

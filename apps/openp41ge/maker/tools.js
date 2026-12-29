// The extension maker's AI tools (extension.json): an extension being made is its files, by path.
// What's allowed in one is checked by the app (src/maker.rs), as it'd be installed.
const MOST = 400;
const clean = (files) => {
  if (!files || typeof files !== 'object' || Array.isArray(files)) throw new Error('“files” should be an object of each file’s text by its path');
  return files;
};
const sorted = (files) => Object.fromEntries(Object.entries(files).sort(([a], [b]) => a.localeCompare(b)));

export function make(files) {
  const all = clean(files);
  for (const [path, text] of Object.entries(all)) if (typeof text !== 'string') throw new Error(`${path} should be its text`);
  if (Object.keys(all).length > MOST) throw new Error(`more than ${MOST} files`);
  return { files: sorted(all) };
}
export function read(d, path) {
  const files = d?.files ?? {};
  if (path) {
    if (!(path in files)) throw new Error(`there’s no ${path}: its files are ${Object.keys(files).join(', ')}`);
    return `${path}:\n\n${files[path]}`;
  }
  const list = Object.entries(files).map(([p, t]) => `- ${p} (${t.length} characters)`).join('\n');
  const manifest = files['extension.json'] ?? '';
  let page = 'card.html';
  try { page = JSON.parse(manifest).card ?? page; } catch {}
  const main = ['extension.json', page].filter((p) => p in files).map((p) => `${p}:\n\n${files[p]}`).join('\n\n');
  return `Its files:\n${list}\n\n${main}`;
}
export function change(d, files) {
  const next = { ...(d?.files ?? {}) };
  for (const [path, text] of Object.entries(clean(files))) {
    if (text === null) delete next[path];
    else if (typeof text === 'string') next[path] = text;
    else throw new Error(`${path} should be its text, or null to take it out`);
  }
  return { data: { files: sorted(next) } };
}
const named = (d) => { try { return JSON.parse(d.files['extension.json']).name; } catch { return null; } };
export const words = (d) => `${named(d) ?? 'An extension'}: ${Object.keys(d?.files ?? {}).join(', ')}`;
export const size = (d) => `${Object.keys(d?.files ?? {}).length} files`;

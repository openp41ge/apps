// The extension maker's card (card.html): an extension being made by the person's AI, as its files.
// Its draft is tried on the left, against its own sample data, in a sandbox with no way to the app
// (src/maker.rs's `try`); its files on the right, a preview's changes marked against the draft it
// was written from. Accepting a draft installs it (src/maker.rs), as discarding drops it, in the
// row along the bottom, as every document's.
import { ask } from '/_app/1/ask.js';
import { card, row } from '/_app/1/card.js';

const at = new URLSearchParams(location.search), DOC = at.get('doc');
const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
// (The maker's own services, which only it is answered: src/extension.rs's extension_call.)
const call = (what, args = null) => window.__TAURI__.core.invoke('extension_call', { what, args });

let now = null, was = null, from = null, picked = 'extension.json';

const bar = row({ draft: DOC, variation: at.get('variation'), act: () => {}, goTo, compare: () => {}, comparing: () => false, ask, openSuggestion: () => {} });
function goTo({ name, doc, variation }) { location.replace(`card.html?${new URLSearchParams({ name, doc, variation })}`); }
function tellState() { bar.update({ zoom: 1, pages: 1, layout: 'single' }); card.state({ zoom: 1, pages: 1, layout: 'single' }); }
card.on('card-ask', (p) => card.answer(p.id, { problem: 'suggestions aren’t for extensions: change it with change_extension, if the user asks' }));

// What it's compared with: if it's a preview, the draft it was written from.
async function compareWith(library) {
  from = null;
  for (const d of library?.documents ?? []) for (const v of d.variations) if (v.preview?.id === DOC) from = v.preview.from;
  was = from ? await card.data(from).catch(() => null) : null;
}

// Each file, marked if it's added, changed or taken out since the draft it was written from.
function marks() {
  const a = now?.files ?? {}, b = was?.files ?? null;
  const paths = [...new Set([...Object.keys(a), ...Object.keys(b ?? {})])].sort();
  return paths.map((p) => ({ path: p, mark: !b ? '' : !(p in b) ? 'added' : !(p in a) ? 'gone' : a[p] !== b[p] ? 'changed' : '' }));
}
function drawList() {
  const all = marks();
  if (!all.some((f) => f.path === picked)) picked = all[0]?.path ?? null;
  $('list').replaceChildren(...all.map(({ path, mark }) => {
    const li = el('li', mark, null);
    li.setAttribute('role', 'option');
    li.setAttribute('aria-selected', String(path === picked));
    li.append(el('span', '', path), el('span', 'said-mark', { added: 'Added', changed: 'Changed', gone: 'Taken out' }[mark] ?? ''));
    li.addEventListener('click', () => { picked = path; drawList(); });
    return li;
  }));
  drawText();
}
// The file picked: a changed one's lines that weren't there before marked, and those taken out.
function drawText() {
  const a = now?.files ?? {}, b = was?.files ?? {};
  const text = $('text');
  if (!picked) return text.replaceChildren();
  if (!(picked in a)) return text.replaceChildren(...(b[picked] ?? '').split('\n').map((l) => el('div', 'line gone', l || ' ')));
  const lines = a[picked].split('\n');
  if (!(picked in b) || b[picked] === a[picked] || !was) return text.replaceChildren(...lines.map((l) => el('div', 'line', l || ' ')));
  const before = b[picked].split('\n'), had = new Set(before), has = new Set(lines);
  const out = [];
  for (const l of before) if (!has.has(l)) out.push(el('div', 'line gone', l || ' '));
  for (const l of lines) out.push(el('div', had.has(l) ? 'line' : 'line added', l || ' '));
  text.replaceChildren(...out);
}

// Tried: its files written where only a sandbox reaches them, its card's page shown with its sample.
async function tryIt() {
  let named = 'Extension';
  try { named = JSON.parse(now.files['extension.json']).name || named; } catch {}
  $('named').textContent = named;
  const said = $('said');
  try {
    const tried = await call('maker_try', { id: DOC });
    said.textContent = tried.problem ? `Not installable: ${tried.problem}` : tried.sample ? 'Tried with its sample data' : 'Tried with no sample data (sample.json)';
    said.classList.toggle('problem', Boolean(tried.problem));
    $('frame').hidden = !tried.url;
    $('empty').hidden = Boolean(tried.url);
    if (tried.url) $('frame').src = tried.url;
    else $('empty').textContent = 'It has no card’s page to try yet.';
  } catch (error) {
    said.textContent = `Not tried: ${error?.message ?? error}`;
    said.classList.add('problem');
  }
}

async function open() {
  try {
    now = await card.data();
    if (!Object.keys(now?.files ?? {}).length) {
      $('frame').hidden = true;
      $('empty').hidden = false;
      $('empty').textContent = 'There’s nothing in this one yet: ask your AI, in a thread, for the kind of card you’d like.';
      return;
    }
    await compareWith(await card.library().catch(() => null));
    drawList();
    await tryIt();
  } catch (error) {
    $('empty').hidden = false;
    $('empty').textContent = `This can’t be shown: ${error?.message ?? error}`;
  }
}
card.on('library-changed', async ({ library }) => { await compareWith(library); drawList(); });
$('finder').addEventListener('click', () => call('maker_finder', { id: DOC }).catch((e) => { $('said').textContent = String(e); }));
// (Back in the app, what's changed in its folder since is a new draft: src/maker.rs's `sync`.)
addEventListener('focus', () => call('maker_sync', { id: DOC }).catch(() => {}));
tellState();
open().then(tellState);

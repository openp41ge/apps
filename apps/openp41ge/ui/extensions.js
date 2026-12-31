// The Extensions tab (extensions.html, the user's choices, 2026-12-31): every extension installed,
// from every storefront (storefront.rs's `installed`), each as its storefront offers it now, so an
// update shows; in a table, and one chosen beside the rest, down a sidebar: updated or removed here,
// or opened in its store, at its page there (bar.html).
import { written } from './written.js';
const { invoke } = window.__TAURI__.core;
const { listen, emitTo } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className ? { className } : {}, text != null ? { textContent: text } : {});
const show = (p, text, problem = false) => { p.textContent = text ?? ''; p.hidden = !text; p.classList.toggle('problem', problem); };

let all = [], chosen = null;
const fresh = (x) => !x.build && !!x.installed && x.installed !== x.version && !x.problem && !x.gone;
const keyOf = (x) => (x.build ? `build:${x.id}` : x.id);
// (One being built in a tab, offered there only: maker.rs's `extension_builds`. Its "store" is the tab.)
const openTab = (x) => emitTo('main', 'tab-show', { key: x.tab });
const builtIn = (x) => `Being built in ${x.tab_name}`;
const when = (ms) => (ms ? new Date(ms).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' }) : '');
function tile(x, size = '') {
  const t = el('div', `tile ${size}`.trim());
  t.setAttribute('aria-hidden', 'true');
  t.append(x.icon ? Object.assign(el('img'), { src: x.icon, alt: '' }) : document.createTextNode((x.name.trim()[0] ?? 'X').toUpperCase()));
  return t;
}
// What's said of its version: an update, or why there can't be one.
function versionNote(x) {
  if (x.build) return x.problem ? [`It can’t move to Made on this Mac as it is: ${x.problem}`, 'problem'] : null;
  if (x.gone) return [`${x.from_name} no longer offers it`, 'problem'];
  if (x.problem) return [`Its update can’t be installed: ${x.problem}`, 'problem'];
  if (fresh(x)) return [`${x.version} ready`, 'new'];
  return null;
}
const openInStore = (x) => emitTo('main', 'store-open', { storefront: x.storefront, folder: x.folder });

// (Only the latest look draws.)
let looks = 0;
async function look() {
  const mine = ++looks;
  const [got, builds] = await Promise.all([
    invoke('storefront', { id: 'installed' }).catch((error) => { show($('said'), String(error), true); return null; }),
    invoke('extension_builds').catch(() => []),
  ]);
  if (mine !== looks || !got) return;
  // (Those with an update first; those being built in tabs last.)
  all = [...[...got.extensions].sort((a, b) => fresh(b) - fresh(a)), ...builds.map((b) => ({ ...b, build: true, from_name: builtIn(b) }))];
  if (chosen && !all.some((x) => keyOf(x) === chosen)) chosen = null;
  drawTable();
  if (chosen) drawChosen(); else showTable();
}

// --- The table -------------------------------------------------------------------------------------
function drawTable() {
  const ready = all.filter(fresh);
  $('banner').hidden = !ready.length;
  if (ready.length) {
    const words = $('banner-words');
    words.replaceChildren(el('b', '', ready.length === 1 ? '1 update ready. ' : `${ready.length} updates ready. `),
      el('span', '', ready.map((x) => `${x.name} ${x.installed} → ${x.version}, from ${x.from_name}`).join('; ') + '.'));
  }
  $('t').hidden = !all.length;
  $('none').hidden = all.length > 0;
  $('rows').replaceChildren(...all.map((x) => {
    const tr = el('tr');
    const th = el('th');
    th.scope = 'row';
    const pick = el('button', 'pick');
    const words = el('span', 'words');
    words.append(el('b', '', x.name), ...(x.summary ? [el('span', 'about', x.summary)] : []));
    pick.append(tile(x), words);
    pick.addEventListener('click', () => choose(keyOf(x)));
    th.append(pick);
    const store = el('td');
    if (x.gone) store.append(el('span', 'dim', x.from_name));
    else {
      const a = el('a', '', x.from_name);
      a.href = '#';
      a.addEventListener('click', (e) => { e.preventDefault(); if (x.build) openTab(x); else openInStore(x); });
      store.append(a);
    }
    const version = el('td');
    version.append(el('div', '', x.build ? `Version ${x.versions[0]?.version ?? 1}` : x.installed ?? x.version));
    const note = versionNote(x);
    if (note) version.append(el('div', note[1], note[0]));
    const end = el('td', 'end');
    if (fresh(x)) end.append(updater(x, 'Update', $('said')));
    else end.append(el('span', 'dim', x.build ? 'This tab only' : x.gone || x.problem ? '' : 'Up to date'));
    tr.append(th, store, version, end);
    return tr;
  }));
}
function showTable() { $('split').hidden = true; $('table').hidden = false; }
// Its update installed, from the storefront it's from.
function updater(x, label, said) {
  const b = el('button', 'button go', label);
  b.addEventListener('click', async () => {
    b.disabled = true;
    show(said);
    try { await invoke('extension_install', { id: x.storefront, folder: x.folder }); await look(); } catch (error) { show(said, String(error), true); b.disabled = false; }
  });
  return b;
}
$('update-all').addEventListener('click', async () => {
  const b = $('update-all');
  b.disabled = true;
  show($('said'));
  const failed = [];
  for (const x of all.filter(fresh)) await invoke('extension_install', { id: x.storefront, folder: x.folder }).catch((error) => failed.push(`${x.name}: ${error}`));
  await look();
  if (failed.length) show($('said'), failed.join(' '), true);
  b.disabled = false;
});

// Every storefront something's installed from, fetched again, for its updates.
$('refresh').addEventListener('click', async () => {
  const b = $('refresh');
  b.disabled = true;
  show($('said'), 'Checking…');
  const fronts = [...new Set(all.filter((x) => !x.gone && x.storefront !== 'local').map((x) => x.storefront))];
  const failed = [];
  for (const id of fronts) await invoke('storefront_refresh', { id }).catch((error) => failed.push(String(error)));
  await look();
  const n = all.filter(fresh).length;
  if (failed.length) show($('said'), failed.join(' '), true);
  else show($('said'), n ? `${n === 1 ? 'An update' : `${n} updates`} to install.` : 'Everything installed is up to date.');
  b.disabled = false;
});
$('stores').addEventListener('click', () => emitTo('main', 'stores-open', {}));

// --- One chosen ------------------------------------------------------------------------------------
const chosenOf = () => all.find((x) => keyOf(x) === chosen);
function choose(key) {
  const first = chosen !== key;
  chosen = key;
  if (first) show($('d-said'));
  drawChosen();
  if (first) $('detail').scrollTo(0, 0);
}
function drawChosen() {
  const x = chosenOf();
  if (!x) return showTable();
  $('table').hidden = true;
  $('split').hidden = false;
  $('side').replaceChildren(...all.map((o) => {
    const b = el('button', 'side');
    b.setAttribute('aria-current', String(keyOf(o) === chosen));
    const words = el('span', 'words');
    words.append(el('b', '', o.name), el('span', 'sub', fresh(o) ? `${o.version} ready` : o.from_name));
    b.append(tile(o, 'small'), words);
    if (fresh(o)) { const d = el('span', 'dot'); d.setAttribute('aria-label', 'An update'); b.append(d); }
    b.addEventListener('click', () => choose(keyOf(o)));
    return b;
  }));
  $('d-tile').replaceWith(Object.assign(tile(x, 'big'), { id: 'd-tile' }));
  $('d-name').textContent = x.name;
  const sub = $('d-sub');
  sub.replaceChildren(document.createTextNode(x.build ? '' : 'From '));
  if (x.build) {
    const a = el('a', '', builtIn(x));
    a.href = '#';
    a.addEventListener('click', (e) => { e.preventDefault(); openTab(x); });
    sub.append(a, ` · Version ${x.versions[0]?.version ?? 1}`);
  } else if (x.gone) sub.append(x.from_name);
  else {
    const a = el('a', '', x.from_name);
    a.href = '#';
    a.addEventListener('click', (e) => { e.preventDefault(); openInStore(x); });
    sub.append(a);
  }
  if (!x.build) sub.append([x.publisher, `Version ${x.installed ?? x.version}`].filter(Boolean).map((s) => ` · ${s}`).join(''));
  const up = $('d-update');
  up.hidden = !fresh(x);
  if (fresh(x)) up.replaceWith(Object.assign(updater(x, `Update to ${x.version}`, $('d-said')), { id: 'd-update' }));
  const note = versionNote(x);
  $('d-state').hidden = !note || note[1] !== 'problem';
  if (note) $('d-state').textContent = note[0];
  $('d-about').replaceChildren(x.about ? written(x.about, () => {}) : document.createTextNode(x.summary || 'It says nothing of itself.'));
  $('d-asks').textContent = x.asks?.length ? x.asks.join(', ') : 'Nothing beyond its own cards.';
  $('d-store').hidden = !!x.gone;
  $('d-store').textContent = x.build ? 'Open Tab' : 'Open in Store';
  $('d-share').hidden = !x.build;
  $('d-share').disabled = !!x.problem;
  $('d-remove').textContent = 'Remove…';
  $('d-about-box').hidden = !!x.build;
  $('d-versions-box').hidden = !x.build;
  if (x.build) $('d-versions').replaceChildren(...x.versions.map((v, i) => versionRow(x, v, i === 0)));
}
// A version of one being built: what changed, and when; the newest is what its cards show, the rest
// can be gone back to (kept as a new version, so nothing's lost).
function versionRow(x, v, newest) {
  const row = el('div', 'item');
  const words = el('div', 'words');
  words.append(el('b', '', `Version ${v.version}`), el('div', 'about', v.why || 'Changed'));
  row.append(words, el('span', 'when', when(v.at)));
  if (newest) row.append(el('span', 'state', 'Showing now'));
  else {
    const b = el('button', 'button', 'Go Back to This');
    b.addEventListener('click', async () => {
      b.disabled = true;
      show($('d-said'));
      try { await invoke('extension_build_restore', { tab: x.tab, id: x.id, version: v.version }); await look(); } catch (error) { show($('d-said'), String(error), true); b.disabled = false; }
    });
    row.append(b);
  }
  return row;
}
$('back').addEventListener('click', () => { chosen = null; showTable(); });
$('d-store').addEventListener('click', () => { const x = chosenOf(); if (x?.build) openTab(x); else if (x) openInStore(x); });
$('d-share').addEventListener('click', async () => {
  const x = chosenOf();
  if (!x?.build) return;
  try { if (await invoke('extension_share', { tab: x.tab, kind: x.kind })) { chosen = x.id; await look(); } } catch (error) { show($('d-said'), String(error), true); }
});
$('d-remove').addEventListener('click', async () => {
  const x = chosenOf();
  if (!x) return;
  try { if (await invoke(x.build ? 'extension_build_remove' : 'extension_remove', x.build ? { tab: x.tab, id: x.id } : { id: x.id })) await look(); } catch (error) { show($('d-said'), String(error), true); }
});
listen('extensions-changed', look);
listen('storefronts-changed', look);
look();

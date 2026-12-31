// The Stores tab (stores.html, the user's choices, 2026-12-31): every storefront registered
// (storefront.rs's `storefronts`), "Made on this Mac" first, in a table; one chosen, the rest down a
// sidebar beside it, with what's in it, its address to change and it to remove. Each opens in a
// store tab of its own (store.html?front=<id>, bar.html's openStore). One's added by its address.
const { invoke } = window.__TAURI__.core;
const { listen, emitTo } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className ? { className } : {}, text != null ? { textContent: text } : {});
const show = (p, text, problem = false) => { p.textContent = text ?? ''; p.hidden = !text; p.classList.toggle('problem', problem); };
const openFront = (id, folder) => emitTo('main', 'store-open', folder ? { storefront: id, folder } : { storefront: id });

// (A folder's address as file://, as it can be given: the user's choice, 2026-12-31.)
const addressOf = (from) => (from?.startsWith('/') ? `file://${encodeURI(from)}` : from ?? '');
const NEW_TAB = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/></svg>';
const own = (f) => f.builtin || f.local;
const kindOf = (f) => (f.local ? 'On this Mac' : f.builtin ? 'Built in' : 'Added');
const aboutOf = (f) => (f.local ? 'Kinds of card your AI has made for you, kept on this Mac.' : [f.summary, f.publisher && `From ${f.publisher}.`].filter(Boolean).join(' '));
// A storefront's tile: openp41ge's own its 41, this Mac's an M, the rest their first letter.
function tile(f, size = '') {
  const t = el('div', `tile ${size}`.trim());
  t.setAttribute('aria-hidden', 'true');
  if (f.builtin && !f.local) { t.classList.add('ours'); t.textContent = '41'; }
  else { if (f.local) t.classList.add('here'); t.textContent = (f.name?.trim()[0] ?? 'S').toUpperCase(); }
  return t;
}
const fresh = (x) => !!x.installed && x.installed !== x.version && !x.problem && !x.gone;

let fronts = [], installed = [], chosen = null;
// (Only the latest look draws.)
let looks = 0;
async function look() {
  const mine = ++looks;
  const [all, got] = await Promise.all([
    invoke('storefronts').catch((error) => { show($('said'), String(error), true); return []; }),
    invoke('storefront', { id: 'installed' }).catch(() => ({ extensions: [] })),
  ]);
  if (mine !== looks) return;
  fronts = all;
  installed = got.extensions ?? [];
  if (chosen && !fronts.some((f) => f.id === chosen)) chosen = null;
  drawTable();
  if (adding) drawNew(); else if (chosen) await drawChosen(); else showTable();
}
const fromIt = (f) => installed.filter((x) => x.storefront === f.id);

// --- The table -------------------------------------------------------------------------------------
function drawTable() {
  $('rows').replaceChildren(...fronts.map((f) => {
    const tr = el('tr');
    const th = el('th');
    th.scope = 'row';
    const pick = el('button', 'pick');
    const words = el('span', 'words');
    words.append(el('b', '', f.name), el('span', 'about', aboutOf(f)));
    pick.append(tile(f), words);
    pick.addEventListener('click', () => choose(f.id));
    th.append(pick);
    const address = own(f) ? el('td', 'dim', '—') : el('td', 'mono', addressOf(f.from) || 'Its address isn’t known');
    const mine = fromIt(f), updates = mine.filter(fresh).length;
    const up = el('td', updates ? '' : 'dim');
    if (updates) up.append(el('span', 'chip', updates === 1 ? '1 update' : `${updates} updates`)); else up.textContent = 'Up to date';
    const go = el('td', 'end');
    const open = el('button', 'icon-button');
    open.setAttribute('aria-label', `Open ${f.name} in a new tab`);
    open.innerHTML = NEW_TAB;
    open.addEventListener('click', () => openFront(f.id));
    go.append(open);
    tr.append(th, el('td', 'dim', kindOf(f)), address, el('td', '', String(mine.length)), up, go);
    return tr;
  }));
}
function showTable() { $('split').hidden = true; $('table').hidden = false; }

// A storefront added (the user's choice, 2026-12-31): the sidebar, and beside it a page of
// skeletons of the store to come, all but its address, whose check adds it, and shows it.
let adding = false;
function startAdding() {
  adding = true;
  chosen = null;
  $('address').value = '';
  show($('add-said'), ADD_NOTE);
  drawNew();
  $('address').focus();
}
function drawNew() {
  $('table').hidden = true;
  $('split').hidden = false;
  $('shown').hidden = true;
  $('new').hidden = false;
  drawSide();
}
const ADD_NOTE = $('add-said').textContent;
$('add').addEventListener('click', startAdding);
$('add-field').addEventListener('mousedown', (e) => { if (e.target !== $('address')) { e.preventDefault(); $('address').focus(); } });
async function add() {
  const from = $('address').value.trim();
  if (!from) return $('address').focus();
  $('add-go').disabled = $('address').disabled = true;
  show($('add-said'), 'Downloading it…');
  try {
    const made = await invoke('storefront_add', { from });
    adding = false;
    chosen = made.id;
    $('d-from').dataset.fresh = '1';
    await look();
  } catch (error) {
    show($('add-said'), String(error), true);
  } finally { $('add-go').disabled = $('address').disabled = false; }
}
$('add-go').addEventListener('click', add);
$('address').addEventListener('keydown', (e) => { if (e.key === 'Enter') add(); if (e.key === 'Escape') { adding = false; showTable(); } });

// Every storefront fetched again, for its updates (this Mac's has none to fetch).
$('refresh').addEventListener('click', async () => {
  const b = $('refresh');
  b.disabled = true;
  show($('said'), 'Checking…');
  const failed = [];
  for (const f of fronts.filter((f) => !f.local)) await invoke('storefront_refresh', { id: f.id }).catch((error) => failed.push(`${f.name}: ${error}`));
  await look();
  const n = installed.filter(fresh).length;
  if (failed.length) show($('said'), failed.join(' '), true);
  else show($('said'), n ? `${n === 1 ? 'An update' : `${n} updates`} to install.` : 'Everything installed is up to date.');
  b.disabled = false;
});

// --- One chosen ------------------------------------------------------------------------------------
const chosenOf = () => fronts.find((f) => f.id === chosen);
async function choose(id) {
  adding = false;
  const first = chosen !== id;
  chosen = id;
  if (first) { show($('d-foot-said')); $('d-from').dataset.fresh = '1'; }
  await drawChosen();
  if (first) $('detail').scrollTo(0, 0);
}
function drawSide() {
  $('side-add').setAttribute('aria-current', String(adding));
  $('side').replaceChildren(...fronts.map((f) => {
    const b = el('button', 'side');
    b.setAttribute('aria-current', String(f.id === chosen));
    const words = el('span', 'words');
    words.append(el('b', '', f.name), el('span', 'sub', kindOf(f)));
    b.append(tile(f, 'small'), words);
    if (fromIt(f).some(fresh)) { const d = el('span', 'dot'); d.setAttribute('aria-label', 'An update'); b.append(d); }
    b.addEventListener('click', () => choose(f.id));
    return b;
  }));
}
// What's in it: each extension, and installing or updating it from here.
async function drawChosen() {
  const f = chosenOf();
  if (!f) return showTable();
  $('table').hidden = true;
  $('split').hidden = false;
  $('new').hidden = true;
  $('shown').hidden = false;
  drawSide();
  $('d-tile').replaceWith(Object.assign(tile(f, 'big'), { id: 'd-tile' }));
  $('d-name').textContent = f.name;
  $('d-about').textContent = aboutOf(f);
  // (Its address, changed as one is typed in to add it; this Mac's and openp41ge's have none.)
  $('d-address').hidden = own(f);
  $('d-remove').hidden = own(f);
  $('d-own').hidden = !own(f);
  $('d-own').textContent = f.local ? 'Kept on this Mac, so it has no address, and can’t be removed.' : 'Comes with openp41ge, and updates with it, so it has no address and can’t be removed.';
  if ($('d-from').dataset.fresh || document.activeElement !== $('d-from')) { $('d-from').value = addressOf(f.from); delete $('d-from').dataset.fresh; }
  changed();
  const got = await invoke('storefront', { id: f.id }).catch((error) => ({ error: String(error) }));
  if (chosen !== f.id) return;
  if (got.error) return $('d-list').replaceChildren(el('div', 'box quiet', got.error));
  const offered = got.extensions ?? [];
  $('d-list').replaceChildren(...(offered.length ? offered.map((x) => item(f, x)) : [el('div', 'box quiet', f.local ? 'Nothing’s been made on this Mac yet. Ask your AI, in a thread, for a kind of card.' : 'It offers no extensions yet.')]));
}
function item(f, x) {
  const row = el('div', 'item');
  const t = el('div', 'tile');
  t.setAttribute('aria-hidden', 'true');
  t.append(x.icon ? Object.assign(el('img'), { src: x.icon, alt: '' }) : document.createTextNode((x.name.trim()[0] ?? 'X').toUpperCase()));
  const words = el('div', 'words');
  words.append(el('b', '', x.name), ...(x.summary ? [el('div', 'about', x.summary)] : []));
  row.append(t, words);
  const act = (label) => {
    const b = el('button', 'button go', label);
    b.addEventListener('click', async () => {
      b.disabled = true;
      show($('d-foot-said'));
      try { await invoke('extension_install', { id: f.id, folder: x.folder }); await look(); } catch (error) { show($('d-foot-said'), String(error), true); b.disabled = false; }
    });
    return b;
  };
  if (x.elsewhere) row.append(el('span', 'state', 'Installed from another store'));
  else if (!x.installed && x.problem) row.append(el('span', 'state problem', `Can’t be installed: ${x.problem}`));
  else if (!x.installed) row.append(act('Install'));
  else if (x.installed !== x.version && x.problem) row.append(el('span', 'state problem', `${x.installed} installed · Its update can’t be installed: ${x.problem}`));
  else if (x.installed !== x.version) row.append(el('span', 'state', `${x.installed} installed`), act(`Update to ${x.version}`));
  else row.append(el('span', 'state', `Installed · ${x.installed}`));
  // (Its page in the store, in the store's tab.)
  const page = el('button', 'icon-button');
  page.setAttribute('aria-label', `Open ${x.name} in ${f.name}’s tab`);
  page.innerHTML = NEW_TAB;
  page.addEventListener('click', () => openFront(f.id, x.folder));
  row.append(page);
  return row;
}
$('back').addEventListener('click', () => { chosen = null; adding = false; showTable(); });
$('side-add').addEventListener('click', startAdding);
$('d-open').addEventListener('click', () => chosen && openFront(chosen));

// Its address changed (its check shows once it is), and it downloaded again from there.
const NOTE = $('d-said').textContent;
const changed = () => { const f = chosenOf(); $('d-go').hidden = !f || !$('d-from').value.trim() || $('d-from').value.trim() === addressOf(f.from); };
$('d-from').addEventListener('input', changed);
$('d-field').addEventListener('mousedown', (e) => { if (e.target !== $('d-from')) { e.preventDefault(); $('d-from').focus(); } });
async function readdress() {
  const f = chosenOf();
  if (!f || $('d-go').hidden) return;
  $('d-go').disabled = $('d-from').disabled = true;
  show($('d-said'), 'Downloading it from there…');
  try {
    await invoke('storefront_readdress', { id: f.id, from: $('d-from').value.trim() });
    $('d-from').dataset.fresh = '1';
    await look();
    show($('d-said'), 'It’s downloaded from its new address.');
  } catch (error) { show($('d-said'), String(error), true); }
  finally { $('d-go').disabled = $('d-from').disabled = false; }
}
$('d-go').addEventListener('click', readdress);
$('d-from').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') readdress();
  if (e.key === 'Escape') { $('d-from').value = addressOf(chosenOf()?.from); changed(); show($('d-said'), NOTE); }
});
$('d-remove').addEventListener('click', async () => {
  try { if (await invoke('storefront_remove', { id: chosen })) { chosen = null; await look(); } } catch (error) { show($('d-foot-said'), String(error), true); }
});
listen('storefronts-changed', look);
listen('extensions-changed', look);
look();

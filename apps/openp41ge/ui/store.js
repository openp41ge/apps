// A store's tab (store.html?front=<id>): one storefront registered (storefront.rs), its extensions as
// tiles; one opened, its store page, to install, update or remove it. What it says is the app's,
// from each extension's manifest and store.json; only the banner is the extension's own, sandboxed.
// The tab is named as its storefront names itself (the user's choice, 2026-12-29), and is that
// storefront's only, never switched to another (the user's choice, 2026-12-31: the Stores tab,
// stores.html, lists them, each opened in a tab of its own; "Made on this Mac" one of them).
import { written } from './written.js';

const { invoke } = window.__TAURI__.core;
const { listen, emitTo } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className ? { className } : {}, text != null ? { textContent: text } : {});

const showing = new URLSearchParams(location.search).get('front') || 'openp41ge';
let front = null, shown = '', opened = null;
const say = (id, text, problem = false) => { const p = $(id); if (!p) return; p.textContent = text ?? ''; p.hidden = !text; p.classList.toggle('problem', problem); };

// What a tile says of one: installed, an update, not installed, or why it can't be.
function state(x) {
  if (x.problem) return ['It can’t be installed: ' + x.problem, false];
  if (x.elsewhere) return ['Installed from another storefront', false];
  if (x.installed && x.installed !== x.version) return [`Update to ${x.version} · ${x.installed} installed`, true];
  if (x.installed) return [`Installed · ${x.version}`, false];
  return [`${x.version}`, false];
}

// (Only the latest look draws: one started before another, such as a refresh's, finishing after it,
// would show what was asked for before.)
let looks = 0;
async function look() {
  const mine = ++looks;
  const got = await invoke('storefront', { id: showing }).catch(() => null);
  if (mine !== looks) return;
  // (One removed: its tab closes, bar.html.)
  if (!got) { const all = await invoke('storefronts').catch(() => null); if (all && !all.some((f) => f.id === showing)) emitTo('main', 'store-gone', { storefront: showing }); return; }
  front = got;
  // (Drawn again only if something's changed.)
  const now = JSON.stringify(front);
  if (now === shown) return;
  shown = now;
  document.title = front.name;
  emitTo('main', 'store-shown', { storefront: showing, name: front.name });
  $('name').textContent = front.name;
  $('summary').textContent = [front.summary, front.publisher && `From ${front.publisher}.`].filter(Boolean).join(' ');
  $('back').textContent = `‹ ${front.name}`;
  $('front-actions').hidden = showing === 'local';
  $('front-remove').hidden = front.builtin;
  $('tiles').replaceChildren(...front.extensions.map((x) => {
    const tile = el('button', 'tile');
    if (x.icon) tile.append(Object.assign(el('img'), { src: x.icon, alt: '' }));
    const words = el('div');
    const [line, fresh] = state(x);
    words.append(el('b', '', x.name), el('span', '', x.summary), el('span', 'state' + (fresh ? ' new' : ''), line));
    if (x.from_name) words.append(el('span', 'state', `From ${x.from_name}`));
    tile.append(words);
    tile.addEventListener('click', () => open(x.folder));
    return tile;
  }));
  if (!front.extensions.length) $('tiles').replaceChildren(el('p', 'hint', showing === 'local' ? 'Nothing’s been made here yet.' : 'There’s nothing in this storefront yet.'));
  if (opened) open(opened, false);
}

// --- Adding a storefront, and the one shown's own ------------------------------------------------------

$('refresh').addEventListener('click', async () => {
  say('front-said', 'Looking for what’s new…');
  try { await invoke('storefront_refresh', { id: showing }); await look(); const n = front.extensions.filter((x) => x.installed && !x.elsewhere && x.installed !== x.version).length; say('front-said', n ? `${n === 1 ? 'An update' : `${n} updates`} to install.` : 'Everything installed from it is up to date.'); } catch (error) { say('front-said', String(error), true); }
});
$('front-remove').addEventListener('click', async () => {
  try { if (await invoke('storefront_remove', { id: showing })) emitTo('main', 'store-gone', { storefront: showing }); } catch (error) { say('front-said', String(error), true); }
});

// --- One extension's page --------------------------------------------------------------------------

// Its banner from the page's top, the way back over it, a third of the page's height between 200 and
// 360 points and the way back's row more (the user's choice, 2026-12-29: taller, taking the room that
// row had), hidden out of sight so it stops drawing; then its name, who publishes it, what can be done
// with it, its about and what it asks for.
const banner = $('banner');
const BACK_ROW = 60;
const size = () => { banner.style.height = `${Math.round(Math.min(360, Math.max(200, innerHeight / 3)) + BACK_ROW)}px`; };
addEventListener('resize', size);
size();
new IntersectionObserver(([e]) => { banner.style.visibility = e.isIntersecting ? '' : 'hidden'; }).observe(banner);
function open(folder, fresh = true) {
  const x = front?.extensions.find((e) => e.folder === folder);
  if (!x) return closeOne();
  opened = folder;
  banner.hidden = !x.banner;
  $('one').classList.toggle('bare', !x.banner);
  if (x.banner && banner.getAttribute('src') !== x.banner) { banner.setAttribute('aria-label', `${x.name}, shown in use`); banner.src = x.banner; }
  const head = el('div', 'head');
  if (x.icon) head.append(Object.assign(el('img'), { src: x.icon, alt: '' }));
  const words = el('div');
  words.append(el('h1', '', x.name), el('div', 'who', [x.publisher && `From ${x.publisher}`, `Version ${x.version}`, x.tags.length && x.tags.join(', ')].filter(Boolean).join(' · ')));
  head.append(words, doing(x));
  const under = $('under');
  under.replaceChildren(head, Object.assign(el('p', 'said', ''), { id: 'one-said', hidden: true }));
  if (x.problem) say('one-said', `It can’t be installed: ${x.problem}`, true);
  if (x.about) under.append(written(x.about, () => {}));
  under.append(el('div', 'asks', x.asks.length ? `It asks for: ${x.asks.join(', ')}.` : 'It asks for nothing beyond its own cards.'));
  $('all').hidden = true;
  $('one').hidden = false;
  if (fresh) scrollTo(0, 0);
}
// What can be done with it: Install; or Update, if there's a newer version, and Remove.
function doing(x) {
  const box = el('div', 'doing');
  const act = (label, what) => {
    const b = el('button', 'button', label);
    b.addEventListener('click', async () => {
      for (const o of box.querySelectorAll('button')) o.disabled = true;
      say('one-said');
      try { await what(); await look(); } catch (error) { say('one-said', String(error), true); for (const o of box.querySelectorAll('button')) o.disabled = false; }
    });
    return b;
  };
  const install = () => invoke('extension_install', { id: x.storefront ?? showing, folder: x.folder });
  if (x.problem && !x.installed) return box;
  if (x.elsewhere) { box.append(el('span', 'who', 'Installed from another storefront')); return box; }
  if (!x.installed) box.append(act('Install', install));
  else {
    if (x.installed !== x.version && !x.problem && !x.gone) box.append(act(`Update to ${x.version}`, install));
    else box.append(el('span', 'who', 'Installed'));
    box.append(act('Remove…', () => invoke('extension_remove', { id: x.id })));
  }
  return box;
}
function closeOne() {
  opened = null;
  banner.removeAttribute('src');
  $('one').hidden = true;
  $('all').hidden = false;
}
$('back').addEventListener('click', closeOne);

listen('storefronts-changed', look);
listen('extensions-changed', look);
// One extension's page in it (the Extensions tab's Open in Store, through bar.html): asked for as
// this page starts too, should it have been opened for it.
listen('store-show', async ({ payload }) => {
  if (!payload?.folder) return;
  await look();
  open(payload.folder);
});
emitTo('main', 'store-show-ask', { storefront: showing });
// (The first run's welcome, until it's put away.)
invoke('store_welcome').then((shown) => { $('welcome').hidden = !shown || showing !== 'openp41ge'; }, () => {});
$('welcome-done').addEventListener('click', async () => { $('welcome').hidden = true; await invoke('store_welcomed').catch(() => {}); });
addEventListener('focus', look);
look();
// (Nothing dropped here opens in its place.)
addEventListener('dragover', (event) => { event.preventDefault(); event.dataTransfer.dropEffect = 'none'; });

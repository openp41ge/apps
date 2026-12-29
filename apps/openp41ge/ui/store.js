// The store's tab (store.html): the storefront's extensions, and each one's store page. What it says
// is the app's, from each extension's manifest and store.json (extension.rs's `extension_store`);
// only the banner is the extension's own, sandboxed.
import { written } from './written.js';

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className ? { className } : {}, text != null ? { textContent: text } : {});

let front = null, shown = '';
async function look() {
  front = await invoke('storefront').catch(() => null);
  if (!front) return;
  const stores = (await Promise.all(front.extensions.map((id) => invoke('extension_store', { id }).catch(() => null)))).filter(Boolean);
  // (Drawn again only if something's changed.)
  const now = JSON.stringify([front, stores]);
  if (now === shown) return;
  shown = now;
  document.title = front.name;
  $('name').textContent = front.name;
  $('summary').textContent = [front.summary, front.publisher && `From ${front.publisher}.`].filter(Boolean).join(' ');
  $('back').textContent = `‹ ${front.name}`;
  $('tiles').replaceChildren(...stores.map((store) => {
    const tile = el('button', 'tile');
    if (store.icon) tile.append(Object.assign(el('img'), { src: store.icon, alt: '' }));
    const words = el('div');
    words.append(el('b', '', store.name), el('span', '', store.summary), el('span', 'state', `Installed · ${store.version}`));
    tile.append(words);
    tile.addEventListener('click', () => open(store));
    return tile;
  }));
}

// One extension's page: its banner from the page's top, the way back over it, a third of the page's
// height between 200 and 360 points and the way back's row more (the user's choice, 2026-12-29:
// taller, taking the room that row had), hidden out of sight so it stops drawing; then its name,
// who publishes it, its about and what it asks for.
const banner = $('banner');
const BACK_ROW = 60;
const size = () => { banner.style.height = `${Math.round(Math.min(360, Math.max(200, innerHeight / 3)) + BACK_ROW)}px`; };
addEventListener('resize', size);
size();
new IntersectionObserver(([e]) => { banner.style.visibility = e.isIntersecting ? '' : 'hidden'; }).observe(banner);
function open(store) {
  banner.hidden = !store.banner;
  if (store.banner) { banner.setAttribute('aria-label', `${store.name}, shown in use`); banner.src = store.banner; }
  const head = el('div', 'head');
  if (store.icon) head.append(Object.assign(el('img'), { src: store.icon, alt: '' }));
  const words = el('div');
  words.append(el('h1', '', store.name), el('div', 'who', [store.publisher && `From ${store.publisher}`, `Version ${store.version}`, store.tags.length && store.tags.join(', ')].filter(Boolean).join(' · ')));
  head.append(words, el('span', 'who', 'Installed'));
  const under = $('under');
  under.replaceChildren(head);
  if (store.about) under.append(written(store.about, () => {}));
  under.append(el('div', 'asks', store.asks.length ? `It asks for: ${store.asks.join(', ')}.` : 'It asks for nothing beyond its own cards.'));
  $('all').hidden = true;
  $('one').hidden = false;
  scrollTo(0, 0);
}
$('back').addEventListener('click', () => {
  banner.removeAttribute('src');
  $('one').hidden = true;
  $('all').hidden = false;
});

addEventListener('focus', look);
look();
// (Nothing dropped here opens in its place.)
addEventListener('dragover', (event) => { event.preventDefault(); event.dataTransfer.dropEffect = 'none'; });

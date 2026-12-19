// What Home, a new web card (home.html), a card's head (head.html) and Settings (settings.html) share: the search engines, and
// sites' icons.
const ENGINES = [
  { id: 'duckduckgo', name: 'DuckDuckGo', home: 'https://duckduckgo.com', q: 'https://duckduckgo.com/?q=' },
  { id: 'google', name: 'Google', home: 'https://www.google.com', q: 'https://www.google.com/search?q=' },
  { id: 'bing', name: 'Bing', home: 'https://www.bing.com', q: 'https://www.bing.com/search?q=' },
  { id: 'brave', name: 'Brave Search', home: 'https://search.brave.com', q: 'https://search.brave.com/search?q=' },
  { id: 'kagi', name: 'Kagi', home: 'https://kagi.com', q: 'https://kagi.com/search?q=' },
  { id: 'ecosia', name: 'Ecosia', home: 'https://www.ecosia.org', q: 'https://www.ecosia.org/search?q=' },
  { id: 'startpage', name: 'Startpage', home: 'https://www.startpage.com', q: 'https://www.startpage.com/do/search?q=' },
  { id: 'wikipedia', name: 'Wikipedia', home: 'https://en.wikipedia.org', q: 'https://en.wikipedia.org/w/index.php?search=' },
];

// Each site's icon, downloaded by the app once and kept on this Mac (every new card shares them).
const ICONS_KEY = 'site-icons';
const icons = JSON.parse(localStorage.getItem(ICONS_KEY) || '{}');
const asking = new Map();
function iconOf(url) {
  const site = new URL(url).origin;
  if (site in icons) return Promise.resolve(icons[site]);
  if (!asking.has(site)) asking.set(site, window.__TAURI__.core.invoke('site_icon', { url }).catch(() => null).then((icon) => {
    icons[site] = icon;
    try { localStorage.setItem(ICONS_KEY, JSON.stringify(icons)); } catch {}
    return icon;
  }));
  return asking.get(site);
}

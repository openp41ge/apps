// Our own tooltips, in place of macOS's (the user's choice, 2026-12-19: those came late, plain, and
// partly out of sight): anything with a title, set anywhere, says it after a moment's hover, and
// the next one pointed at says its own at once, as macOS does. A card's head is a page only as tall
// as its row, so a page draws none itself: it tells the window's page (bar.html) what to say and
// where, as shares of its own size (however it's scaled), and the overlay draws it over the cards.
(() => {
  const DELAY = 450, WARM = 400;
  const label = window.__TAURI_INTERNALS__?.metadata?.currentWebview?.label;
  if (!label) return;
  let target = null, text = '', timer = null, shown = false, closedAt = 0, at = [0, 0];
  const tell = (what) => window.__TAURI__.event.emitTo('main', 'tip', { view: label, ...what });

  // What's under the pointer with something to say. Its title is moved to `data-tip`, or macOS's
  // own would show too; a button with no words keeps it as its name.
  function tipOf(node) {
    for (let el = node instanceof Element ? node : node?.parentElement; el && el !== document.body; el = el.parentElement) {
      if (el.hasAttribute('title')) {
        const says = el.getAttribute('title');
        el.removeAttribute('title');
        if (says) el.dataset.tip = says; else delete el.dataset.tip;
        if (says && !el.textContent.trim() && (!el.hasAttribute('aria-label') || 'tipNamed' in el.dataset)) { el.setAttribute('aria-label', says); el.dataset.tipNamed = ''; }
      }
      // (Nothing to add where it only repeats the words there, all of them showing.)
      if (el.dataset.tip) return el.dataset.tip === el.textContent.trim() && el.scrollWidth <= el.clientWidth ? null : el;
    }
    return null;
  }
  function show() {
    // (Drawn again while it was pointed at: what's there now.)
    if (!target?.isConnected) target = tipOf(document.elementFromPoint(...at));
    if (!target) return hide();
    text = target.dataset.tip;
    const r = target.getBoundingClientRect();
    shown = true;
    tell({ text, box: [r.left / innerWidth, r.top / innerHeight, r.right / innerWidth, r.bottom / innerHeight] });
  }
  function hide() {
    clearTimeout(timer);
    if (shown) { closedAt = Date.now(); tell({ text: null }); }
    shown = false;
    target = null;
    text = '';
  }
  function over(event) {
    at = [event.clientX, event.clientY];
    if (event.type === 'pointermove' && target?.isConnected && !target.hasAttribute('title')) return;
    const next = event.buttons ? null : tipOf(event.target);
    if (next && next === target && next.dataset.tip === text) return;
    // (The same one, drawn again.)
    if (next && target && !target.isConnected && next.dataset.tip === text) { target = next; return; }
    if (!next && !target) return;
    const warm = shown || Date.now() - closedAt < WARM;
    hide();
    if (!next) return;
    target = next;
    text = next.dataset.tip;
    timer = setTimeout(show, warm ? 0 : DELAY);
  }
  document.addEventListener('pointerover', over);
  document.addEventListener('pointermove', over);
  document.addEventListener('pointerout', (event) => { if (!event.relatedTarget) hide(); });
  for (const type of ['pointerdown', 'keydown', 'wheel', 'scroll']) addEventListener(type, hide, { capture: true, passive: true });
  // The window's page found the pointer gone from it (a page isn't always told).
  window.__TAURI__.event.listen('tip-gone', () => { shown = false; hide(); });
})();

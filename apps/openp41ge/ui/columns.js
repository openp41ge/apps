// (Brought from SmartDoc, the Electron app, 2026-12-19, for an app's home screen in its card.)
// Home's columns, as the Finder's column view (the user's choice, 2026-11-26): each choice adds the
// next column on the right (a folder's contents, or what's inside an item: a document's variations,
// a variation's drafts), with no limit, the row of them scrolling sideways. A choice in an earlier
// column takes away the columns after it and adds its own. A new column fades and slides in from
// the right, and
// the row scrolls to show it; the columns that go fade and slide out, one after another from the
// right (the user's choice).
//
// A subfolder's column is stacked (`stack`, the user's choice, 2026-11-27): it lies over the column
// before it, starting just after that column's title, so the titles along the top are breadcrumbs
// (DOCUMENTS › PERSONAL › OTHER). What shows of the column underneath stays there to use, faded,
// and fading out towards the column over it (the user's choice: to go back up quickly). Only
// folders stack: what's inside an item (variations, drafts) comes beside them, as before. A click
// anywhere in a covered column (or Left from a column over it) goes back to it: `onCrumb(key)`. The
// stacked column's background is `--column-stack-bg` (the page's).
//
// Only what's on screen is drawn or moved (the user's choice, as a virtual list): a column off to
// either side isn't rendered (`column-offscreen`, watched by an IntersectionObserver), and one going
// that isn't in view simply goes.
//
// Each app draws its own columns and rows; this only places them. `show(columns)` takes the columns
// from the left, each { key, el, stack, tint }: a column whose key is where it was stays (the same element, or
// a new one drawn in its place, with no animation); from the first that differs, each is new. It
// gives the row of columns, `el`, to put in the page. `el.leave(from)` takes away the columns from
// that index on, as a choice in an earlier column does, resolving once they've gone.
//
// Arrow keys: Up and Down move between the rows of a column (`rows`, a selector), choosing the row as
// a click would if it leads to another column (`chooses(row)`; not one that opens a tab, the end of a
// chain); Left and Right go to the column either side, onto its chosen row (aria-pressed) or its first.

const STYLE = `
.column-browser { position: relative; display: flex; align-items: stretch; gap: var(--column-gap, 10px); height: 100%; box-sizing: border-box; overflow-x: auto; overflow-y: hidden; padding: 24px 24px 0; }
/* Each column runs to the bottom edge, what it scrolls going under it, with room at its end to
   scroll its last row clear (the user's choice: it stopped short of the edge). */
.column-browser > * > :last-child { padding-bottom: var(--column-end-space, 24px); }
.column-browser > * { flex: 0 0 var(--column-width, 340px); min-width: 0; min-height: 0; }
/* Off to either side (watched here, not left to content-visibility: auto, which in a page shown
   again could leave a column in view skipped, its rows not taking clicks). */
.column-browser > .column-offscreen { content-visibility: hidden; contain-intrinsic-size: auto var(--column-width, 340px) auto 600px; }
.column-browser > .column-stacked { position: relative; margin-left: calc(var(--stack-at, 0px) - var(--column-width, 340px) - var(--column-gap, 10px)); background: var(--column-stack-bg, var(--window-bg, Canvas)); content-visibility: visible; }
.column-browser > .column-stacked::after { content: ''; position: absolute; top: var(--stack-fade-top, 52px); bottom: 0; right: 100%; width: var(--stack-fade, 56px); background: linear-gradient(to right, transparent, var(--column-stack-bg, var(--window-bg, Canvas))); pointer-events: none; }
/* A column tinted (its tint, in show; the first after the folders, as SmartDoc's variations: the user's choice, to
   tell it apart): a background of its own, fading out towards the top. */
/* (Down to the window's bottom edge, as every column: the user's choice.) */
.column-browser > .column-tinted { background: linear-gradient(to bottom, transparent, var(--column-tint, color-mix(in srgb, currentColor 5%, transparent)) var(--column-tint-fade, 96px)); }
/* The breadcrumbs' chevron, on the column's left edge, level with the titles, half over the gap
   after the title before; it fades in once the column has slid in (the user's choice). */
.column-browser > .column-stacked::before { content: '›'; position: absolute; z-index: 1; left: 0; top: var(--crumb-y, 27px); transform: translate(-50%, -50%); color: var(--muted); font-size: 15px; font-weight: 600; line-height: 1; opacity: 0; transition: opacity 0.16s ease-out; pointer-events: none; }
.column-browser > .column-stacked.crumb-shown::before { opacity: 0.8; }
.column-browser > .column-covered { content-visibility: visible; cursor: pointer; }
.column-browser > .column-covered * { cursor: inherit; }
.column-browser > .column-covered > :not(:first-child) { opacity: 0.45; }
/* Neither it nor its rows light up when pointed at (the user's choice): a click there goes back to it. */
.column-browser > .column-covered > :not(:first-child) * { pointer-events: none; }
.column-browser > .column-covered > :first-child > :not(h2) { visibility: hidden; }
/* (Room inside its clipping for what hangs off its left, as the type button's hover does.) */
.column-browser > .column-covered h2 { flex: 0 1 auto; max-width: var(--crumb-max, 160px); overflow: hidden; white-space: nowrap; cursor: pointer; margin-left: -10px; padding-left: 10px; }
.column-browser > .column-covered h2:hover { color: var(--text); }
.column-browser > .column-leaving { position: absolute; margin: 0; pointer-events: none; content-visibility: visible; }
/* A column's list fades out what scrolls under its top and bottom edges, rather than cutting it off
   (the user's choice, 2026-11-28). At the top always, over 12 px of room of its own above the first
   row, so at rest it fades nothing and the first row is never touched (a fade that came and went as
   it scrolled, and a weak one, showed a line; 24 px looked like an empty row); its first 3 px hide
   everything. At the bottom, only while there's more below (--fade-bottom, set by fades() in
   createColumnBrowser). The scrollbar keeps out of both, its track stopping short of each. */
.column-browser .list {
  /* (Its fade's room overlaps the empty space under the buttons above it, or the title: on top of it,
     it looked like an empty row, a layout bug, the user said.) */
  margin-top: -8px;
  padding-top: 12px;
  mask-image: linear-gradient(to bottom, transparent 0, transparent 3px, #000 12px, #000 calc(100% - var(--fade-bottom, 0px)), transparent calc(100% - var(--fade-bottom, 0px) / 4), transparent 100%);
  transition: --fade-bottom 0.15s ease-out;
}
.column-browser .list::-webkit-scrollbar-track { margin-block: 12px; }
`;
const FADE = 12; // px: how far the bottom fade reaches into a list while there's more below
// (The fades glide in and out: registered once for the page, as a shadow root's stylesheet can't.)
let fadesRegistered = false;
function registerFades() {
  if (fadesRegistered || typeof CSS === 'undefined' || !CSS.registerProperty) return;
  fadesRegistered = true;
  for (const name of ['--fade-bottom']) {
    try {
      CSS.registerProperty({ name, syntax: '<length>', inherits: false, initialValue: '0px' });
    } catch {
      // Registered already (another copy of this file in the page).
    }
  }
}
export function addStyle(css) {
  const style = document.createElement('style');
  style.textContent = css;
  document.head.prepend(style); // (first, so the page's own rules win)
}

const reduced = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

export function createColumnBrowser({ el = document.createElement('div'), className = '', rows = '.row', chooses = () => false, onCrumb = () => {} } = {}) {
  registerFades();
  addStyle(STYLE);
  el.classList.add('column-browser', ...className.split(' ').filter(Boolean));
  let keys = [];
  // The columns in place (not those going).
  const placed = () => [...el.children].filter((child) => !child.classList.contains('column-leaving'));
  // Which are off to either side, a little past the edges, not drawn (see the style).
  const watcher = typeof IntersectionObserver === 'function'
    ? new IntersectionObserver((entries) => {
      for (const entry of entries) entry.target.classList.toggle('column-offscreen', !entry.isIntersecting);
    }, { root: el, rootMargin: '0px 200px' })
    : null;
  const watched = new Set();
  function watchColumns() {
    if (!watcher) return;
    const now = new Set(placed());
    for (const column of watched) {
      if (now.has(column)) continue;
      watcher.unobserve(column);
      column.classList.remove('column-offscreen');
      watched.delete(column);
    }
    for (const column of now) {
      if (watched.has(column)) continue;
      watched.add(column);
      watcher.observe(column);
    }
  }
  const LEAVE_MS = 180;
  const LEAVE_STAGGER = 50;
  // Columns going: those in view fade and slide out where they are, one after another from the
  // right, out of the way of what takes their place; the rest go at once. Gives how many are seen
  // going, and `done`, resolving once they have.
  // A column no longer going: in the row again, as it was.
  function settle(child) {
    child.classList.remove('column-leaving');
    for (const name of ['left', 'top', 'width', 'height']) child.style[name] = '';
  }
  function leaveColumns(going) {
    const view = el.getBoundingClientRect();
    const box = (child) => child.getBoundingClientRect();
    const seen = going.filter((child) => {
      const r = box(child);
      return r.width && r.right > view.left && r.left < view.right;
    });
    const frozen = seen.map((child) => {
      const r = box(child);
      return [child, { left: r.left - view.left + el.scrollLeft, top: r.top - view.top + el.scrollTop, width: r.width, height: r.height }];
    });
    for (const child of going) if (!seen.includes(child)) child.remove();
    if (!frozen.length) return { seen: 0, done: Promise.resolve() };
    const quick = reduced();
    const last = frozen.length - 1;
    const done = frozen.map(([child, at], i) => {
      child.classList.add('column-leaving');
      Object.assign(child.style, { left: `${at.left}px`, top: `${at.top}px`, width: `${at.width}px`, height: `${at.height}px` });
      el.append(child);
      const run = child.animate(quick
        ? [{ opacity: 1 }, { opacity: 0 }]
        : [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateX(-24px)' }], { duration: LEAVE_MS, delay: (last - i) * LEAVE_STAGGER, easing: 'cubic-bezier(0.4, 0, 1, 1)', fill: 'forwards' });
      // Gone once it's out (or a moment after, should its animation not say so), unless it was
      // shown again meanwhile (show takes it back).
      return new Promise((resolve) => {
        const gone = () => {
          if (child.classList.contains('column-leaving')) {
            child.remove();
            settle(child);
            // (Its fade out let go too: held at its end, it would hide the column if it's shown
            // again, as SmartDoc's variations column is, the same element each time.)
            run.cancel();
          }
          resolve();
        };
        run.finished.then(gone, gone);
        setTimeout(gone, LEAVE_MS + (last - i) * LEAVE_STAGGER + 120);
      });
    });
    return { seen: frozen.length, done: Promise.all(done) };
  }
  // From `from` on, taken away (see show).
  el.leave = (from = 0) => {
    const going = placed().slice(from);
    keys = keys.slice(0, from);
    const { done } = leaveColumns(going);
    restack();
    watchColumns();
    return done;
  };

  // Stacked columns over those before them, each starting just after the title of the one before
  // (see the top). Measured against each column's own box, so one sliding in measures as it lands.
  const CRUMB_GAP = 16;
  function restack() {
    const columns = placed();
    columns.forEach((column, i) => {
      column.classList.toggle('column-stacked', i > 0 && column.dataset.stack === 'true');
      column.classList.toggle('column-covered', columns[i + 1]?.dataset.stack === 'true');
    });
    columns.forEach((column, i) => {
      if (!column.classList.contains('column-stacked')) {
        column.classList.remove('crumb-shown');
        return column.style.removeProperty('--stack-at');
      }
      // (One sliding in shows its chevron once it's in place: see show.)
      if (!column.dataset.arriving) column.classList.add('crumb-shown');
      const before = columns[i - 1].querySelector('h2');
      if (!before) return;
      const range = document.createRange();
      range.selectNodeContents(before);
      const end = Math.min(range.getBoundingClientRect().right, before.getBoundingClientRect().right) - columns[i - 1].getBoundingClientRect().left;
      column.style.setProperty('--stack-at', `${Math.max(0, Math.round(end + CRUMB_GAP))}px`);
      const title = column.querySelector('h2');
      if (title) {
        const box = title.getBoundingClientRect();
        column.style.setProperty('--crumb-y', `${Math.round(box.top + box.height / 2 - column.getBoundingClientRect().top)}px`);
      }
    });
  }
  // A click anywhere in a covered column (its title, a row, its empty space): back to that column,
  // the columns over it closing (the user's choice, 2026-11-27), and nothing else (not the row's
  // own click, nor the first column's type, which opens only while it isn't covered).
  el.addEventListener('click', (event) => {
    const columns = placed();
    const column = columns.find((one) => one.classList.contains('column-covered') && one.contains(event.target));
    if (!column) return;
    event.preventDefault();
    event.stopPropagation();
    onCrumb(keys[columns.indexOf(column)]);
  }, true);
  // Each list's bottom fade, as it scrolls or what's in it changes: only with more below.
  const LISTS = '.list';
  const fade = (list) => {
    const below = list.scrollHeight - list.clientHeight - list.scrollTop;
    list.style.setProperty('--fade-bottom', `${below > 1 ? FADE : 0}px`);
  };
  let fading = 0;
  const fades = () => {
    if (fading) return;
    fading = requestAnimationFrame(() => {
      fading = 0;
      for (const list of el.querySelectorAll(LISTS)) fade(list);
    });
  };
  el.addEventListener('scroll', (event) => {
    if (event.target instanceof Element && event.target.matches(LISTS)) fade(event.target);
  }, { capture: true, passive: true });
  if (typeof MutationObserver === 'function') new MutationObserver(fades).observe(el, { childList: true, subtree: true });
  if (typeof window !== 'undefined') window.addEventListener('resize', fades);

  let scrolled = 0;
  let restoring = false;
  el.addEventListener('scroll', () => {
    if (!restoring && el.isConnected) scrolled = el.scrollLeft;
  }, { passive: true });

  function show(columns) {
    const first = !keys.length;
    let fresh = columns.findIndex((column, i) => keys[i] !== column.key);
    if (fresh < 0) fresh = columns.length;
    keys = columns.map((column) => column.key);
    // Those going: from the first that's changed, any not drawn again. (A column drawn anew in its
    // own place, as SmartSpec draws its home, isn't going: it's replaced, at once.)
    const before = placed();
    const kept = new Set(columns.map((column) => column.el));
    const going = before.slice(fresh).filter((child) => !kept.has(child));
    const leaving = first ? { seen: 0 } : leaveColumns(going);
    // Only what changed is put in or taken out, so each column's own scrolling stays.
    columns.forEach((column, i) => {
      // Shown again while it was going: taken back.
      if (column.el.classList.contains('column-leaving')) {
        settle(column.el);
        for (const run of column.el.getAnimations()) run.cancel();
      }
      const at = placed()[i];
      if (at !== column.el) el.insertBefore(column.el, at ?? null);
      column.el.dataset.stack = String(Boolean(column.stack));
      column.el.classList.toggle('column-tinted', Boolean(column.tint));
    });
    for (const child of placed().slice(columns.length)) child.remove();
    // Those about to slide in (see below) show their chevrons once in place.
    if (!first) for (const column of columns.slice(fresh)) column.el.dataset.arriving = 'true';
    restack();
    watchColumns();
    // New columns wait for those going in view to be on their way out.
    const leavingFor = leaving.seen && !reduced() ? LEAVE_MS : 0;
    restoring = true;
    requestAnimationFrame(() => {
      if (el.scrollLeft !== scrolled) el.scrollLeft = scrolled;
      restoring = false;
      scrolled = el.scrollLeft;
      if (!first && fresh < columns.length) reveal();
    });
    if (first || fresh >= columns.length) return el;
    // The new ones fade and slide in from the right (the user's choice, 2026-11-27: they came from the
    // left), one after another, as those going leave.
    columns.slice(fresh).forEach((column, i) => {
      const run = column.el.animate(reduced()
        ? [{ opacity: 0 }, { opacity: 1 }]
        : [{ opacity: 0, transform: 'translateX(24px)' }, { opacity: 1, transform: 'none' }], { duration: 240, delay: leavingFor + i * 50, easing: 'cubic-bezier(0.2, 0, 0, 1)', fill: 'backwards' });
      const landed = () => {
        delete column.el.dataset.arriving;
        if (column.el.classList.contains('column-stacked')) column.el.classList.add('crumb-shown');
      };
      run.finished.then(landed, landed);
    });
    return el;
  }

  // Scrolled so the last column is in view (once it's laid out: called a frame after show).
  function reveal() {
    const last = placed().at(-1);
    if (!last) return;
    const pad = parseFloat(getComputedStyle(el).paddingRight) || 0;
    const right = last.offsetLeft + last.offsetWidth + pad - el.clientWidth;
    if (right > el.scrollLeft) el.scrollTo({ left: right, behavior: reduced() ? 'auto' : 'smooth' });
  }

  const focusRow = (row) => {
    row.focus({ focusVisible: true });
    row.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  };
  const rowsIn = (column) => [...column.querySelectorAll(rows)].filter((row) => !row.closest('[aria-hidden="true"]'));
  el.addEventListener('keydown', (event) => {
    if (!['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.key) || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const row = event.target.closest?.(rows);
    const column = row && placed().find((one) => one.contains(row));
    if (!column) return;
    event.preventDefault();
    if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
      const all = rowsIn(column);
      const at = all.indexOf(row) + (event.key === 'ArrowDown' ? 1 : -1);
      const next = all[at];
      if (!next) return;
      if (!chooses(next)) return focusRow(next);
      const index = placed().indexOf(column);
      next.click();
      // Drawn again: the row at that place in the same column.
      const again = placed()[index];
      return focusRow((again && rowsIn(again)[at]) ?? next);
    }
    const all0 = placed();
    const index = all0.indexOf(column) + (event.key === 'ArrowRight' ? 1 : -1);
    const side = all0[index];
    if (!side) return;
    // Left onto a column under this one: back to it, onto its row for where it led.
    if (side.classList.contains('column-covered')) {
      onCrumb(keys[index]);
      requestAnimationFrame(() => {
        const back = placed()[index];
        const rowsThere = back ? rowsIn(back) : [];
        const to = rowsThere.find((one) => one.getAttribute('aria-pressed') === 'true') ?? rowsThere[0];
        if (to) focusRow(to);
      });
      return;
    }
    const all = rowsIn(side);
    const next = all.find((one) => one.getAttribute('aria-pressed') === 'true') ?? all[0];
    if (next) focusRow(next);
  });

  return { el, show, reveal };
}

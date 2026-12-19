// (Brought from SmartDoc, the Electron app, 2026-12-19, for an app's home screen in its card.)
// Moving things on home by a long press and a drag, the same in every app with folders (the user's
// choice, 2026-11-28: SmartDoc's documents, SmartSpec's domains and schematics, SmartPlan's boards,
// and the folders of each). Held still for a moment, a row lifts (a ring grows round the pointer
// meanwhile, so a click never flashes anything): a copy of it grows a little as it comes up, as
// iOS's lifted items do (the user's choice: it was tilted), and follows the pointer. Over a column,
// the whole column is lit (the user's choice, 2026-11-28: not a line between rows, as the column's
// sort says where it lands, nor the rows passed over, which don't light as pointed at meanwhile);
// over a folder's row, that row is lit, as it goes into it; held there a moment, the folder opens,
// and the drag carries on
// into its column; let go, it moves there. A quick click is still a click (it chooses the row), and
// Escape, or letting go anywhere it can't go, puts it back as it was. It replaced the browser's own
// drag, which started at once, so a row moved when the user meant to click it.
//
// The app marks what it draws: `data-drag="<kind>:<id>"` on a row that can be moved, and
// `data-drop="<place>"` on what it can be dropped on (a folder's row, a column's list: the innermost
// under the pointer that can take what's dragged, so a row that takes only some things, inside a
// list that takes the rest, works for both), with
// `data-drop-opens` on a folder's row, which opens when held over. `watchDrag(root, { layer,
// canDrop, drop, open, onStart, onEnd })`: `canDrop(item, place)` and `drop(item, place)` take the
// item ({ kind, id }) and the place as marked (a string the app reads), `open(place)` opens a folder
// held over, and `onStart(item)` / `onEnd(dropped)` say when a drag begins and ends. `root`: where
// the rows are (in a shadow root too); `layer`: where the copy and the ring go.
import { addStyle } from './columns.js';

const HOLD_MS = 450; // held this long, still, it lifts
const STILL = 5; // px the pointer may wander while it's held
const SHOW_RING = 120; // ms before the ring shows, so a click doesn't flash it
const OPENS_MS = 600; // held over a folder this long, it opens

const STYLE = `
.row-drag-ring { position: fixed; z-index: 1000; width: 34px; height: 34px; margin: -17px 0 0 -17px; border-radius: 50%; pointer-events: none;
  border: 2px solid var(--accent, #0a84ff); opacity: 0; scale: 0.4; animation: row-drag-ring ${HOLD_MS - SHOW_RING}ms ease-out forwards; }
@keyframes row-drag-ring { to { opacity: 0.9; scale: 1; } }
/* (Doubled, to outweigh the row's own rules it's a copy of: the apps' rows are position: relative,
   which left the copy in the layer's flow, out of sight, not under the pointer.) */
.row-drag-copy.row-drag-copy { position: fixed; z-index: 1000; margin: 0; pointer-events: none; box-sizing: border-box; opacity: 0.96; border-radius: 10px;
  background: var(--bg, Canvas); box-shadow: 0 1px 4px rgb(0 0 0 / 0.12); scale: 1;
  transition: scale 0.32s cubic-bezier(0.34, 1.56, 0.64, 1), box-shadow 0.32s ease-out; }
.row-drag-copy.row-drag-up { scale: 1.06; box-shadow: 0 14px 34px rgb(0 0 0 / 0.26), 0 3px 8px rgb(0 0 0 / 0.12); }
.row-drag-lifted { opacity: 0.35; }
.row-drag-over { outline: 2px solid var(--accent, #0a84ff); outline-offset: -2px; border-radius: 8px; background: var(--hover-tint, rgb(127 127 127 / 0.12)); }
/* A column it would go into: tinted over its own background, under its rows, and outlined. */
.row-drag-column { border-radius: 10px; box-shadow: inset 0 0 0 2px var(--accent, #0a84ff), inset 0 0 0 999px color-mix(in srgb, var(--accent, #0a84ff) 9%, transparent); }
/* Rows passed over don't light as they do when pointed at, the one chosen keeping its shade. */
.row-drag-active .item:not(:has(.row[aria-pressed="true"])):hover { background: transparent; }
.row-drag-active, .row-drag-active * { cursor: grabbing !important; user-select: none !important; }
@media (prefers-reduced-motion: reduce) { .row-drag-ring { animation-duration: 1ms; } .row-drag-copy { transition: none; } }
`;

// Held near the edge of what scrolls (a column's list, up and down; the row of columns, across),
// it scrolls, faster the nearer the edge, as a drag on iOS or the Finder does (the user's choice,
// 2026-11-28: a row out of sight couldn't be reached). Within EDGE px of it (of the part of it in
// the window), inside or just past; at a speed in px a second, steady from frame to frame.
const EDGE = { y: 64, x: 96 };
const OUTSIDE = 24; // px past the edge it still counts (the pointer over a column's title, say)
const SLOWEST = 220; // px/s just inside the band
const FASTEST = 1600; // px/s at the very edge

// The nearest from `node` up that scrolls along `axis` ('y' or 'x').
function scrollerOf(node, axis) {
  for (let el = node; el; el = el.parentElement ?? el.getRootNode?.().host) {
    if (!(el instanceof Element)) return null;
    const style = getComputedStyle(el);
    const overflow = axis === 'y' ? style.overflowY : style.overflowX;
    const room = axis === 'y' ? el.scrollHeight - el.clientHeight : el.scrollWidth - el.clientWidth;
    if (room > 1 && (overflow === 'auto' || overflow === 'scroll')) return el;
  }
  return null;
}
// How fast `el` scrolls along `axis` for the pointer at `at` (px/s): negative back, positive on, 0
// away from its edges or already at that end.
function speedFor(el, axis, at) {
  const box = el.getBoundingClientRect();
  const [start, end] = axis === 'y'
    ? [Math.max(box.top, 0), Math.min(box.bottom, innerHeight)]
    : [Math.max(box.left, 0), Math.min(box.right, innerWidth)];
  if (at < start - OUTSIDE || at > end + OUTSIDE) return 0;
  const edge = EDGE[axis];
  const speed = (gap) => SLOWEST + (FASTEST - SLOWEST) * Math.min(1, Math.max(0, (edge - gap) / edge)) ** 1.6;
  const pos = axis === 'y' ? el.scrollTop : el.scrollLeft;
  const most = axis === 'y' ? el.scrollHeight - el.clientHeight : el.scrollWidth - el.clientWidth;
  if (at - start < edge && pos > 0.5) return -speed(Math.max(0, at - start));
  if (end - at < edge && pos < most - 0.5) return speed(Math.max(0, end - at));
  return 0;
}
// Scrolls `el` by `by` px along `axis`, giving back what it couldn't (a fraction left over).
function scrollBy(el, axis, by) {
  const key = axis === 'y' ? 'scrollTop' : 'scrollLeft';
  const before = el[key];
  el[key] = before + by;
  return by - (el[key] - before);
}
// How far across the row `node`'s column needs scrolling to be in view whole (0 when it is), and
// the row: `{ row, by }`.
function columnOff(node) {
  const column = node.closest?.('.column-browser > *');
  const row = column?.parentElement;
  if (!row || !column.isConnected) return { row: null, by: 0 };
  const pad = parseFloat(getComputedStyle(row).paddingLeft) || 0;
  const view = row.getBoundingClientRect();
  const box = column.getBoundingClientRect();
  const left = Math.max(view.left, 0) + pad;
  const right = Math.min(view.right, innerWidth) - pad;
  const by = box.left < left ? box.left - left : box.right > right ? Math.min(box.right - right, box.left - left) : 0;
  return { row, by };
}

const itemOf = (node) => {
  const marked = node?.closest?.('[data-drag]');
  if (!marked) return null;
  const at = marked.dataset.drag.indexOf(':');
  return { kind: marked.dataset.drag.slice(0, at), id: marked.dataset.drag.slice(at + 1), el: marked };
};

export function watchDrag(root, { layer = document.body, canDrop = () => true, drop = () => {}, open = () => {}, onStart = () => {}, onEnd = () => {} } = {}) {
  addStyle(STYLE);
  const scope = () => root.getRootNode?.() ?? document;
  const at = (x, y) => (scope().elementFromPoint ? scope().elementFromPoint(x, y) : document.elementFromPoint(x, y));

  root.addEventListener('pointerdown', (down) => {
    if (down.button !== 0 || !down.isPrimary) return;
    // (Not from a field being typed in, or a button inside a row.)
    if (down.target.closest?.('input, textarea, select')) return;
    const item = itemOf(down.target);
    if (!item) return;
    let ring = null;
    const showRing = setTimeout(() => {
      ring = Object.assign(document.createElement('div'), { className: 'row-drag-ring' });
      Object.assign(ring.style, { left: `${down.clientX}px`, top: `${down.clientY}px` });
      layer.append(ring);
    }, SHOW_RING);
    const lift = setTimeout(() => {
      stopHolding();
      begin(item, down);
    }, HOLD_MS);
    const moved = (event) => {
      if (Math.hypot(event.clientX - down.clientX, event.clientY - down.clientY) > STILL) stopHolding();
    };
    function stopHolding() {
      clearTimeout(showRing);
      clearTimeout(lift);
      ring?.remove();
      removeEventListener('pointermove', moved, true);
      removeEventListener('pointerup', stopHolding, true);
      removeEventListener('pointercancel', stopHolding, true);
      removeEventListener('wheel', stopHolding, true);
    }
    addEventListener('pointermove', moved, true);
    addEventListener('pointerup', stopHolding, true);
    addEventListener('pointercancel', stopHolding, true);
    addEventListener('wheel', stopHolding, true);
  });

  function begin(item, down) {
    // (Drawn again while it was held, the row is its new self: the old one, gone, measures nothing.)
    if (!item.el.isConnected) {
      const again = [...root.querySelectorAll('[data-drag]')].find((one) => one.dataset.drag === `${item.kind}:${item.id}`);
      if (!again) return;
      item.el = again;
    }
    const box = item.el.getBoundingClientRect();
    const offset = { x: down.clientX - box.left, y: down.clientY - box.top };
    const copy = item.el.cloneNode(true);
    copy.removeAttribute('data-drag');
    copy.removeAttribute('data-drop');
    copy.classList.add('row-drag-copy');
    copy.style.width = `${box.width}px`;
    // (It grows from where it's held, so that stays under the pointer.)
    copy.style.transformOrigin = `${offset.x}px ${offset.y}px`;
    layer.append(copy);
    // (Laid out at its first size first, so it grows from there.)
    copy.getBoundingClientRect();
    copy.classList.add('row-drag-up');
    item.el.classList.add('row-drag-lifted');
    document.documentElement.classList.add('row-drag-active');
    if (layer !== document.body) layer.classList.add('row-drag-active');
    root.classList.add('row-drag-active');
    const dragged = { kind: item.kind, id: item.id };
    onStart(dragged);
    let over = null; // { el, place, can }
    let opening = null; // { place, timer }
    const place = (x, y) => Object.assign(copy.style, { left: `${x - offset.x}px`, top: `${y - offset.y}px` });
    place(down.clientX, down.clientY);
    // The innermost place under the pointer that can take it (lit), else the innermost (not lit).
    const targetAt = (x, y) => {
      let first = null;
      for (let node = at(x, y)?.closest?.('[data-drop]'); node; node = node.parentElement?.closest('[data-drop]')) {
        const can = canDrop(dragged, node.dataset.drop);
        if (can) return { el: node, place: node.dataset.drop, can };
        first ??= { el: node, place: node.dataset.drop, can };
      }
      return first;
    };
    // Where it lands: a folder's row (it goes into it) is lit, or for a column's list the whole
    // column (the family's column-browser.js), else the list itself.
    const shown = (target) => (target.hasAttribute('data-drag') ? target : target.closest('.column-browser > *') ?? target);
    const light = (next) => {
      if (over?.el === next?.el && over?.place === next?.place) return;
      if (over) shown(over.el).classList.remove('row-drag-over', 'row-drag-column');
      over = next;
      if (!over?.can) return;
      const el = shown(over.el);
      el.classList.add(el === over.el && over.el.hasAttribute('data-drag') ? 'row-drag-over' : 'row-drag-column');
    };
    const stopOpening = () => {
      clearTimeout(opening?.timer);
      opening = null;
    };
    let pointer = { x: down.clientX, y: down.clientY };
    const move = (event) => {
      pointer = { x: event.clientX, y: event.clientY };
      place(event.clientX, event.clientY);
      const found = targetAt(event.clientX, event.clientY);
      if (!found) {
        light(null);
        stopOpening();
        return;
      }
      light(found);
      // (A folder opens when it's the innermost under the pointer, whether or not it can take it.)
      const node = at(event.clientX, event.clientY)?.closest?.('[data-drop]');
      const target = node.dataset.drop;
      // Held over a folder (not itself), it opens, and the drag goes on.
      if (node.hasAttribute('data-drop-opens') && !(node.dataset.drag === `${dragged.kind}:${dragged.id}`)) {
        if (opening?.place !== target) {
          stopOpening();
          opening = { place: target, timer: setTimeout(() => {
            opening = null;
            open(target);
          }, OPENS_MS) };
        }
      } else stopOpening();
    };
    // Near an edge of what scrolls, it scrolls, every frame, and what's under the pointer is looked
    // at again. (A column's list: the one under the pointer, or the list of the column it's over,
    // its title say; across, the row under it, else the row it was lifted from.) Not until it has
    // moved: lifted from a row by an edge, it would scroll at once.
    const liftedRow = scrollerOf(item.el, 'x');
    const carry = { x: 0, y: 0 };
    let last = performance.now();
    let frame = 0;
    let timer = 0;
    const tick = () => {
      cancelAnimationFrame(frame);
      clearTimeout(timer);
      const now = performance.now();
      const dt = Math.min(50, now - last) / 1000;
      last = now;
      // (Each frame, and a timer beside it for a window that isn't drawing frames.)
      frame = requestAnimationFrame(tick);
      timer = setTimeout(tick, 40);
      // First the column it was lifted from comes into view whole (the user's choice, 2026-11-28),
      // eased, measured again each frame, so nothing scrolling it meanwhile leaves it part way.
      if (revealing) {
        const { row, by } = columnOff(item.el);
        if (!row || Math.abs(by) < 0.5 || now - lifted > 900) revealing = false;
        else {
          const step = still ? by : Math.sign(by) * Math.min(Math.abs(by), Math.max(2, Math.abs(by) * (1 - Math.exp(-dt * 14))));
          row.scrollLeft += step;
          move({ clientX: pointer.x, clientY: pointer.y });
        }
      }
      if (Math.hypot(pointer.x - down.clientX, pointer.y - down.clientY) < 12) return;
      const under = at(pointer.x, pointer.y);
      const list = under?.closest?.('.column-browser > *')?.querySelector('.list');
      const along = (under && scrollerOf(under, 'y')) ?? (list && scrollerOf(list, 'y'));
      const across = (under && scrollerOf(under, 'x')) ?? liftedRow;
      const vy = along ? speedFor(along, 'y', pointer.y) : 0;
      const vx = across && !revealing ? speedFor(across, 'x', pointer.x) : 0;
      carry.y = vy ? scrollBy(along, 'y', carry.y + vy * dt) : 0;
      carry.x = vx ? scrollBy(across, 'x', carry.x + vx * dt) : 0;
      if (vy || vx) move({ clientX: pointer.x, clientY: pointer.y });
    };
    const lifted = performance.now();
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    let revealing = true;
    tick();
    // The click that ends the press isn't a click on the row.
    const swallow = (event) => {
      event.preventDefault();
      event.stopPropagation();
    };
    const end = (dropped) => {
      cancelAnimationFrame(frame);
      clearTimeout(timer);
      stopOpening();
      light(null);
      copy.remove();
      item.el.classList.remove('row-drag-lifted');
      document.documentElement.classList.remove('row-drag-active');
      layer.classList.remove('row-drag-active');
      root.classList.remove('row-drag-active');
      removeEventListener('pointermove', move, true);
      removeEventListener('pointerup', up, true);
      removeEventListener('pointercancel', cancel, true);
      removeEventListener('keydown', key, true);
      setTimeout(() => removeEventListener('click', swallow, true));
      onEnd(dropped);
    };
    const up = (event) => {
      const found = targetAt(event.clientX, event.clientY);
      const can = Boolean(found?.can);
      end(can);
      if (can) drop(dragged, found.place);
    };
    const cancel = () => end(false);
    const key = (event) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      end(false);
    };
    addEventListener('pointermove', move, true);
    addEventListener('pointerup', up, true);
    addEventListener('pointercancel', cancel, true);
    addEventListener('keydown', key, true);
    addEventListener('click', swallow, true);
  }
}

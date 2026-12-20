// A document's zoom, from its usual size (100%): the steps it goes by, which are the card menu's
// (bar.html), and a pinch, or ⌘ and scrolling, on what `on` holds. `now()`: what it is; `to(zoom, at)`:
// zooms to that, what's at the point `at` staying there.
export const ZOOMS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
export const zoomIn = (now) => ZOOMS.find((z) => z > now + 1e-3) ?? now;
export const zoomOut = (now) => ZOOMS.findLast((z) => z < now - 1e-3) ?? now;
export function pinches(on, now, to) {
  on.addEventListener('wheel', (e) => {
    if (!e.ctrlKey && !e.metaKey) return;
    e.preventDefault();
    to(now() * Math.exp(-e.deltaY * 0.01), { x: e.clientX, y: e.clientY });
  }, { passive: false });
  // (WebKit gives a pinch as gestures, not as a wheel.)
  let from = 1;
  addEventListener('gesturestart', (e) => { e.preventDefault(); from = now(); });
  addEventListener('gesturechange', (e) => { e.preventDefault(); to(from * e.scale, { x: e.clientX, y: e.clientY }); });
  addEventListener('gestureend', (e) => e.preventDefault());
}

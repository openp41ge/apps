// Find in a document (pdf.js, note.js): its box, which floats over the pages, where the user last
// dragged it, in any document, else at the top right.
const ALIKE = { "'": "['’‘]", '’': "['’‘]", '‘': "['’‘]", '"': '["“”]', '“': '["“”]', '”': '["“”]' };
// Case and spacing don't matter, so a phrase is found across a line's end, and straight and curly
// quotes are the same.
export function patternFor(query) {
  const words = query.trim().split(/\s+/).filter(Boolean).map((w) => [...w].map((c) => ALIKE[c] ?? c.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join(''));
  return words.length ? new RegExp(words.join('\\s+'), 'gi') : null;
}
const BOX = `<form id="find" hidden>
  <svg class="grip" viewBox="0 0 12 20"><circle cx="3.5" cy="5" r="1.2"/><circle cx="8.5" cy="5" r="1.2"/><circle cx="3.5" cy="10" r="1.2"/><circle cx="8.5" cy="10" r="1.2"/><circle cx="3.5" cy="15" r="1.2"/><circle cx="8.5" cy="15" r="1.2"/></svg>
  <input id="find-text" type="text" placeholder="Find" autocomplete="off" spellcheck="false">
  <span id="find-count"></span>
  <button type="button" class="icon" id="find-back" aria-label="Previous"><svg viewBox="0 0 24 24"><path d="M6 15l6-6 6 6"/></svg></button>
  <button type="button" class="icon" id="find-on" aria-label="Next"><svg viewBox="0 0 24 24"><path d="M6 9l6 6 6-6"/></svg></button>
  <button type="button" class="icon" id="find-close" aria-label="Close"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
</form>`;
const EDGE = 12, KEY = 'pdf-find-at';
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

// `room()`: how tall what it floats over is, and `under()` how far down something at its top comes;
// `find(text)` finds it, `query()` being what's found now; `step(by)` goes on or back; `done()`: it's closed.
export function createFind({ room, under = () => 0, find, query, step, done }) {
  document.body.insertAdjacentHTML('beforeend', BOX);
  const box = document.getElementById('find'), [field, count, back, on, shut] = ['text', 'count', 'back', 'on', 'close'].map((n) => document.getElementById(`find-${n}`));
  let typing = 0, at = null; // (`at`: in shares of the room, so it stays put as the card's resized)
  try { at = JSON.parse(localStorage.getItem(KEY)); } catch { /* none kept */ }
  function place() {
    if (box.hidden) return;
    const r = box.getBoundingClientRect(), w = Math.max(0, innerWidth - r.width - 2 * EDGE), h = Math.max(0, room() - r.height - 2 * EDGE);
    box.style.left = `${EDGE + (at?.x ?? 1) * w}px`;
    box.style.top = `${EDGE + (at ? at.y * h : Math.min(under(), h))}px`;
  }
  addEventListener('resize', place);
  box.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || e.target.closest('input, button')) return;
    e.preventDefault(); // (the field keeps the typing)
    const r = box.getBoundingClientRect(), dx = e.clientX - r.left, dy = e.clientY - r.top;
    box.setPointerCapture(e.pointerId);
    const move = (m) => {
      const w = innerWidth - r.width - 2 * EDGE, h = room() - r.height - 2 * EDGE;
      at = { x: w > 0 ? clamp((m.clientX - dx - EDGE) / w, 0, 1) : 1, y: h > 0 ? clamp((m.clientY - dy - EDGE) / h, 0, 1) : 0 };
      place();
    };
    const end = () => {
      box.removeEventListener('pointermove', move);
      for (const type of ['pointerup', 'pointercancel']) box.removeEventListener(type, end);
      try { if (at) localStorage.setItem(KEY, JSON.stringify(at)); } catch { /* full */ }
    };
    box.addEventListener('pointermove', move);
    for (const type of ['pointerup', 'pointercancel']) box.addEventListener(type, end);
  });
  function open() {
    const picked = getSelection().toString().trim().replace(/\s+/g, ' ');
    box.hidden = false;
    place();
    if (picked && document.activeElement !== field) field.value = picked;
    // (Let go of first, in case it was left with the focus while the card hadn't the keys.)
    if (document.activeElement === field) field.blur();
    field.focus();
    field.select();
    if (field.value.trim() !== query()) find(field.value);
  }
  function close() {
    box.hidden = true;
    clearTimeout(typing);
    find('');
    done();
  }
  field.addEventListener('input', () => { clearTimeout(typing); typing = setTimeout(() => find(field.value), 120); });
  box.addEventListener('submit', (e) => e.preventDefault());
  field.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.isComposing) return;
    e.preventDefault();
    clearTimeout(typing);
    if (field.value.trim() !== query()) find(field.value); else step(e.shiftKey ? -1 : 1);
  });
  back.addEventListener('click', () => step(-1));
  on.addEventListener('click', () => step(1));
  shut.addEventListener('click', close);
  return { el: box, open, close,
    count(asked, total, current, all) {
      count.textContent = !asked ? '' : total ? `${Math.max(current, 0) + 1} of ${total}` : all ? 'No matches' : '';
      back.disabled = on.disabled = !total;
    } };
}

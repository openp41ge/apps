// A cell of a table card's typed in by hand (table.js; the user's choice, 2026-12-22: "i am expecting
// to be able to manually edit these if needed"), in place: a field over it for text, a number or a
// date, and a list of a choice's options under it. A check's box is clicked, and a link's the AI's.
// `done(value, how)` is told once: `value` undefined if it's called off (Escape), and `how` how it
// ended: enter, tab, back (⇧Tab) or away (clicked elsewhere).
import { cellOf } from './table-draw.js';

const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });

// The cell's place in `page`, which the editor's put in (it scrolls with the table).
function placeOf(td, page) {
  const r = td.getBoundingClientRect(), p = page.getBoundingClientRect();
  return { left: r.left - p.left, top: r.top - p.top, width: r.width, height: r.height };
}

// `typed`: a key typed to begin, which takes the place of what's there; else what's there, to change.
export function editCell({ td, column, value, page, typed = null, done }) {
  const at = placeOf(td, page);
  let over = false;
  const end = (v, how) => {
    if (over) return;
    over = true;
    removeEventListener('pointerdown', away, true);
    removeEventListener('scroll', scrolled, true);
    removeEventListener('blur', left);
    box.remove();
    done(v, how);
  };
  const away = (e) => { if (!box.contains(e.target)) end(read(), 'away'); };
  // (The options' list is put on the page as it is on screen: scrolled, it's let go.)
  // (Clicked outside the page, as on the card's head, a view of its own: an option's list let go.)
  const left = (e) => { if (e.target === window && column.type === 'choice') end(undefined); };
  const scrolled = (e) => { if (column.type === 'choice' && !box.contains(e.target)) end(undefined); };
  let box, read;

  if (column.type === 'choice') {
    // Its options, and none, under the cell; the arrows and Enter pick one, as a click does.
    box = el('div', 'cell-menu');
    box.setAttribute('role', 'listbox');
    const options = [...(column.options ?? []), null];
    let now = Math.max(0, options.indexOf(value ?? null));
    const items = options.map((o, i) => {
      const item = el('div', o == null ? 'cell-option none' : 'cell-option', o == null ? 'None' : null);
      if (o != null) item.append(cellOf(column, o));
      item.setAttribute('role', 'option');
      item.addEventListener('pointerdown', (e) => { e.preventDefault(); now = i; end(options[i], 'enter'); });
      item.addEventListener('pointermove', () => show(i));
      return item;
    });
    const show = (i) => { now = i; items.forEach((it, k) => it.classList.toggle('on', k === i)); items[i].scrollIntoView({ block: 'nearest' }); };
    box.append(...items);
    read = () => undefined; // (clicked away from: nothing picked)
    // Under the cell, or over it if there's no room under it; outside the table's box, which would
    // hide it.
    const r = td.getBoundingClientRect();
    Object.assign(box.style, { left: `${Math.max(4, Math.min(r.left, innerWidth - 160))}px`, minWidth: `${Math.max(r.width, 140)}px` });
    document.body.append(box);
    const high = box.offsetHeight, below = innerHeight - 52 - r.bottom;
    box.style.top = `${below >= high || below >= r.top ? r.bottom + 2 : Math.max(4, r.top - high - 2)}px`;
    show(now);
    box.tabIndex = -1;
    box.focus({ preventScroll: true });
    box.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'ArrowDown') { e.preventDefault(); show((now + 1) % items.length); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); show((now - 1 + items.length) % items.length); }
      else if (e.key === 'Enter') { e.preventDefault(); end(options[now], 'enter'); }
      else if (e.key === 'Tab') { e.preventDefault(); end(options[now], e.shiftKey ? 'back' : 'tab'); }
      else if (e.key === 'Escape') { e.preventDefault(); end(undefined); }
      else if (e.key.length === 1) {
        // (Typed: the next option beginning with it.)
        const k = e.key.toLowerCase(), next = options.findIndex((o, i) => i > now && o?.toLowerCase().startsWith(k));
        const first = next >= 0 ? next : options.findIndex((o) => o?.toLowerCase().startsWith(k));
        if (first >= 0) show(first);
      }
    });
  } else {
    // A field over the cell, as big as it at least: text grows as it's written, a line or more.
    const text = column.type === 'text', date = column.type === 'date', withTime = date && `${value ?? ''}`.includes('T');
    box = el(text ? 'textarea' : 'input', `cell-editor ${column.type}`);
    if (!text) box.type = date ? (withTime ? 'datetime-local' : 'date') : 'text';
    if (column.type === 'number') box.inputMode = 'decimal';
    box.spellcheck = text;
    box.value = typed != null && !date ? typed : `${value ?? ''}`;
    const style = getComputedStyle(td);
    Object.assign(box.style, { left: `${at.left}px`, top: `${at.top}px`, width: `${at.width}px`, minHeight: `${at.height}px`, padding: style.padding, textAlign: style.textAlign, fontWeight: style.fontWeight });
    const fit = () => { if (text) { box.style.height = 'auto'; box.style.height = `${Math.max(at.height, box.scrollHeight)}px`; } };
    box.addEventListener('input', fit);
    page.append(box);
    fit();
    box.focus({ preventScroll: true });
    if (typed == null && !date) box.setSelectionRange(box.value.length, box.value.length);
    read = () => box.value;
    box.addEventListener('keydown', (e) => {
      e.stopPropagation(); // (the page's keys aren't for it)
      if (e.key === 'Escape') { e.preventDefault(); end(undefined); }
      else if (e.key === 'Enter' && !(text && (e.shiftKey || e.altKey))) { e.preventDefault(); end(read(), 'enter'); }
      else if (e.key === 'Tab') { e.preventDefault(); end(read(), e.shiftKey ? 'back' : 'tab'); }
    });
  }
  addEventListener('pointerdown', away, true);
  addEventListener('scroll', scrolled, true);
  addEventListener('blur', left);
  return { close: () => end(read(), 'away') };
}

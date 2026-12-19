// (Brought from the Electron apps, 2026-12-19, for an app's home screen in its card.)
// A choice of one from a few, as a button naming the one chosen and a small menu of them all (the
// family's own, the sort's on home's columns; not the system's select: the user's choice,
// 2026-11-26). Used by home's columns for their sort, and by the first column's type
// (home-type.js). `options`: [{ id, label, title?, detail?, disabled? }], `detail` shown as a pill at the
// item's end (home's types name their app so: the user's choice, 2026-12-09, over a tooltip); `value`: the id chosen; `onChoose(id)`; `icon`:
// an SVG after the label; `align`: the menu's edge under the button ('left' or 'right');
// `ariaLabel(label)`: the button's name. Gives { el, set(value), setOptions(options, value) }.
import { addStyle } from './columns.js';

const STYLE = `
.menu-picker { position: relative; flex: none; }
.menu-picker-button { display: flex; align-items: center; gap: 6px; height: 26px; padding: 0 6px 0 8px; border: 0; border-radius: 7px; background: transparent; color: var(--muted); font-family: inherit; font-size: 12px; font-weight: 400; letter-spacing: normal; text-transform: none; cursor: pointer; }
.menu-picker-button svg { flex: none; }
.menu-picker-text { white-space: nowrap; }
.menu-picker-button:hover, .menu-picker-button[aria-expanded="true"] { background: var(--button-hover); color: var(--text); }
.menu-picker-button:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
.menu-picker-menu { position: absolute; z-index: 20; top: calc(100% + 4px); left: 0; display: grid; min-width: 100%; padding: 4px; border-radius: 9px; background: var(--bg); box-shadow: 0 2px 4px rgba(0, 0, 0, 0.08), 0 10px 28px rgba(0, 0, 0, 0.14); }
.menu-picker-menu.right { left: auto; right: 0; }
.menu-picker-menu[hidden] { display: none; }
.menu-picker-menu button { padding: 6px 10px; border: 0; border-radius: 6px; background: transparent; color: var(--text); font: inherit; font-size: 12px; font-weight: 400; letter-spacing: normal; text-transform: none; text-align: left; white-space: nowrap; cursor: pointer; }
.menu-picker-menu button:disabled { color: var(--muted); cursor: default; }
.menu-picker-menu button:hover:not(:disabled), .menu-picker-menu button:focus-visible { background: var(--subtle-bg); outline: none; }
.menu-picker-menu button[aria-checked="true"] { background: color-mix(in srgb, var(--accent) 10%, var(--bg)); color: var(--accent); font-weight: 600; }
.menu-picker-menu button.has-detail { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.menu-picker-detail { flex: none; padding: 1px 7px; border-radius: 999px; background: var(--subtle-bg); color: var(--muted); font-size: 10.5px; font-weight: 500; line-height: 16px; }
.menu-picker-menu button:hover .menu-picker-detail { background: var(--bg); }
.menu-picker-menu button[aria-checked="true"] .menu-picker-detail { background: color-mix(in srgb, var(--accent) 16%, var(--bg)); color: var(--accent); }
`;
let styled = false;

export function createMenuPicker({ options, value, onChoose = () => {}, icon = '', align = 'right', className = '', ariaLabel = (label) => label }) {
  if (!styled) addStyle(STYLE);
  styled = true;
  const el = document.createElement('div');
  el.className = `menu-picker ${className}`.trim();
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'menu-picker-button';
  button.setAttribute('aria-haspopup', 'menu');
  button.setAttribute('aria-expanded', 'false');
  const text = document.createElement('span');
  text.className = 'menu-picker-text';
  button.append(text);
  if (icon) button.insertAdjacentHTML('beforeend', icon);
  const menu = document.createElement('div');
  menu.className = `menu-picker-menu${align === 'right' ? ' right' : ''}`;
  menu.setAttribute('role', 'menu');
  menu.hidden = true;
  el.append(button, menu);

  let items = [];
  function setOptions(next, chosen = value) {
    options = next;
    value = chosen;
    items = options.map((option) => {
      const item = document.createElement('button');
      item.type = 'button';
      item.setAttribute('role', 'menuitemradio');
      item.textContent = option.label;
      item.disabled = Boolean(option.disabled);
      if (option.detail) {
        item.classList.add('has-detail');
        const pill = document.createElement('span');
        pill.className = 'menu-picker-detail';
        pill.textContent = option.detail;
        item.append(pill);
      }
      if (option.title) {
        item.title = option.title;
        item.dataset.tipSide = 'right';
      }
      item.addEventListener('click', () => {
        setOpen(false);
        button.focus();
        if (option.id === value) return;
        set(option.id);
        onChoose(option.id);
      });
      return item;
    });
    menu.replaceChildren(...items);
    set(value);
  }
  function set(next) {
    value = next;
    const chosen = options.find((option) => option.id === value);
    text.textContent = chosen?.label ?? '';
    button.title = chosen?.title ?? '';
    button.setAttribute('aria-label', ariaLabel(chosen?.label ?? ''));
    items.forEach((item, i) => item.setAttribute('aria-checked', String(options[i].id === value)));
  }
  // A press elsewhere, or the focus moving on, closes it; Escape closes it back onto the button.
  const outside = (event) => {
    if (!el.contains(event.target)) setOpen(false);
  };
  const close = () => setOpen(false); // (another card pressed)
  function setOpen(open) {
    menu.hidden = !open;
    button.setAttribute('aria-expanded', String(open));
    if (open) {
      document.addEventListener('pointerdown', outside, true);
      (items.find((item) => item.getAttribute('aria-checked') === 'true') ?? items[0])?.focus();
      addEventListener('blur', close);
    } else {
      document.removeEventListener('pointerdown', outside, true);
      removeEventListener('blur', close);
    }
  }
  button.addEventListener('click', () => setOpen(menu.hidden));
  // Up or Down on the button opens the menu too; its keys stay its own (not home's arrow keys).
  button.addEventListener('keydown', (event) => {
    if ((event.key === 'ArrowDown' || event.key === 'ArrowUp') && menu.hidden) {
      event.preventDefault();
      event.stopPropagation();
      setOpen(true);
    }
  });
  el.addEventListener('focusout', (event) => {
    if (!menu.hidden && event.relatedTarget && !el.contains(event.relatedTarget)) setOpen(false);
  });
  menu.addEventListener('keydown', (event) => {
    event.stopPropagation();
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const able = items.filter((item) => !item.disabled);
      able[(able.indexOf(document.activeElement) + (event.key === 'ArrowDown' ? 1 : able.length - 1)) % able.length]?.focus();
    }
    if (event.key !== 'Escape') return;
    setOpen(false);
    button.focus();
  });
  setOptions(options, value);
  return { el, button, set, setOptions, get value() { return value; } };
}

// A column's sort, as home's columns have it: the sort's name, then the sort icon; its choice kept
// in this window's storage by `key`. `sorts`: [[id, label, order(list)]], the first the default.
// Gives the picker, with `order(list)`, the chosen sort applied to a copy of a list.
const SORT_ICON = '<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><path d="M3,18V16H9v2H3Zm0-5V11H15v2H3ZM3,8V6H21V8H3Z"/></svg>';
export function sortPicker({ key, sorts, onChange = () => {} }) {
  let chosen = null;
  try {
    chosen = localStorage.getItem(key);
  } catch {}
  if (!sorts.some(([id]) => id === chosen)) chosen = sorts[0][0];
  const picker = createMenuPicker({
    options: sorts.map(([id, label]) => ({ id, label })),
    value: chosen,
    icon: SORT_ICON,
    className: 'sort-picker',
    ariaLabel: (label) => `Sort by: ${label}`,
    onChoose: (id) => {
      try {
        localStorage.setItem(key, id);
      } catch {}
      onChange(id);
    },
  });
  return Object.assign(picker, { order: (list) => (sorts.find(([id]) => id === picker.value) ?? sorts[0])[2](list) });
}

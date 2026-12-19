// A question over the page, or with nothing to do (`yes`), something to tell the user. `yes`:
// [its button, what it does, and how it looks: 'danger' (usually) or 'go']. `write`: something to
// write first, { label, hint }, given to what it does.
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });

const labelled = (text, field) => { const l = el('label', '', text); field.style.marginTop = '6px'; field.style.fontWeight = 'normal'; l.append(field); return l; };

export function ask(title, detail = '', yes = null, write = null) {
  const sheet = el('dialog', 'sheet'), buttons = el('div'), field = write && Object.assign(el('textarea'), { placeholder: write.hint ?? '', rows: 4 });
  const no = el('button', '', yes ? 'Cancel' : 'OK');
  no.addEventListener('click', () => sheet.close());
  buttons.append(no);
  if (yes) {
    const b = el('button', yes[2] ?? 'danger', yes[0]);
    b.addEventListener('click', () => { sheet.close(); yes[1](field?.value.trim()); });
    if (field) {
      b.disabled = true;
      field.addEventListener('input', () => { b.disabled = !field.value.trim(); });
      // (Return is a new line, as what's written may be long; ⌘Return does it.)
      field.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.key === 'Enter' && e.metaKey && !b.disabled) b.click(); if (e.key === 'Escape') { e.preventDefault(); sheet.close(); } });
    }
    buttons.append(b);
  }
  sheet.append(el('b', '', title), ...(detail ? [el('p', '', detail)] : []), ...(field ? [labelled(write.label, field)] : []), buttons);
  sheet.addEventListener('close', () => sheet.remove());
  document.body.append(sheet);
  sheet.showModal();
  if (field) field.focus(); else no.focus({ focusVisible: false });
}

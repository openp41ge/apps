// A question over the page, or with nothing to do (`yes`), something to tell the user. `yes`:
// [its button, what it does, and how it looks: 'danger' (usually) or 'go'].
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });

export function ask(title, detail = '', yes = null) {
  const sheet = el('dialog', 'sheet'), buttons = el('div');
  const no = el('button', '', yes ? 'Cancel' : 'OK');
  no.addEventListener('click', () => sheet.close());
  buttons.append(no);
  if (yes) {
    const b = el('button', yes[2] ?? 'danger', yes[0]);
    b.addEventListener('click', () => { sheet.close(); yes[1](); });
    buttons.append(b);
  }
  sheet.append(el('b', '', title), ...(detail ? [el('p', '', detail)] : []), buttons);
  sheet.addEventListener('close', () => sheet.remove());
  document.body.append(sheet);
  sheet.showModal();
  no.focus({ focusVisible: false });
}

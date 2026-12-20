// What an AI writes, as Markdown, drawn by hand from its text: nothing in it is ever taken as HTML,
// no picture is fetched (a picture's address can carry what the AI has read to whoever is at it),
// and a link always shows where it goes (plans/2026-12-18-threads.md).
const el = (tag, text) => Object.assign(document.createElement(tag), text != null && { textContent: text });

// Words in a line: code, bold, italic, struck out, links and bare addresses. (Each looked for over
// so many characters at most, so odd text can't hold the page up.)
const INLINE = /(`+)([\s\S]{0,2000}?[^`])\1(?!`)|!?\[([^\]\n]{0,1000})\]\(\s*<?([^\s)>]+)>?(?:\s+"[^"]*")?\s*\)|(\*\*|__)(?=\S)([\s\S]{0,2000}?\S)\5|(?<![\w*])(\*|_)(?=\S)([\s\S]{0,2000}?\S)\7(?![\w*])|~~(?=\S)([\s\S]{0,2000}?\S)~~|((?:https?|openp41ge):\/\/[^\s<>()\[\]"']+[^\s<>()\[\]"'.,;:!?])|\\([\\`*_{}\[\]()#+\-.!|~>])/g;
function inline(text, go) {
  const out = document.createDocumentFragment();
  let at = 0;
  for (const m of text.matchAll(INLINE)) {
    if (m.index > at) out.append(text.slice(at, m.index));
    at = m.index + m[0].length;
    if (m[1]) out.append(el('code', m[2].trim()));
    else if (m[4]) out.append(...link(m[3], m[4], go));
    else if (m[5] || m[7] || m[9]) { const one = el(m[5] ? 'strong' : m[7] ? 'em' : 's'); one.append(inline(m[6] ?? m[8] ?? m[9], go)); out.append(one); }
    else if (m[10]) out.append(...link('', m[10], go));
    else out.append(m[11]);
  }
  if (at < text.length) out.append(text.slice(at));
  return out;
}
function link(name, address, go) {
  let url = null;
  try { url = new URL(address); } catch { /* not an address */ }
  // One of the user's own cards: its name is enough, as its address is only an id, and it goes nowhere else.
  if (url?.protocol === 'openp41ge:') {
    const a = Object.assign(el('a', name || 'Open the card'), { title: 'Open the card' });
    a.addEventListener('click', (e) => { e.preventDefault(); if (getSelection().isCollapsed) go(url.href); });
    return [a];
  }
  if (!url || !/^https?:$/.test(url.protocol)) return [name ? `${name} (${address})` : address];
  const a = el('a', url.href);
  a.title = 'Open in a web card';
  a.addEventListener('click', (e) => { e.preventDefault(); if (getSelection().isCollapsed) go(url.href); });
  return name && name !== address && name !== url.href ? [`${name} (`, a, ')'] : [a];
}

const FENCE = /^\s{0,3}(```+|~~~+)/, HEAD = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*$/, RULE = /^\s{0,3}([-*_])(\s*\1){2,}\s*$/, ITEM = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/, QUOTE = /^\s{0,3}>\s?/;
const cells = (line) => line.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map((c) => c.trim().replaceAll('\\|', '|'));
const isTable = (lines, i) => lines[i].includes('|') && /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(lines[i + 1] ?? '') && lines[i + 1].includes('-') && cells(lines[i]).length === cells(lines[i + 1]).length;

function blocks(lines, into, go, depth = 0) {
  let i = 0, words = [];
  const flush = () => {
    if (!words.length) return;
    const p = el('p');
    words.forEach((line, n) => { if (n) p.append(/ {2}$|\\$/.test(words[n - 1]) ? el('br') : ' '); p.append(inline(line.trim().replace(/\\$/, ''), go)); });
    into.append(p);
    words = [];
  };
  while (i < lines.length) {
    const line = lines[i], fence = line.match(FENCE), head = line.match(HEAD), item = line.match(ITEM);
    if (!line.trim()) { flush(); i += 1; continue; }
    if (fence) {
      flush();
      const code = [];
      // (Still being written, it runs to the end.)
      for (i += 1; i < lines.length && !lines[i].trim().startsWith(fence[1]); i += 1) code.push(lines[i]);
      i += 1;
      const pre = el('pre');
      pre.append(el('code', code.join('\n')));
      into.append(pre);
    } else if (head) { flush(); const h = el(head[1].length < 3 ? 'h3' : 'h4'); h.append(inline(head[2], go)); into.append(h); i += 1; }
    else if (RULE.test(line)) { flush(); into.append(el('hr')); i += 1; }
    else if (QUOTE.test(line) && depth < 6) {
      flush();
      const inside = [];
      for (; i < lines.length && QUOTE.test(lines[i]); i += 1) inside.push(lines[i].replace(QUOTE, ''));
      const q = el('blockquote');
      blocks(inside, q, go, depth + 1);
      into.append(q);
    } else if (isTable(lines, i)) {
      flush();
      const table = el('table'), box = Object.assign(el('div'), { className: 'table' }), wide = cells(line).length;
      const row = (text, tag) => { const tr = el('tr'), all = cells(text); for (let c = 0; c < wide; c += 1) { const cell = el(tag); cell.append(inline(all[c] ?? '', go)); tr.append(cell); } return tr; };
      table.append(row(line, 'th'));
      for (i += 2; i < lines.length && lines[i].includes('|') && lines[i].trim(); i += 1) table.append(row(lines[i], 'td'));
      box.append(table);
      into.append(box);
    } else if (item && depth < 6) {
      flush();
      const inset = item[1].length, numbered = /\d/.test(item[2]), list = el(numbered ? 'ol' : 'ul');
      if (numbered) list.start = parseInt(item[2], 10);
      while (i < lines.length) {
        const one = lines[i].match(ITEM);
        if (!one || one[1].length > inset + 1 || one[1].length < inset || /\d/.test(one[2]) !== numbered) break;
        const inside = [one[3]], room = lines[i].length - one[3].length;
        // What's under it, set in further, is part of it: more words, or a list of its own.
        for (i += 1; i < lines.length; i += 1) {
          const own = lines[i].match(/^\s*/)[0].length;
          if (!lines[i].trim()) { if (lines[i + 1]?.trim() && lines[i + 1].match(/^\s*/)[0].length > inset + 1) { inside.push(''); continue; } break; }
          if (own <= inset + 1 && (ITEM.test(lines[i]) || HEAD.test(lines[i]) || FENCE.test(lines[i]) || QUOTE.test(lines[i]))) break;
          inside.push(lines[i].slice(Math.min(own, room)));
        }
        const li = el('li');
        blocks(inside, li, go, depth + 1);
        // Words alone sit in their item, not in a paragraph of their own.
        const first = li.firstElementChild;
        if (first?.tagName === 'P') first.replaceWith(...first.childNodes);
        list.append(li);
        // (A gap between its items doesn't end a list.)
        if (!lines[i]?.trim()) { const on = lines[i + 1]?.match(ITEM); if (on && on[1].length >= inset && on[1].length <= inset + 1) i += 1; }
      }
      into.append(list);
    } else { words.push(line); i += 1; }
  }
  flush();
}
export function written(text, go) {
  const out = Object.assign(el('div'), { className: 'reply' });
  blocks(String(text).replace(/\r\n?/g, '\n').replace(/\t/g, '    ').split('\n'), out, go);
  return out;
}

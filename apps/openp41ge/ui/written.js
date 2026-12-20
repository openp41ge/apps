// What an AI writes, as Markdown, drawn by hand from its text: nothing in it is ever taken as HTML,
// no picture is fetched (a picture's address can carry what the AI has read to whoever is at it),
// and a link always shows where it goes (plans/2026-12-18-threads.md).
// A Markdown card's page is drawn by it too (note.js; `page`, below), and its rules hold there.
const el = (tag, text) => Object.assign(document.createElement(tag), text != null && { textContent: text });

// Words in a line: code, bold, italic, struck out, links and bare addresses. (Each looked for over
// so many characters at most, so odd text can't hold the page up.)
const INLINE = /(?<t>`+)(?<code>[\s\S]{0,2000}?[^`])\k<t>(?!`)|!?\[(?<name>[^\]\n]{0,1000})\]\(\s*<?(?<to>[^\s)>]+)>?(?:\s+"[^"]*")?\s*\)|(?<b>\*\*|__)(?=\S)(?<bold>[\s\S]{0,2000}?\S)\k<b>|(?<![\w*])(?<i>\*|_)(?=\S)(?<italic>[\s\S]{0,2000}?\S)\k<i>(?![\w*])|~~(?=\S)(?<struck>[\s\S]{0,2000}?\S)~~|(?<bare>(?:https?|openp41ge):\/\/[^\s<>()\[\]"']+[^\s<>()\[\]"'.,;:!?])|\\(?<plain>[\\`*_{}\[\]()#+\-.!|~>])/g;
// (On a page a block's lines are drawn together, so what's bold can go on to the next: with their
// breaks, what's bold and italic at once, and an address between < and >.)
const PAGE = new RegExp(String.raw`(?<both>\*\*\*)(?=\S)(?<two>[\s\S]{0,2000}?\S)\*\*\*|${INLINE.source.replace(String.raw`[^\]\n]`, String.raw`[^\]]`)}|(?<br> {2,}\n|\\\n)|<(?<angle>https?:\/\/[^\s<>]+)>`, 'g');
function inline(text, go, page) {
  const out = document.createDocumentFragment();
  let at = 0;
  for (const m of text.matchAll(page ? PAGE : INLINE)) {
    const g = m.groups;
    if (m.index > at) out.append(text.slice(at, m.index));
    at = m.index + m[0].length;
    if (page) { out.append(onPage(g)); continue; }
    if (g.t) out.append(el('code', g.code.trim()));
    else if (g.to) out.append(...link(g.name, g.to, go));
    else if (g.b || g.i || g.struck) { const one = el(g.b ? 'strong' : g.i ? 'em' : 's'); one.append(inline(g.bold ?? g.italic ?? g.struck, go)); out.append(one); }
    else if (g.bare) out.append(...link('', g.bare, go));
    else out.append(g.plain);
  }
  if (at < text.length) out.append(text.slice(at));
  return out;
}
// One of them on a Markdown card's page.
function onPage(g) {
  const made = (tag, text) => { const one = el(tag); one.append(inline(text, null, true)); return one; };
  if (g.both) { const one = el('strong'); one.append(made('em', g.two)); return one; }
  if (g.t) return el('code', g.code.trim());
  if (g.b) return made('strong', g.bold);
  if (g.i) return made('em', g.italic);
  if (g.struck) return made('s', g.struck);
  if (g.br) return el('br');
  if (g.plain) return g.plain;
  // A link: its name alone, as a document's are, where it goes said as it's pointed at (note.js goes there).
  const to = g.to ?? g.bare ?? g.angle, a = el('a');
  a.append(g.name ? inline(g.name, null, true) : to);
  a.dataset.to = to;
  a.title = to[0] === '#' ? 'Go to it on this page' : to.startsWith('openp41ge:') ? 'Open the card' : to;
  // (A file beside it, say: nothing here to open.)
  if (!/^(#.|https?:|openp41ge:)/.test(to)) a.className = 'nowhere';
  return a;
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
  const a = Object.assign(el('a', url.href), { title: 'Open in a web card' });
  a.addEventListener('click', (e) => { e.preventDefault(); if (getSelection().isCollapsed) go(url.href); });
  return name && name !== address && name !== url.href ? [`${name} (`, a, ')'] : [a];
}

const FENCE = /^\s{0,3}(```+|~~~+)/, HEAD = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*$/, RULE = /^\s{0,3}([-*_])(\s*\1){2,}\s*$/, ITEM = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/, QUOTE = /^\s{0,3}>\s?/;
const cells = (line) => line.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map((c) => c.trim().replaceAll('\\|', '|'));
const isTable = (lines, i) => lines[i].includes('|') && /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(lines[i + 1] ?? '') && lines[i + 1].includes('-') && cells(lines[i]).length === cells(lines[i + 1]).length;

// `page`: for a Markdown card, whose headings keep their levels, with a name each for links to them.
export const slug = (text) => text.toLowerCase().trim().replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/\s/g, '-');
function blocks(lines, into, go, depth = 0, page = null) {
  let i = 0, words = [];
  const put = (node) => into.append(node);
  const flush = () => {
    if (!words.length) return;
    const p = el('p');
    if (page) p.append(inline(words.map((line, n) => (n === words.length - 1 ? line.trim().replace(/\\$/, '') : line.trimStart().replace(/(?<! ) $/, ''))).join('\n'), go, page));
    else words.forEach((line, n) => { if (n) p.append(/ {2}$|\\$/.test(words[n - 1]) ? el('br') : ' '); p.append(inline(line.trim().replace(/\\$/, ''), go)); });
    put(p);
    words = [];
  };
  while (i < lines.length) {
    const line = lines[i], fence = line.match(FENCE), head = line.match(HEAD), item = line.match(ITEM);
    if (!line.trim()) { flush(); i += 1; continue; }
    // (A line of = or - under words makes them a heading, in a page.)
    const under = page && words.length && line.match(/^\s{0,3}(=+|-+)\s*$/);
    if (under) {
      const h = el(under[1][0] === '=' ? 'h1' : 'h2');
      h.append(inline(words.map((w) => w.trim()).join(' '), go, page));
      words = [];
      i += 1;
      put(named(h, page));
      continue;
    }
    if (fence || head || RULE.test(line) || QUOTE.test(line) || item || isTable(lines, i)) flush();
    if (fence) {
      const code = [];
      // (Still being written, it runs to the end.)
      for (i += 1; i < lines.length && !lines[i].trim().startsWith(fence[1]); i += 1) code.push(lines[i]);
      const pre = el('pre');
      i += 1;
      pre.append(el('code', code.join('\n')));
      put(pre);
    } else if (head) { const h = el(page ? `h${head[1].length}` : head[1].length < 3 ? 'h3' : 'h4'); h.append(inline(head[2], go, page)); i += 1; put(page ? named(h, page) : h); }
    else if (RULE.test(line)) { i += 1; put(el('hr')); }
    else if (QUOTE.test(line) && depth < 6) {
      const inside = [];
      for (; i < lines.length && QUOTE.test(lines[i]); i += 1) inside.push(lines[i].replace(QUOTE, ''));
      const q = el('blockquote');
      blocks(inside, q, go, depth + 1, page);
      put(q);
    } else if (isTable(lines, i)) {
      const table = el('table'), box = Object.assign(el('div'), { className: 'table' }), wide = cells(line).length;
      const row = (text, tag) => { const tr = el('tr'), all = cells(text); for (let c = 0; c < wide; c += 1) { const cell = el(tag); cell.append(inline(all[c] ?? '', go, page)); tr.append(cell); } return tr; };
      table.append(row(line, 'th'));
      for (i += 2; i < lines.length && lines[i].includes('|') && lines[i].trim(); i += 1) table.append(row(lines[i], 'td'));
      box.append(table);
      put(box);
    } else if (item && depth < 6) {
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
        const li = el('li'), box = page && inside[0].match(/^\[([ xX])\]\s+/);
        if (box) inside[0] = inside[0].slice(box[0].length);
        blocks(inside, li, go, depth + 1, page);
        // Words alone sit in their item, not in a paragraph of their own.
        const first = li.firstElementChild;
        if (first?.tagName === 'P') {
          // (On a page, in a place of their own, apart from what's under them: what a long press picks.)
          const own = page && Object.assign(el('div'), { className: 'words' });
          own?.append(...first.childNodes);
          first.replaceWith(...(own ? [own] : first.childNodes));
        }
        if (box) {
          li.className = 'to-do';
          li.prepend(Object.assign(el('input'), { type: 'checkbox', checked: box[1] !== ' ' }));
        }
        list.append(li);
        // (A gap between its items doesn't end a list.)
        if (!lines[i]?.trim()) { const on = lines[i + 1]?.match(ITEM); if (on && on[1].length >= inset && on[1].length <= inset + 1) i += 1; }
      }
      put(list);
    } else { words.push(line); i += 1; }
  }
  flush();
}
// A heading's name in links to it, as GitHub's: its words, and a number if others have the same.
function named(h, page) {
  const id = slug(h.textContent), n = page.get(id) ?? 0;
  page.set(id, n + 1);
  h.dataset.part = n ? `${id}-${n}` : id;
  return h;
}
// A Markdown card's lines, drawn.
export function drawn(lines) {
  const out = document.createDocumentFragment();
  let top = 0;
  // (What some programs keep about the file at its start, between two lines of ---, as it is.)
  if (lines[0]?.trim() === '---') {
    const end = lines.findIndex((l, n) => n && /^(---|\.\.\.)\s*$/.test(l));
    if (end > 1 && lines.slice(1, end).every((l) => !l.trim() || /^\s|^[-#]|^[\w-]+\s*:/.test(l))) {
      const about = Object.assign(el('pre'), { className: 'about' });
      about.append(el('code', lines.slice(1, end).join('\n')));
      out.append(about);
      top = end + 1;
    }
  }
  // (Tabs set things in as four spaces would; in code they're left as they are.)
  let code = null;
  blocks(lines.slice(top).map((l) => {
    const fence = l.match(/^([ \t]*)(```+|~~~+)/);
    if (code) { if (l.trim().startsWith(code.mark)) code = null; else if (!code.inset) return l; } else if (fence) code = { mark: fence[2], inset: fence[1].includes('\t') };
    return l.replace(/\t/g, '    ');
  }), out, null, 0, new Map());
  return out;
}
// Words written with Markdown's marks, as they'd read without them.
export const plain = (text) => inline(text, null, true).textContent;
export function written(text, go) {
  const out = Object.assign(el('div'), { className: 'reply' });
  blocks(String(text).replace(/\r\n?/g, '\n').replace(/\t/g, '    ').split('\n'), out, go);
  return out;
}

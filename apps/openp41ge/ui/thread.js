// A thread card: a new thread and those before it, then the thread itself. It isn't a chat with an
// AI: it shows a history the app keeps and the tab's manager, an AI, curates (src/manager.rs).
import { cellsCard } from './cells.js';
import { quoteCard } from './quote.js';
import { codeCard } from './code-ref.js';
import { SUGGESTION } from './suggest-icons.js';
import { cellWords } from './table-draw.js';
import { diffText } from './word-diff.js';
import { written } from './written.js';
const { invoke } = window.__TAURI__.core;
const { emit, emitTo, listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const params = new URLSearchParams(location.search), CARD = params.get('card');

const AIS = { claude: { name: 'Claude', maker: 'Anthropic', tool: 'Claude Code', get: 'claude.com/claude-code', signIn: 'claude auth login' }, chatgpt: { name: 'ChatGPT', maker: 'OpenAI', tool: 'Codex', get: 'developers.openai.com/codex', signIn: 'codex login' } };
// What's shared, and with whom: the tab's documents (PDFs and Markdown), named in a list where each can be kept out, and what's
// written in its threads, which share it.
// A notice, which the user can put away, for that AI, in every thread on this Mac; the ⓘ by the box
// brings it back, or puts it away.
const TRIANGLE = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4 2.8 20h18.4zM12 10v4.5M12 17.2v.1"/></svg>';
const awayKey = (ai) => `thread-notice-away-${ai}`, isAway = (ai) => localStorage.getItem(awayKey(ai)) === '1';
function putAway(ai, away) {
  if (away) localStorage.setItem(awayKey(ai), '1'); else localStorage.removeItem(awayKey(ai));
  showAi();
  if (thread) showWho();
}
for (const b of document.querySelectorAll('.tell')) b.addEventListener('click', () => { const its = thread ? tab?.ai ?? thread.ai : ai; putAway(its, !isAway(its)); });
addEventListener('storage', (e) => { if (e.key?.startsWith('thread-notice-away-')) { showAi(); if (thread) showWho(); } });
function sharing(where, ai, list) {
  const words = el('span'), shut = Object.assign(el('button', 'shut'), { type: 'button', ariaLabel: 'Put this away (the ⓘ below brings it back)', innerHTML: '<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>' });
  shut.setAttribute('aria-label', 'Put this away');
  shut.addEventListener('click', () => putAway(ai, true));
  where.innerHTML = TRIANGLE;
  where.append(words, shut);
  where.hidden = isAway(ai);
  say(words, ai, list);
}
function say(where, ai, list) {
  const all = tab?.documents ?? [], read = all.filter((p) => !p.apart).length, { name, maker } = AIS[ai];
  // (A passage the user picked is sent even from a document kept out: said so.)
  const sent = `${about ? ', and the passage above, are' : ' is'} sent to ${maker}, and can be used in any of this tab’s threads.`;
  if (!all.length) return where.replaceChildren(`${name} can read PDFs, Markdown, tables, diagrams and code in this tab, but there are none yet, and it can’t see web pages. What you write${sent}`);
  // (A code card's, or one waiting, is its repository's code: read, never run, secrets never read.)
  const what = all.every((d) => d.kind === 'pdf') ? 'PDF' : all.every((d) => d.kind === 'table') ? 'table' : all.every((d) => d.kind === 'diagram') ? 'diagram' : all.every((d) => d.kind === 'code' || d.kind === 'codes') ? 'code card' : all.length === 1 ? 'Markdown' : 'document';
  const open = el('button', 'link', all.length === 1 ? (read ? `the ${what}` : what) : read === all.length ? `the ${all.length} ${what}s` : read ? `${read} of the ${all.length} ${what}s` : `${all.length} ${what}s`);
  open.type = 'button';
  open.addEventListener('click', () => (list.querySelector('.choose') ? list.replaceChildren() : choose(list)));
  where.replaceChildren(...(read ? [`${name} can read `, open, ` in this tab, but not web pages. What it reads, ${about ? '' : 'and '}what you write${about ? sent : `,${sent}`}`] : [`You’re keeping this tab’s `, open, ` out of threads, and ${name} can’t see web pages. What you write${sent}`]));
  if (list.querySelector('.choose')) choose(list);
}
function choose(list) {
  const box = el('div', 'sureness choose', 'What this tab’s threads can read. One you keep out isn’t read again, but what was read already can’t be taken back.');
  for (const p of tab?.documents ?? []) {
    const row = el('label'), tick = Object.assign(el('input'), { type: 'checkbox', checked: !p.apart });
    tick.addEventListener('change', () => emitTo('main', 'card-apart', { view: p.view, apart: !tick.checked }));
    row.append(tick, p.title);
    box.append(row);
  }
  const row = el('div'), done = el('button', 'small', 'Done');
  done.type = 'button';
  done.addEventListener('click', () => list.replaceChildren());
  row.append(done);
  box.append(row);
  list.replaceChildren(box);
}
// What a reply's AI read, in a line or so for each document, from what it did (src/reading.rs).
function readings(did) {
  const all = new Map();
  for (const d of (did ?? []).filter((d) => d.kind !== 'extension' && !['draft', 'make', 'suggest', 'revise', 'offer', 'rename', 'ask-repo', 'asked-repo'].includes(d.what))) {
    const one = all.get(d.view ?? d.title) ?? { title: d.title, note: d.kind === 'note' || d.kind === 'table' || d.kind === 'diagram' || d.kind === 'codecard', code: d.kind === 'code', files: new Set(), read: new Set(), see: new Set(), find: new Set() };
    all.set(d.view ?? d.title, one);
    if (d.what === 'open') one.opened = true; else if (d.what === 'find') one.find.add(d.text); else if (one.code) { if (d.file) one.files.add(d.file); } else for (let n = d.from; n <= d.to; n++) one[d.what].add(n);
  }
  const ranges = (set) => {
    const runs = [];
    for (const n of [...set].sort((a, b) => a - b)) if (runs.at(-1)?.[1] === n - 1) runs.at(-1)[1] = n; else runs.push([n, n]);
    return `page${set.size > 1 ? 's' : ''} ${runs.map(([a, b]) => (a === b ? a : `${a}–${b}`)).join(', ').replace(/, ([^,]*)$/, ' and $1')}`;
  };
  return [...all.values()].map((o) => {
    if (o.note) return `Read “${o.title}”`;
    // (Code: the files read, the first few by name, and what was searched for.)
    if (o.code) {
      const names = [...o.files].map((f) => f.split('/').pop()), files = names.length > 4 ? `${names.slice(0, 3).join(', ')} and ${names.length - 3} more files` : names.join(', ').replace(/, ([^,]*)$/, ' and $1');
      const parts = [files ? `read ${files}` : !o.opened && 'looked through the files', o.find.size && `searched for ${[...o.find].map((t) => `“${t}”`).join(', ')}`].filter(Boolean).join(', ');
      // (Opened, downloading it, as the user asked: said first.)
      if (o.opened) return `Opened “${o.title}”${parts ? `, and ${parts}` : ''}`;
      return `${parts[0].toUpperCase()}${parts.slice(1)} in “${o.title}”`;
    }
    const parts = [o.read.size && `read ${ranges(o.read)}`, o.see.size && `looked at ${ranges(o.see)}`, o.find.size && `searched for ${[...o.find].map((t) => `“${t}”`).join(', ')}`].filter(Boolean).join(', ');
    // (Nothing said of what was read: only that it was.)
    if (!parts) return `Read “${o.title}”`;
    return `${parts[0].toUpperCase()}${parts.slice(1)} in “${o.title}”`;
  });
}
// A draft preview it wrote (the last, if it wrote it again), with the way to it while it's there to be
// decided on, or what became of it.
let library = null;
const draftsIn = (did) => [...new Map((did ?? []).filter((d) => d.what === 'draft').map((d) => [d.view, d])).values()];
const wroteDraft = (d) => `Wrote a draft preview of “${d.title}”`;
function draftLine(d) {
  const box = el('div', 'did drafted'), all = library?.documents.flatMap((o) => o.variations) ?? [];
  const waits = all.some((v) => v.preview?.id === d.doc), nth = all.map((v) => v.drafts.findIndex((x) => x.id === d.doc)).find((n) => n >= 0);
  box.append(el('span', '', `${wroteDraft(d)}${!library || waits ? '' : nth ? `, accepted as Draft ${nth}` : ', since discarded or written again'}`));
  if (waits || nth) {
    const show = el('button', 'small', waits ? 'Show Preview' : 'Show');
    show.addEventListener('click', () => emitTo('main', 'draft-open', { doc: d.doc }));
    box.append(show);
  }
  // (An address can carry words away with it once it's pressed: never put there unsaid.)
  if (d.links?.length && (waits || nth)) box.append(el('p', 'links', `It has ${d.links.length === 1 ? 'a link' : `${d.links.length} links`} the document didn’t: ${d.links.join(', ')}`));
  return box;
}
// A Markdown document it made, with the way to it while it's kept.
// A kind of card it read, changed, tried or put back (reading.rs's making tools), once each, by name.
const EXT_DID = { read: 'Read the files of', change: 'Changed', try: 'Tried', restore: 'Put back an earlier version of' };
const extLines = (did) => [...new Set((did ?? []).filter((d) => d.kind === 'extension' && EXT_DID[d.what]).map((d) => `${EXT_DID[d.what]} “${d.title ?? 'a kind of card'}”`))];
const madeNotes = (did) => (did ?? []).filter((d) => d.what === 'make'), madeNote = (d) => `Made “${d.title}”`;
function noteLine(d) {
  const box = el('div', 'did drafted'), has = library?.documents.some((o) => o.id === d.doc);
  box.append(el('span', '', `${madeNote(d)}${!library || has ? '' : ', since deleted'}`));
  if (has) {
    const show = el('button', 'small', 'Open');
    show.addEventListener('click', () => emitTo('main', 'draft-open', { doc: d.doc }));
    box.append(show);
  }
  if (d.links?.length && has) box.append(el('p', 'links', `It has ${d.links.length === 1 ? 'a link' : `${d.links.length} links`}: ${d.links.join(', ')}`));
  return box;
}
// A card it offered to make, in a topic (the user's choice, 2026-12-22): under its reply, with the
// button that keeps it, which it then says it made.
function offerLine(m, d) {
  const box = el('div', 'did drafted offer'), keep = el('button', 'small go', 'Keep as a Card');
  keep.type = 'button';
  box.append(el('span', '', `“${d.title}”, as a card`), keep);
  keep.addEventListener('click', async () => {
    keep.disabled = true;
    try { await invoke('thread_offer_take', { id: thread.id, run: m.run, offer: m.did.indexOf(d) }); } catch (error) { keep.disabled = false; box.append(el('span', '', `It couldn’t be kept: ${error}`)); }
  });
  return box;
}
// A repository it asked to download, under its reply (the user's choice, 2026-12-25): a card of its
// own in the thread, apart from the reply's words, as it isn't the AI's to say or the app's. Nothing is
// downloaded until the user allows it here. It says exactly where from, and warns when it isn't an
// address the user gave themselves; once decided, it stays, keeping what was decided and when.
function repoAskLine(m, d) {
  const box = el('div', 'inline-card ask-repo'), head = el('div', 'head'), row = el('div', 'decide');
  head.append(el('b', '', 'Download a repository'));
  box.append(head, el('p', 'into', `Kept with this Mac’s other repositories, for any card to read${d.card ? `, and shown in code card ${d.card}` : ''}.`));
  row.append(el('code', 'where', d.from));
  if (d.what === 'asked-repo') {
    const at = d.at ? `, ${new Date(d.at).toLocaleString([], { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}` : '';
    head.append(el('span', `state ${d.state}`, `${d.state === 'allowed' ? 'Allowed' : 'Refused'}${at}`));
    box.append(row);
    return box;
  }
  head.append(el('span', 'state open', 'Waiting for you'));
  if (!d.named) box.append(el('p', 'unnamed', 'Not an address you gave: check it’s the one you mean.'));
  const decide = async (allow) => {
    for (const b of row.querySelectorAll('button')) b.disabled = true;
    try { await invoke('thread_repo_decide', { id: thread.id, run: m.run, ask: m.did.indexOf(d), allow }); }
    catch (error) { for (const b of row.querySelectorAll('button')) b.disabled = false; box.append(el('p', 'unnamed', `That couldn’t be done: ${error}`)); }
  };
  const refuse = el('button', 'small', 'Refuse'), allow = el('button', 'small go', 'Allow');
  for (const [b, yes] of [[refuse, false], [allow, true]]) { b.type = 'button'; b.addEventListener('click', () => decide(yes)); }
  row.append(refuse, allow);
  box.append(row);
  return box;
}
// Suggestions it made, each a thread of its own beside its passage (suggest.rs): a list, with how each
// stands, to open them from. What's known of them is asked for once, then kept up as they change.
const suggested = new Map(); // by id: { id, title, about, suggestion }, or null while it's asked for
const madeIn = (did) => (did ?? []).filter((d) => d.what === 'suggest');
async function knowSuggestions(ids) {
  for (const id of ids) if (!suggested.has(id)) suggested.set(id, null);
  for (const s of await invoke('suggestions', { ids })) suggested.set(s.id, s);
  if (thread) show(thread);
}
listen('thread', ({ payload }) => {
  if (!payload.suggestion || !suggested.has(payload.id)) return;
  suggested.set(payload.id, { id: payload.id, title: payload.title, about: payload.about, suggestion: payload.suggestion });
  if (thread && payload.id !== thread.id) show(thread);
});
function openSuggestion(s, where) {
  clearTimeout(here);
  here = setTimeout(() => { where.textContent = 'Open that draft in this tab first'; setTimeout(() => { if (thread) show(thread); }, 2500); }, 500);
  emit('passage-show', { ...s.about, card: CARD, thread: s.id });
}
function suggestLines(did) {
  const made = madeIn(did), ids = made.flatMap((d) => d.ids);
  if (!ids.length) return [];
  const unknown = ids.filter((id) => !suggested.has(id));
  if (unknown.length) knowSuggestions(unknown);
  const its = ids.map((id) => suggested.get(id)).filter(Boolean).sort((a, b) => a.about.parts[0].page - b.about.parts[0].page || a.about.parts[0].start - b.about.parts[0].start), left = its.filter((s) => s.suggestion.state === 'open').length;
  const box = el('div', 'suggestions');
  box.append(el('div', 'did', `${ids.length} suggestion${ids.length === 1 ? '' : 's'} for “${made[0].title}”${!its.length ? '' : left ? `, ${left === ids.length ? (left === 1 ? '' : 'all ') : `${left} `}to decide` : ', all decided'}`));
  for (const s of its) {
    const row = el('button', s.suggestion.state);
    row.type = 'button';
    row.innerHTML = SUGGESTION[s.suggestion.state].icon;
    const where = el('small', '', [s.suggestion.state !== 'open' && SUGGESTION[s.suggestion.state].name, s.about.kind !== 'note' && `Page ${s.about.parts[0].page}`].filter(Boolean).join(' · '));
    row.append(el('span', '', s.title), where);
    row.addEventListener('click', () => openSuggestion(s, where));
    box.append(row);
  }
  return [box];
}
const revised = (did) => [...(did?.some((d) => d.what === 'revise') ? ['Changed the suggested wording'] : []), ...(did ?? []).filter((d) => d.what === 'rename').map((d) => `Renamed the topic “${d.title}”`)];
const readLines = (did) => [...[...readings(did), ...revised(did), ...extLines(did)].map((text) => el('div', 'did', text)), ...suggestLines(did), ...draftsIn(did).map(draftLine), ...madeNotes(did).map(noteLine)];
const knowLibrary = (now) => { library = now; if (thread) show(thread); };
listen('library-changed', ({ payload }) => knowLibrary(payload.library));
invoke('library').then(knowLibrary, () => {});
// The card's tab: its AI, once it has one, and how many threads it has.
let tab = null, about = null, from = null; // (and the passage it's about, if it is; and the PDF card's view it's begun from)
const lookAtTab = async () => {
  tab = await invoke('thread_tab').catch(() => null);
  if (tab?.ai) ai = tab.ai;
  showAi();
  if (thread) showWho();
};
listen('tab-ai', () => lookAtTab());
// Asked before the tab's AI is changed with threads in it, or a thread is given to another.
function sure(where, words, yes, no, go) {
  const box = el('div', 'sureness', words), row = el('div'), keep = el('button', 'small', no), change = el('button', 'small go', yes);
  for (const b of [keep, change]) b.type = 'button';
  row.append(keep, change);
  box.append(row);
  keep.addEventListener('click', () => box.remove());
  change.addEventListener('click', async () => { change.disabled = true; try { await go(); box.remove(); } catch (error) { change.disabled = false; row.before(el('p', '', `${error}`)); } });
  where.replaceChildren(box);
  keep.focus();
}
const both = (to, had) => `so both ${AIS[had].maker} and ${AIS[to].maker} will have this data.`;
const changeAi = (to, where) => sure(where, `${AIS[to].name} will be given this tab’s threads, and can read its documents, from now on. ${AIS[tab.ai].name} has already seen what’s in the threads, ${both(to, tab.ai)}`, `Use ${AIS[to].name}`, `Keep ${AIS[tab.ai].name}`, () => invoke('thread_tab_ai', { ai: to }));

// --- A new thread -------------------------------------------------------------------------------

// Which AI: the one chosen last, kept on this Mac for every new thread.
let ai = AIS[localStorage.getItem('thread-ai')] ? localStorage.getItem('thread-ai') : 'claude';
let states = {}; // each AI's: ready, missing or signed-out, once known
const ask = $('ask'), start = $('start');
function showAi() {
  for (const b of $('ai').children) b.classList.toggle('on', b.dataset.ai === ai);
  sharing($('shared'), ai, $('lists'));
  const { name, tool, get, signIn } = AIS[ai];
  $('problem').textContent = states[ai] === 'missing' ? `${name} works here through ${tool}, which isn’t on this Mac. Get it from ${get}, then come back to this card.`
    : states[ai] === 'signed-out' ? `${tool} isn’t signed in. Run “${signIn}” in Terminal, then come back to this card.` : '';
  start.disabled = !ask.value.trim() || (states[ai] ?? 'ready') !== 'ready';
}
const look = () => invoke('ais').then((found) => { states = found; showAi(); });
for (const b of $('ai').children) b.addEventListener('click', async () => {
  const to = b.dataset.ai;
  if (to === ai) return;
  // (One for the whole tab: with threads in it, the user's asked first.)
  if (tab?.ai && tab.threads) return changeAi(to, $('problem'));
  ai = to;
  localStorage.setItem('thread-ai', ai);
  if (tab?.ai) await invoke('thread_tab_ai', { ai }).catch(() => {});
  showAi();
  ask.focus({ preventScroll: true });
});

// (Chosen in Settings, or in another card: taken by a card with nothing written in it yet, such as
// the one kept ready for the foot.)
addEventListener('storage', (e) => { if (e.key === 'thread-ai' && AIS[e.newValue] && !tab?.ai && !thread && !ask.value.trim()) { ai = e.newValue; showAi(); } });

// A box grows with what's typed; Return sends it (Shift-Return a new line).
function box(field, form, changed) {
  const fit = () => { field.style.height = 'auto'; field.style.height = `${field.scrollHeight}px`; changed(); };
  field.addEventListener('input', fit);
  field.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); form.requestSubmit(); } });
  return fit;
}
const fitAsk = box(ask, $('compose'), showAi);
$('compose').addEventListener('submit', async (e) => {
  e.preventDefault();
  if (start.disabled) return;
  start.disabled = true; // (pressed twice, one thread)
  try { open(await invoke('thread_send', { id: null, ai, text: ask.value, about })); ask.value = ''; fitAsk(); } catch (error) { $('problem').textContent = `The thread couldn’t be started: ${error}`; start.disabled = false; }
});

const when = (at) => {
  const d = new Date(at), days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 864e5);
  return days <= 0 ? d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : days === 1 ? 'Yesterday' : d.toLocaleDateString([], { day: 'numeric', month: 'short', ...(days > 300 && { year: 'numeric' }) });
};
const BIN = '<svg viewBox="0 0 24 24"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/></svg>';
async function showList() {
  const list = await invoke('threads_list');
  $('recent').hidden = !list.length;
  $('none').hidden = !!list.length;
  $('threads').replaceChildren(...list.map((t) => {
    const row = el('div', 'row');
    row.tabIndex = 0;
    row.setAttribute('role', 'button');
    row.append(el('b', '', t.title), el('span', '', `${AIS[t.ai]?.name ?? ''} · ${t.busy ? 'Writing…' : when(t.used)}${t.last ? ` · ${t.mine ? 'You: ' : ''}${t.last}` : ''}`));
    const go = () => invoke('thread_get', { id: t.id }).then(open, (error) => { showList(); $('problem').textContent = `${error}`; });
    row.addEventListener('click', go);
    row.addEventListener('keydown', (e) => { if (e.target === row && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); go(); } });
    const bin = Object.assign(el('button', 'bin'), { innerHTML: BIN, ariaLabel: 'Delete the thread' });
    bin.addEventListener('click', (e) => {
      e.stopPropagation();
      // Asked first, in its row.
      const sure = el('div', 'sure'), yes = el('button', 'small red', 'Delete'), no = el('button', 'small', 'Keep');
      sure.append(no, yes);
      bin.replaceWith(sure);
      no.addEventListener('click', (e) => { e.stopPropagation(); sure.replaceWith(bin); });
      yes.addEventListener('click', (e) => { e.stopPropagation(); invoke('thread_delete', { id: t.id }).finally(showList); });
      no.focus();
    });
    row.append(bin);
    return row;
  }));
}

// --- A thread -----------------------------------------------------------------------------------

let thread = null;
// One of the AI's suggestions: the wording it'd have, what's new in it marked, after why and any
// talk about it; and the user's decision, which can be changed until the last of those made with it is settled.
let deciding = false;
async function showSuggestion() {
  const box = $('suggestion'), s = thread?.suggestion;
  box.hidden = !s;
  if (!s) return;
  const was = thread.about.parts.map((p) => p.text).join('\n'), words = el('p', 'now');
  if (s.now) {
    let at = 0;
    for (const { added } of diffText(was, s.now).flatMap((c) => c.parts)) if (added) { words.append(s.now.slice(at, added.start), el('mark', '', s.now.slice(added.start, added.end))); at = added.end; }
    words.append(s.now.slice(at));
  } else words.append(el('i', '', 'Take this out'));
  const row = el('div', 'decide'), state = el('span', `state ${s.state}`);
  const button = (name, to, className = 'small') => {
    const b = Object.assign(el('button', className, name), { type: 'button', disabled: deciding });
    b.addEventListener('click', async () => {
      deciding = true;
      showSuggestion();
      try { await invoke('suggestion_decide', { id: thread.id, state: to }); $('unsent').textContent = ''; } catch (error) { $('unsent').textContent = `That couldn’t be kept: ${error}`; }
      deciding = false;
      showSuggestion();
    });
    return b;
  };
  if (s.state === 'open') row.append(button('Reject', 'rejected'), button('Accept', 'accepted', 'small go'));
  else {
    state.innerHTML = SUGGESTION[s.state].icon;
    state.append(s.applied && s.state === 'accepted' ? 'Accepted, for the next draft' : SUGGESTION[s.state].name);
    row.append(state);
    if (!s.applied) row.append(button('Change', 'open', 'link'));
  }
  box.replaceChildren(el('b', '', 'Suggested'), words, row);
  if (s.state === 'open') return;
  // On to the next one still to decide, in the order they come in the document.
  const id = thread.id, all = await invoke('suggestions_with', { id });
  if (thread?.id !== id || !thread.suggestion || thread.suggestion.state === 'open' || row.querySelector('.next')) return;
  const open = all.filter((o) => o.suggestion.state === 'open'), i = all.findIndex((o) => o.id === id), to = open.find((o) => all.indexOf(o) > i) ?? open[0];
  if (!to) return;
  const b = Object.assign(el('button', 'small next', `Next of ${open.length} Left`), { type: 'button' });
  b.addEventListener('click', () => openSuggestion(to, b));
  row.append(b);
}
const KIND_NAMES = { note: 'Markdown', table: 'table', diagram: 'diagram', code: 'code card', pdf: 'PDF' };
const PLUS = '<svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>';
// The passage it's about: among its page's words (`among`), to change, until something's asked.
function showAbout(where, among = null) {
  if (!about) return where.replaceChildren();
  const pages = about.parts.map((p) => p.page), head = el('header');
  const span = (p) => (p.from === p.to ? `line ${p.from}` : `lines ${p.from}–${p.to}`);
  const go = Object.assign(el('button', 'where', about.kind === 'code' && about.parts[0].whole ? about.parts[0].file.split('/').pop() : about.kind === 'code' && about.parts[0].said ? `${about.parts[0].file.split('/').pop()}, “${about.parts[0].said.title}”` : about.kind === 'code' ? `${about.parts[0].file.split('/').pop()}, ${about.parts[0].token ? `${about.parts[0].token.text}, line ${about.parts[0].token.line}` : span(about.parts[0])}` : about.kind === 'note' || about.kind === 'table' ? about.title : `${about.title}, page${pages.at(-1) > pages[0] ? `s ${pages[0]}–${pages.at(-1)}` : ` ${pages[0]}`}`), { type: 'button' });
  go.addEventListener('click', () => inPdf(go, false));
  head.append(el('b', '', 'About'), go);
  // Cells of a table, among the rows round them (cells.js).
  if (among?.cells) {
    head.append(el('span', 'hint', 'Click or drag over cells to change it'));
    return where.replaceChildren(head, cellsCard(among.cells, about.parts, (cells) => {
      about.parts = cells.map(({ row, column }) => ({ row, column, text: cellWords(among.cells, row, column) }));
      ask.placeholder = cells.length > 1 ? 'Ask about these cells…' : 'Ask about this cell…';
      emit('passage-moved', { view: from, parts: about.parts });
    }));
  }
  // A code card's file, by its path (the user's choice, 2026-12-28).
  if (among?.file) return where.replaceChildren(head, el('p', 'words path', among.file));
  // Words of a code card's explanation of a part, among the rest of it, by its pins (the user's
  // choice, 2026-12-28: kept to that part's explanation).
  if (among?.said) {
    head.append(el('span', 'hint', 'Drag the pins to change it'));
    const [part] = about.parts;
    return where.replaceChildren(head, quoteCard({ text: among.said.text, breaks: [], start: part.said.start, end: part.said.end }, (start, end) => {
      part.said = { ...part.said, start, end, text: among.said.text.slice(start, end) };
      emit('passage-moved', { view: from, parts: about.parts });
    }));
  }
  // Code, picked a statement at a time, a level at a time (code-ref.js).
  if (among?.code) {
    head.append(el('span', 'hint', 'Click statements to take them in, or step into a block'));
    const box = el('div', 'among code-ref', 'Reading the file…');
    where.replaceChildren(head, box);
    invoke('code_levels', { id: among.code.id, file: among.code.file }).then(({ lines, rows }) => {
      if (!box.isConnected) return;
      box.replaceWith(codeCard({ ...among.code, lines, rows }, (parts) => {
        about.parts = parts;
        const [p] = parts;
        go.textContent = `${p.file.split('/').pop()}, ${p.token ? `${p.token.text}, line ${p.token.line}` : parts.length > 1 ? `${parts.length} pieces` : span(p)}`;
        ask.placeholder = p.token ? `Ask about ${p.token.text}…` : 'Ask about this code…';
        emit('passage-moved', { view: from, parts });
      }));
    }, (error) => { box.textContent = `The file can’t be read: ${error}`; });
    return;
  }
  if (among) {
    head.append(el('span', 'hint', 'Drag the pins to change it'));
    const [part] = about.parts;
    // (`at`: where the words it's among begin, if they're only some of the page's.)
    const { at = 0 } = among;
    return where.replaceChildren(head, quoteCard({ ...among, start: part.start - at, end: part.end - at }, (start, end) => {
      Object.assign(part, { start: start + at, end: end + at, text: among.text.slice(start, end) });
      emit('passage-moved', { view: from, parts: about.parts });
    }));
  }
  if (thread) {
    const more = Object.assign(el('button', 'another'), { type: 'button', ariaLabel: 'Start another thread about this', innerHTML: PLUS });
    more.addEventListener('click', () => inPdf(go, true));
    head.append(more);
  }
  const words = el('p', 'words', about.parts.map((p) => p.text.replace(/\s+/g, ' ').trim()).join('\n'));
  words.addEventListener('click', () => { if (getSelection().isCollapsed) words.classList.toggle('open'); });
  where.replaceChildren(head, words);
}
// Asked of the PDF's own card, which says it's there; if none does, the PDF isn't open.
let here = 0;
function inPdf(go, another) {
  clearTimeout(here);
  here = setTimeout(() => { const was = go.textContent; go.textContent = `Open the ${KIND_NAMES[about.kind] ?? 'PDF'} in this tab first`; setTimeout(() => { go.textContent = was; }, 2500); }, 500);
  emit('passage-show', { ...about, card: CARD, another });
}
listen('passage-here', ({ payload }) => { if (payload.card === CARD) clearTimeout(here); });
// What a PDF's card leaves this one, through the window's page: a passage to ask about, whatever's
// typed already kept, or the thread about one.
function takeLeft() {
  const key = `thread-take-${CARD}`, left = JSON.parse(localStorage.getItem(key) ?? 'null');
  if (!left) return false;
  localStorage.removeItem(key);
  if (left.say) { sayFirst(left); return true; }
  if (left.thread) { invoke('thread_get', { id: left.thread }).then(open, (error) => { $('problem').textContent = `${error}`; }); return true; }
  ({ about, from } = left);
  document.body.classList.add('asking');
  showAbout($('about'), left.among);
  ask.placeholder = about.kind === 'code' && about.parts[0]?.whole ? 'Ask about this file…' : about.kind === 'code' && about.parts[0]?.said ? 'Ask about this…' : about.kind === 'code' ? (about.parts[0]?.token ? `Ask about ${about.parts[0].token.text}…` : 'Ask about this code…') : about.kind === 'table' ? (about.parts.length > 1 ? 'Ask about these cells…' : 'Ask about this cell…') : 'Ask about this passage…';
  showAi();
  ask.focus({ preventScroll: true });
  return true;
}
// Words put in its box, and sent if the tab has its AI: with none yet, which company gets them is the
// user's to choose first, here. (Its card may not be in its tab yet.)
async function sayFirst({ say: words, send }) {
  ask.value = words;
  fitAsk();
  ask.focus({ preventScroll: true });
  for (let i = 0; i < 20 && !tab; i++) { if (i) await new Promise((done) => { setTimeout(done, 150); }); await lookAtTab(); }
  await look();
  if (send && tab?.ai && !thread && ask.value === words) $('compose').requestSubmit();
}
addEventListener('storage', (e) => { if (e.key === `thread-take-${CARD}` && e.newValue && !thread) takeLeft(); });
const writing = new Map(); // each reply being written, by its task: { text, el, box }
const talk = $('talk'), next = $('next');
function open(t) {
  thread = null;
  if (from) emit('passage-done', { view: from });
  about = from = null;
  writing.clear();
  document.body.classList.remove('asking');
  document.body.classList.add('talking');
  $('its-about').replaceChildren();
  show(t);
  // (A suggestion not talked about yet begins at why it's made.)
  talk.scrollTop = t.suggestion && t.messages.length < 2 ? 0 : talk.scrollHeight;
  // Its card is this thread's now, named after it, and comes back with it next time.
  emitTo('main', 'thread-card', { card: CARD, thread: t.id, title: t.title, suggestion: t.suggestion ? t.about.doc : null });
  // (What was typed in a suggestion's card, which another's takes the place of.)
  next.value = sessionTyped(t.id) ?? next.value;
  next.dispatchEvent(new Event('input'));
  lookAtTab();
  next.focus();
}
const typedKey = (id) => `thread-typed-${id}`, sessionTyped = (id) => localStorage.getItem(typedKey(id));
$('next').addEventListener('input', () => { if (!thread?.suggestion) return; if ($('next').value.trim()) localStorage.setItem(typedKey(thread.id), $('next').value); else localStorage.removeItem(typedKey(thread.id)); });
const atEnd = () => talk.scrollHeight - talk.scrollTop - talk.clientHeight < 40;
// The AI it's with, and what's shared; and if it's been brought to a tab with another, whether to
// give it that one.
function showWho() {
  const with_ = tab?.ai ?? thread.ai, ask = thread.confirm;
  $('who').textContent = AIS[with_].name;
  sharing($('sharing'), with_, $('switch'));
  $('more').hidden = !!ask;
  if (ask) $('sharing').hidden = true;
  if (!ask) { if ($('switch').dataset.brought) { $('switch').replaceChildren(); delete $('switch').dataset.brought; } return; }
  if ($('switch').dataset.brought) return;
  $('switch').dataset.brought = 1;
  const id = thread.id, had = ask.seen.map((a) => AIS[a].name).join(' and ');
  sure($('switch'), `This tab uses ${AIS[ask.uses].name}, and this thread was with ${had}. To go on with it here, ${AIS[ask.uses].name} will be given it, ${both(ask.uses, ask.seen[0])}`, `Give It to ${AIS[ask.uses].name}`, 'Not Now', async () => show(await invoke('thread_get', { id, sure: true })));
  // (Not now: back to the list, the thread as it was.)
  $('switch').querySelector('button').addEventListener('click', () => { delete $('switch').dataset.brought; close(); });
}
$('who').addEventListener('click', () => {
  if ($('switch').childElementCount) return $('switch').replaceChildren();
  if (tab?.ai) changeAi(tab.ai === 'claude' ? 'chatgpt' : 'claude', $('switch'));
});
const working = (words) => { const w = Object.assign(el('div', 'working'), { innerHTML: '<i></i>' }); w.append(words); return w; };
function show(t) {
  const stay = atEnd();
  thread = t;
  showSuggestion();
  if (t.about && about) about.doc = t.about.doc; // (a preview written again since)
  if (t.about && !about) { about = t.about; showAbout($('its-about')); }
  const all = [], name = AIS[tab?.ai ?? t.ai].name, still = new Set();
  // What's being done for each message that's not been answered, under it.
  const trouble = (words, problem) => {
    const box = el('div', 'trouble'), again = el('button', 'small', 'Try Again');
    again.addEventListener('click', () => { again.disabled = true; invoke('thread_retry', { id: t.id }).catch(() => { again.disabled = false; }); });
    box.append(el('span', '', words), again);
    return box;
  };
  const how = (m) => {
    const b = el('button', 'link how', m.by === 'manager' ? 'Answered by the manager' : 'How this was answered');
    b.addEventListener('click', () => openRecord(m.run));
    return b;
  };
  t.messages.forEach((m, i) => {
    if (m.by === 'user') {
      all.push(el('div', `mine${m.state === 'waiting' ? ' waiting' : m.state === 'cancelled' ? ' off' : ''}`, m.text));
      const after = t.messages[i + 1];
      // Not decided yet: said once, under the last of those together. (Not with the manager stopped.)
      if (m.state === 'queued' && !t.problem && !(after?.by === 'user' && after.state === 'queued')) all.push(working(`${name} is thinking…`));
      if ((m.state === 'stopped' || m.state === 'cancelled') && !t.messages.some((o) => o.to?.includes(m.id))) all.push(el('div', 'under', m.state === 'stopped' ? 'Stopped' : 'Cancelled'));
      // One problem said once, under the last message it stopped.
      if (m.state === 'failed' && !(after?.by === 'user' && after.state === 'failed' && after.problem === m.problem)) all.push(trouble(m.problem ?? 'This wasn’t answered.'));
      return;
    }
    if (m.waiting) {
      const box = el('div', 'waits'), cancel = el('button', 'link', 'Cancel');
      box.append(el('i'), el('span', '', m.text), cancel);
      cancel.addEventListener('click', () => { cancel.disabled = true; for (const message of m.to) invoke('thread_cancel', { id: t.id, message }); });
      all.push(box);
      return;
    }
    if (m.working) {
      // (Kept from one drawing to the next, so what's already written isn't drawn again.)
      const had = t.live?.[m.run] ?? '', one = writing.get(m.run) ?? { text: '' };
      if (had.length > one.text.length) one.text = had;
      still.add(m.run);
      writing.set(m.run, one);
      one.el = written(one.text, goTo);
      one.box = el('div');
      one.box.append(...readLines(m.did), one.el, working(doingWords.get(m.run) ?? `${AIS[m.by].name} is ${one.text ? 'writing' : 'thinking'}…`));
      all.push(one.box);
      return;
    }
    const box = el('div', 'answer');
    const reply = written(m.text, goTo);
    reply.classList.add('reply');
    if (m.stopped) reply.append(el('p', 'cut', m.text ? 'Stopped there.' : 'Stopped before it wrote anything.'));
    box.append(...readLines(m.did), reply, ...(m.did ?? []).filter((d) => d.what === 'offer').map((d) => offerLine(m, d)),
      ...(m.did ?? []).filter((d) => d.what === 'ask-repo' || d.what === 'asked-repo').map((d) => repoAskLine(m, d)));
    if (m.run) box.append(how(m));
    all.push(box);
  });
  // The manager itself stopped: said at the end, wherever something waits on it. Nothing goes round it.
  if (t.problem && t.messages.some((m) => m.state === 'queued' || m.state === 'waiting')) all.push(trouble(`Nothing new will be started in this tab until this is sorted out. ${t.problem}`));
  for (const task of writing.keys()) if (!still.has(task)) writing.delete(task);
  $('said').replaceChildren(...all);
  showWho();
  showButton();
  if (stay) talk.scrollTop = talk.scrollHeight;
}
// Drawn once a frame, however many pieces arrive in it.
let drawing = 0;
function drawWriting() {
  drawing = 0;
  const stay = atEnd();
  for (const [task, one] of writing) {
    if (!one.fresh) continue;
    one.fresh = false;
    const now = written(one.text, goTo);
    one.el.replaceWith(now);
    one.el = now;
    one.box.lastChild.lastChild.textContent = doingWords.get(task) ?? `${AIS[tab?.ai ?? thread.ai].name} is writing…`;
  }
  if (stay) talk.scrollTop = talk.scrollHeight;
}
// A link in a reply, its address shown beside it: opened in a web card, if the user presses it.
const goTo = (url) => emitTo('main', 'address-open', { url, card: null });

// What it's doing as it goes, said on its working line (the user's ask, 2026-12-28): reading a file,
// writing a card and how far it's got, and so on; nothing said, as before.
const doingWords = new Map();
listen('thread-doing', ({ payload }) => {
  if (payload.words) doingWords.set(payload.task, `${payload.words}…`); else doingWords.delete(payload.task);
  const one = payload.id === thread?.id && writing.get(payload.task);
  if (!one?.box) return;
  const line = one.box.lastChild?.lastChild;
  if (line) line.textContent = doingWords.get(payload.task) ?? `${AIS[tab?.ai ?? thread.ai].name} is ${one.text ? 'writing' : 'thinking'}…`;
});
listen('thread-piece', ({ payload }) => {
  const one = payload.id === thread?.id && writing.get(payload.task);
  if (!one || payload.from > one.text.length) return;
  if (payload.from + payload.text.length <= one.text.length) return;
  one.text = one.text.slice(0, payload.from) + payload.text;
  one.fresh = true;
  drawing ||= setTimeout(drawWriting, 30);
});
listen('thread', ({ payload }) => { if (payload.id === thread?.id) show(payload); else if (!thread) showList(); });
// Back to the list, the card no thread's.
function close() {
  thread = about = null;
  showAbout($('about'));
  ask.placeholder = 'Ask your AI anything…';
  writing.clear();
  document.body.classList.remove('talking');
  emitTo('main', 'thread-card', { card: CARD, thread: null, title: 'New thread card' });
  showList();
  lookAtTab();
}
listen('thread-gone', ({ payload }) => { if (payload === thread?.id) close(); else if (!thread) showList(); });

// --- The record: what the manager was given and decided, and its sub agents -----------------------

const seconds = (ms) => (ms < 9950 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms / 1000)} s`);
function entryOf(e, titles) {
  const box = el('div', 'entry'), top = el('div', 'top');
  const named = (id) => titles[id] ?? 'a deleted thread', short = (text) => (text?.length > 120 ? `${text.slice(0, 120)}…` : text ?? '');
  const line = (text, className = '') => box.append(el('p', className, text));
  const fold = (title, text) => { if (!text) return; const d = el('details'); d.append(el('summary', '', title), el('pre', '', text)); box.append(d); };
  const who = { manager: 'Manager', task: 'Sub agent', user: 'You', late: 'openp41ge' }[e.kind] ?? e.kind;
  top.append(el('b', '', who), el('span', '', [AIS[e.ai]?.name, e.took != null && seconds(e.took)].filter(Boolean).join(' · ')), el('span', '', new Date(e.at).toLocaleString([], { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', second: '2-digit' })));
  box.append(top);
  if (e.kind === 'manager') {
    for (const d of e.decided ?? []) {
      const asked = d.messages.map((m) => `“${short(m.text)}”`).join(', ');
      // (A thread's named after its first message: not said twice.)
      const place = d.messages.length === 1 && d.messages[0].text.startsWith(named(d.thread).replace(/…$/, '')) ? '' : `In “${named(d.thread)}”, `;
      line(`${place}${asked}: ${d.do === 'answer' ? `answered it: “${d.text}”` : d.do === 'wait' ? `has it wait for ${d.after.map((a) => `“${short(a.text)}”`).join(', ')}, saying “${d.text}”` : `gave it to a sub agent${d.task ? `: ${d.task}` : ''}`}`);
      for (const q of d.quotes) line(`Quoted from “${named(q.thread)}”: “${short(q.words)}” (${q.why})`, 'dim');
      for (const x of d.stop) line(`Stopped: “${short(x.text)}”`, 'dim');
      if (d.reason) line(`Why: ${d.reason}`, 'dim');
    }
    if (e.problem) line(e.refused ? `Its answer couldn’t be used: ${e.problem}.` : e.problem, 'bad');
    let given = e.given;
    try { given = JSON.stringify(JSON.parse(e.given), null, 2); } catch {}
    fold('What it was given', given);
    fold('What it answered', e.refused);
  } else if (e.kind === 'task') {
    line(`Wrote a reply in “${named(e.thread)}”.${e.stopped ? ' It was stopped.' : ''}`);
    for (const text of [...readings(e.did), ...revised(e.did), ...extLines(e.did), ...madeIn(e.did).map((d) => `Made ${d.ids.length} suggestion${d.ids.length === 1 ? '' : 's'} for “${d.title}”`), ...draftsIn(e.did).map(wroteDraft), ...madeNotes(e.did).map(madeNote)]) line(`${text}.`, 'dim');
    if (e.problem) line(e.problem, 'bad');
    fold('What it was given', e.given);
    fold('What it was told of itself', e.about);
    fold('What it wrote', e.reply);
  } else if (e.kind === 'late') line(`Gave up on a message in “${named(e.thread)}” that had waited too long.`);
  else line(e.did === 'ai' ? `Changed this tab’s AI to ${AIS[e.to].name}${e.from ? ` from ${AIS[e.from].name}` : ''}.` : e.did === 'stop' ? `Stopped what was being answered in “${named(e.thread)}”.` : `Cancelled a message in “${named(e.thread)}”.`);
  return box;
}
// All that's gone from this tab and to whom, in one place, over the whole record.
function shared(entries) {
  const box = el('div', 'entry');
  box.append(el('p', '', 'What this tab has shared'));
  box.firstChild.style.fontWeight = 600;
  for (const ai of Object.keys(AIS)) {
    const its = entries.filter((e) => e.ai === ai);
    if (!its.length) continue;
    box.append(el('p', '', `With ${AIS[ai].maker}: what’s written in its threads, the passages they’re about, and the names of the documents threads can read.`));
    for (const text of readings(its.flatMap((e) => e.did ?? []))) box.append(el('p', 'dim', `${text}.`));
  }
  box.append(el('p', 'dim', 'What can’t be promised: what’s read is in its maker’s hands, and a document written to mislead can make an answer wrong. Check what matters against the page.'));
  return box;
}
let recorded = null; // (what the record shows: { run } for one reply's, null for the tab's)
async function openRecord(run = null) {
  recorded = { run };
  if (!document.body.classList.contains('recording')) $('record').scrollTop = 0;
  document.body.classList.add('recording');
  // (What's under it can't be reached meanwhile.)
  for (const under of [document.querySelector('main'), $('thread')]) under.inert = true;
  if (!$('record').contains(document.activeElement)) $('record-close').focus({ preventScroll: true });
  $('record-title').textContent = run ? 'How this was answered' : 'What the manager did in this tab';
  const { entries, titles } = await invoke('thread_record', { id: thread?.id ?? null, run }).catch(() => ({ entries: [], titles: {} }));
  const stay = $('record').scrollHeight - $('record').scrollTop - $('record').clientHeight < 40;
  $('entries').replaceChildren(...(run || !entries.length ? [] : [shared(entries)]), ...entries.map((e) => entryOf(e, titles)));
  if (!entries.length) $('entries').append(el('p', 'empty', 'Nothing yet. Everything the manager is given and decides will show here.'));
  if (!run && stay) $('record').scrollTop = $('record').scrollHeight;
}
listen('record-open', ({ payload }) => { if (payload.card === CARD) openRecord(); });
listen('tab-record', ({ payload }) => { if (recorded && !recorded.run && payload === tab?.tab && !document.querySelector('#entries details[open]')) openRecord(); });
function closeRecord() {
  recorded = null;
  document.body.classList.remove('recording');
  for (const under of [document.querySelector('main'), $('thread')]) under.inert = false;
  (thread ? next : ask).focus({ preventScroll: true });
}
$('record-close').addEventListener('click', closeRecord);
addEventListener('keydown', (e) => { if (e.key === 'Escape' && recorded) { e.preventDefault(); closeRecord(); } });
// (Pressed outside it, on the edge of the card under it.)
addEventListener('pointerdown', (e) => { if (recorded && e.target !== $('record') && !$('record').contains(e.target)) { e.preventDefault(); closeRecord(); } });

// --- Writing more ---------------------------------------------------------------------------------

// One button, never two (the user's choice, 2026-12-19): Stop while a reply is being written, and
// Send otherwise, or once something's written, which then joins the queue.
let stopShown = 0;
function showButton() {
  const words = !!next.value.trim(), doing = thread?.messages.some((m) => m.state === 'working' || (m.state === 'queued' && !thread.problem)), stop = !!doing && !words;
  if (stop && $('stop').hidden) stopShown = performance.now();
  $('stop').hidden = !stop;
  $('send').hidden = stop;
  $('send').disabled = !words;
}
const fitNext = box(next, $('more'), showButton);
// (Measured again at its new width, as the card's resized, or first given its size.)
let wide = innerWidth;
addEventListener('resize', () => { if (wide !== innerWidth) { wide = innerWidth; fitAsk(); fitNext(); } });
$('more').addEventListener('submit', async (e) => {
  e.preventDefault();
  const text = next.value;
  if (!text.trim()) return;
  next.value = '';
  localStorage.removeItem(typedKey(thread.id));
  fitNext();
  // (Kept in the box if it couldn't be sent, over anything typed since.)
  $('unsent').textContent = '';
  try { show(await invoke('thread_send', { id: thread.id, ai: null, text })); talk.scrollTop = talk.scrollHeight; } catch (error) {
    next.value = [text, next.value].filter(Boolean).join('\n');
    fitNext();
    // (There until something else is sent.)
    $('unsent').textContent = `That wasn’t sent: ${error}`;
  }
});
$('stop').addEventListener('click', () => {
  // (Send pressed twice: the second press lands on Stop, just put in its place.)
  if (performance.now() - stopShown < 500) return;
  invoke('thread_stop', { id: thread.id });
  next.focus();
});

// The card with the keys has its box ready to type in.
addEventListener('focus', () => {
  lookAtTab();
  if (!thread) { look(); showList(); }
  if (document.activeElement === document.body && getSelection().isCollapsed) (thread ? next : ask).focus({ preventScroll: true });
});

showAi();
lookAtTab();
const mine = params.get('thread');
if (takeLeft()) look();
else if (mine) invoke('thread_get', { id: mine }).then(open, () => { look(); showList(); });
else { look(); showList(); ask.focus({ preventScroll: true }); }

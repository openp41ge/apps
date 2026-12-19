// A thread card: a new thread and those before it, then the thread itself (src/threads.rs keeps it
// and runs the user's AI; this shows it).
import { written } from './written.js';
const { invoke } = window.__TAURI__.core;
const { emitTo, listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const el = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });
const params = new URLSearchParams(location.search), CARD = params.get('card');

const AIS = { claude: { name: 'Claude', maker: 'Anthropic', tool: 'Claude Code', get: 'claude.com/claude-code', signIn: 'claude auth login' }, chatgpt: { name: 'ChatGPT', maker: 'OpenAI', tool: 'Codex', get: 'developers.openai.com/codex', signIn: 'codex login' } };
// What's shared, and with whom. (Nothing in the tab yet: only what's typed here.)
const sharing = (ai) => `${AIS[ai].name} can’t see your cards yet. What you write here is sent to ${AIS[ai].maker}.`;

// --- A new thread -------------------------------------------------------------------------------

// Which AI: the one chosen last, kept on this Mac for every new thread.
let ai = AIS[localStorage.getItem('thread-ai')] ? localStorage.getItem('thread-ai') : 'claude';
let states = {}; // each AI's: ready, missing or signed-out, once known
const ask = $('ask'), start = $('start');
function showAi() {
  for (const b of $('ai').children) b.classList.toggle('on', b.dataset.ai === ai);
  $('shared').textContent = sharing(ai);
  const { name, tool, get, signIn } = AIS[ai];
  $('problem').textContent = states[ai] === 'missing' ? `${name} works here through ${tool}, which isn’t on this Mac. Get it from ${get}, then come back to this card.`
    : states[ai] === 'signed-out' ? `${tool} isn’t signed in. Run “${signIn}” in Terminal, then come back to this card.` : '';
  start.disabled = !ask.value.trim() || (states[ai] ?? 'ready') !== 'ready';
}
const look = () => invoke('ais').then((found) => { states = found; showAi(); });
for (const b of $('ai').children) b.addEventListener('click', () => { ai = b.dataset.ai; localStorage.setItem('thread-ai', ai); showAi(); ask.focus(); });

// (Chosen in Settings, or in another card: taken by a card with nothing written in it yet, such as
// the one kept ready in the dock.)
addEventListener('storage', (e) => { if (e.key === 'thread-ai' && AIS[e.newValue] && !thread && !ask.value.trim()) { ai = e.newValue; showAi(); } });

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
  try { open(await invoke('thread_send', { id: null, ai, text: ask.value })); ask.value = ''; fitAsk(); } catch (error) { $('problem').textContent = `The thread couldn’t be started: ${error}`; start.disabled = false; }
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
    const go = () => invoke('thread_get', { id: t.id }).then(open, showList);
    row.addEventListener('click', go);
    row.addEventListener('keydown', (e) => { if (e.target === row && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); go(); } });
    const bin = Object.assign(el('button', 'bin'), { innerHTML: BIN, title: 'Delete the thread' });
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

let thread = null, writing = null; // (the reply being written: its element and its words so far)
const talk = $('talk'), next = $('next');
function open(t) {
  thread = null;
  document.body.classList.add('talking');
  show(t);
  talk.scrollTop = talk.scrollHeight;
  $('who').textContent = AIS[t.ai].name;
  $('sharing').textContent = sharing(t.ai);
  // Its card is this thread's now, named after it, and comes back with it next time.
  emitTo('main', 'thread-card', { card: CARD, thread: t.id, title: t.title });
  next.focus();
}
const atEnd = () => talk.scrollHeight - talk.scrollTop - talk.clientHeight < 40;
function show(t) {
  const stay = atEnd();
  thread = t;
  const all = [];
  let ahead = 0;
  t.messages.forEach((m, i) => {
    if (m.by !== 'user') {
      const reply = written(m.text, goTo);
      if (m.stopped) reply.append(el('p', 'cut', m.text ? 'Stopped there.' : 'Stopped before it wrote anything.'));
      all.push(reply);
      return;
    }
    const asking = t.busy && m.state === 'waiting' && !ahead, waits = m.state === 'waiting' && !asking;
    all.push(el('div', `mine${waits ? ' waiting' : ''}`, m.text));
    if (asking) {
      writing = { text: t.soFar ?? '', el: el('div', 'reply') };
      writing.box = el('div');
      writing.box.append(writing.el, Object.assign(el('div', 'working'), { innerHTML: '<i></i>' }));
      writing.box.lastChild.append(`${AIS[t.ai].name} is ${t.soFar ? 'writing' : 'thinking'}…`);
      all.push(writing.box);
      drawWriting();
    }
    if (m.state === 'waiting') ahead += 1;
    // Said once, under the last of them, so messages waiting stack together.
    if (waits && t.messages[i + 1]?.state !== 'waiting') all.push(el('div', 'under', ahead === 2 ? 'Next in line' : `${ahead - 1} messages in line`));
    // One problem said once, under the last message it stopped.
    if (m.state === 'failed' && t.messages[i + 1]?.state !== 'failed') {
      const trouble = el('div', 'trouble'), again = el('button', 'small', 'Try Again');
      again.addEventListener('click', () => { again.disabled = true; invoke('thread_retry', { id: t.id }); });
      trouble.append(el('span', '', m.problem ?? 'This wasn’t answered.'), again);
      all.push(trouble);
    }
  });
  if (!t.busy) writing = null;
  $('said').replaceChildren(...all);
  showButton();
  if (stay) talk.scrollTop = talk.scrollHeight;
}
// Drawn once a frame, however many pieces arrive in it.
let drawing = 0;
function drawWriting() {
  drawing = 0;
  if (!writing) return;
  const stay = atEnd(), now = written(writing.text, goTo);
  writing.el.replaceWith(now);
  writing.el = now;
  if (writing.text) writing.box.lastChild.lastChild.textContent = `${AIS[thread.ai].name} is writing…`;
  if (stay) talk.scrollTop = talk.scrollHeight;
}
// A link in a reply, its address shown beside it: opened in a web card, if the user presses it.
const goTo = (url) => emitTo('main', 'address-open', { url, card: null });

listen('thread-piece', ({ payload }) => {
  if (!writing || payload.id !== thread?.id) return;
  writing.text += payload.text;
  drawing ||= setTimeout(drawWriting, 30);
});
listen('thread', ({ payload }) => { if (payload.id === thread?.id) show(payload); else if (!thread) showList(); });
listen('thread-gone', ({ payload }) => {
  if (payload !== thread?.id) return thread ? undefined : showList();
  thread = writing = null;
  document.body.classList.remove('talking');
  emitTo('main', 'thread-card', { card: CARD, thread: null, title: 'New thread card' });
  showList();
});

// One button, never two (the user's choice, 2026-12-19): Stop while a reply is being written, and
// Send otherwise, or once something's written, which then waits in line.
let stopShown = 0;
function showButton() {
  const words = !!next.value.trim(), stop = !!thread?.busy && !words;
  if (stop && $('stop').hidden) stopShown = performance.now();
  $('stop').hidden = !stop;
  $('send').hidden = stop;
  $('send').disabled = !words;
}
const fitNext = box(next, $('more'), showButton);
$('more').addEventListener('submit', async (e) => {
  e.preventDefault();
  const text = next.value;
  if (!text.trim()) return;
  next.value = '';
  fitNext();
  // (Kept in the box if it couldn't be sent, over anything typed since.)
  try { show(await invoke('thread_send', { id: thread.id, ai: null, text })); talk.scrollTop = talk.scrollHeight; } catch (error) {
    next.value = [text, next.value].filter(Boolean).join('\n');
    fitNext();
    $('sharing').textContent = `That wasn’t sent: ${error}`;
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
  if (!thread) { look(); showList(); }
  if (document.activeElement === document.body && getSelection().isCollapsed) (thread ? next : ask).focus();
});

showAi();
const mine = params.get('thread');
if (mine) invoke('thread_get', { id: mine }).then(open, () => { look(); showList(); });
else { look(); showList(); ask.focus(); }

import { iconSvg } from '@openp41ge/ui/main/icons.js';
import { createColumnBrowser } from '@openp41ge/ui/renderer/column-browser.js';
import { homeTypePicker } from '@openp41ge/ui/renderer/home-type.js';
import { sortPicker } from '@openp41ge/ui/renderer/menu-picker.js';
import { focusedFrom } from '@openp41ge/ui/renderer/shared-styles.js';
import { watchHomeDrag } from '@openp41ge/ui/renderer/home-drag.js';
import { rowActions } from '@openp41ge/ui/renderer/row-actions.js';
import { toolbarButton, decideGroup } from '@openp41ge/ui/renderer/decide-buttons.js';
import { renderMarkdown } from './markdown.js';
import { rubberBand } from '@openp41ge/ui/renderer/rubber-band.js';

// The tab's content: home (the user's boards, in one column), or one board: its lists side by
// side, each a column of cards, as Trello's are. The main process owns the boards; this asks for
// what it shows, again whenever they change. The AI writes the cards; the user opens them to read
// (which marks them read: what the AI adds or changes shows as New or Updated until then) and
// drags them between lists as the work moves on. The user never edits a card's words: they ask
// their AI in the chat.

function h(tag, props = {}, ...children) {
  const element = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === 'onclick') element.addEventListener('click', value);
    else if (key === 'className') element.className = value;
    else if (value !== undefined && value !== null && value !== false) element.setAttribute(key, value);
  }
  element.append(...children.filter((child) => child !== null && child !== undefined && child !== false));
  return element;
}
const svg = (markup, className = 'kanban-icon') => {
  const span = h('span', { className, 'aria-hidden': 'true' });
  span.innerHTML = markup;
  return span;
};
const pill = (text, kind = '') => h('span', { className: `pill ${kind}` }, text);
// Status pills come from the app, for what needs the user's attention: here, what's unread.
const statusPills = (...pills) => (pills.some(Boolean) ? h('span', { className: 'status-pills' }, ...pills) : null);
const UNREAD = { new: 'New', updated: 'Updated' };
const unreadPill = (unread) => (unread ? pill(UNREAD[unread] ?? 'New', `item-change ${unread === 'updated' ? 'changed' : 'added'}`) : null);
const many = (n, one, more = `${one}s`) => `${n} ${n === 1 ? one : more}`;

const ICON_TEXT = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 6h16M4 12h16M4 18h10"/></svg>';
// Seen, an eye (the user's choice, 2026-12-12: icons, not words; ticks looked like done, and an
// open envelope belongs to mail, not a task): a card's Mark as read and a list's Mark all read.
const ICON_READ = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/></svg>';
const ICON_ADD = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>';
const ICON_TICK = '<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';
const ICON_CHECK = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="m8 12 3 3 5-6"/></svg>';
const ICON_FLAG = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.33 2q2 0 3.67-.67a1 1 0 0 1 1.4.92v9.34a1 1 0 0 1-.6.92A8 8 0 0 1 15.33 15c-2.33 0-4.33-2-7.33-2a6 6 0 0 0-4 1.5"/></svg>';
const ICON_CHEVRON_DOWN = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
const ICON_UPDOWN = '<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m7 15 5 5 5-5"/><path d="m7 9 5-5 5 5"/></svg>';
// Which milestone a board shows (the user's choice, 2026-12-12: the bottom bar's left, as other
// apps' drafts): 'all', 'none' (cards in no milestone) or a milestone's id, kept per board on this Mac.
const milestoneKey = (boardId) => `smartplan-milestone:${boardId}`;
function shownMilestone(board) {
  const kept = localStorage.getItem(milestoneKey(board.id)) ?? 'all';
  if (kept === 'all' || (kept === 'none' && board.milestones?.length)) return kept;
  return board.milestones?.some((m) => m.id === kept) ? kept : 'all';
}
const inMilestone = (shown) => (card) => shown === 'all' || (shown === 'none' ? !card.milestone : card.milestone === shown);
const ICON_CLOCK = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>';
// Home's folders (as SmartDoc's and SmartSpec's), and its columns' buttons, each an icon with a
// plus (the user's choice): a folder, and a board, its lists as columns.
const FOLDER_ICON = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/></svg>';
const NEW_FOLDER_ICON = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/><path d="M12 11v5M9.5 13.5h5"/></svg>';
const NEW_BOARD_ICON = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/><path d="M15 9.5v5M12.5 12h5"/></svg>';
const ARROW_ICON = '<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><path d="M16.18,13H4V11H16.18l-5.6-5.6L12,4l8,8l-8,8l-1.42-1.4l5.6-5.6Z"/></svg>';
const ICON_CLOSE = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"/></svg>';

// A due date as it reads (today and tomorrow by name), and whether it's passed or near.
function dueOf(due) {
  if (!due) return null;
  const [y, m, d] = due.split('-').map(Number);
  const day = new Date(y, m - 1, d);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const days = Math.round((day - today) / 86_400_000);
  const text = days === 0 ? 'Today' : days === 1 ? 'Tomorrow' : day.toLocaleDateString(undefined, { day: 'numeric', month: 'short', ...(y !== today.getFullYear() && { year: 'numeric' }) });
  return { text, state: days < 0 ? 'overdue' : days <= 1 ? 'soon' : '' };
}

// `onShown({ chatId, name, line, opened })` hears where the tab is, for the chat (see app-shell.js),
// with the chat's line of context for going there: home ('home', name null), or a board (its id),
// with the card open, if one is. `onCards(cards, shortcuts)` hears what there is to decide about
// what it shows (none yet) and what to ask the AI about it, as the chat's shortcuts; `onNote(note)`
// gives the chat a line of context for the AI, about what the user did; and
// `onChooseIcon(request)` opens the icon picker for a board. `layer`: where its dialogs go, and
// whose class says a board is open (the page's body; the home's own element in openp41ge's Home,
// home-module.js). Gives `{ ready, stop }`: `ready` once first drawn, `stop()` its keys let go.
export function createBoards({ el, bottomBar, goal: goalEl, api, layer = document.body, onShown = () => {}, onCards = () => {}, onNote = () => {}, onChooseIcon = () => {} }) {
  // Home's columns (one, for now), in the family's column browser, its first column's title the
  // selection box of what home shows (@openp41ge/ui's renderer/column-browser.js, home-type.js).
  // A subfolder's column lies over its folder's: one clicked goes back to that folder.
  const homeColumns = createColumnBrowser({
    className: 'browser home-boards',
    onCrumb: (key) => {
      if (!key?.startsWith('folder:')) return;
      const id = key.slice('folder:'.length);
      showFolder(id === 'top' ? null : id);
    },
  });
  // Its sort, at the right of the column's title, as every home column has (the user's choice,
  // 2026-11-26; menu-picker.js): the list comes most recently changed first.
  const homeSort = sortPicker({
    key: 'home-sort-boards',
    sorts: [
      ['updated', 'Recently updated', (list) => list],
      ['created', 'Date created', (list) => [...list].sort((a, b) => String(b.createdAt).localeCompare(String(a.createdAt)))],
      ['name', 'Name', (list) => [...list].sort((a, b) => a.name.localeCompare(b.name))],
    ],
    onChange: () => render(),
  });
  // What the tab shows: null for home, else { boardId, name, card (the card open, or null) }.
  let here = null;
  let rendering = 0;
  let naming = null; // the board being renamed on home
  let homeShowing = false; // home's column rises in only as it arrives, not each time it's drawn again
  let dragging = null; // { cardId, title, fromList } while the user drags a card
  let draggingList = null; // { listId, name } while the user drags a list by its title
  let addingList = false; // a list just added: the board drawn again offers to name the next

  // Which tab this is (see main.js): Home, the only one showing home, which opens a board in a tab
  // of its own; or a board's, which never shows home (going home shows the Home tab).
  const inHome = api.tabKind === 'home';
  const inTab = api.tabKind === 'document';
  let hadBoard = false; // a board's tab has shown its board (and closes once it's gone)

  // Back and forward: where this tab has been, as a browser keeps it: each stop is the board and
  // the card open on it (dragging isn't a step). The buttons are in the window's top bar
  // (tab-strip.js), which asks this tab to go back or forward and is told when it can.
  const HISTORY_LIMIT = 200;
  const stop = () => JSON.stringify(here && { boardId: here.boardId, name: here.name, card: here.card ?? null });
  let visited = inTab ? [] : [stop()];
  let visiting = visited.length - 1;
  let historyShown = null;
  const showHistory = () => {
    const state = { back: visiting > 0, forward: visiting < visited.length - 1 };
    if (JSON.stringify(state) === historyShown) return;
    historyShown = JSON.stringify(state);
    api.historyState?.(state);
  };
  function remember() {
    const now = stop();
    if (visited[visiting] === now) return;
    visited = [...visited.slice(0, visiting + 1), now].slice(-HISTORY_LIMIT);
    visiting = visited.length - 1;
    showHistory();
  }
  function travel(delta) {
    const next = visiting + delta;
    if (next < 0 || next >= visited.length) return;
    visiting = next;
    here = JSON.parse(visited[next]);
    showHistory();
    render();
  }
  api.onHistoryStep?.((delta) => travel(delta));
  showHistory();
  const historyKeys = (event) => {
    if (!(event.metaKey || event.ctrlKey) || event.shiftKey || event.altKey) return;
    if (event.key === '[') travel(-1);
    else if (event.key === ']') travel(1);
  };
  document.addEventListener('keydown', historyKeys);

  // Shows a board: from Home, in a tab of its own (the one already showing it, unless `newTab`); in
  // a board's tab, here. `card` is opened.
  function open(next, { newTab = false } = {}) {
    if (inHome) {
      api.openInTab({ ...next, newTab });
      return;
    }
    here = { boardId: next.boardId, name: next.name ?? '', card: next.card ?? null };
    remember();
    render();
  }

  async function render() {
    const ticket = ++rendering;
    const view = here ? await boardView(here) : inTab ? h('div', { className: 'tab-waiting-view' }) : await homeView();
    if (ticket !== rendering) return;
    // Each list keeps where it was scrolled, and the board where it was scrolled across.
    const across = el.querySelector('.kanban')?.scrollLeft ?? 0;
    // Each list scrolls whole, its head with its cards (the user's choice, 2026-12-12).
    const downs = new Map([...el.querySelectorAll('.kanban-list')].map((list) => [list.dataset.listId, list.scrollTop]));
    const listTop = el.querySelector('.browser-list')?.scrollTop ?? 0;
    const showingBoard = Boolean(here && view.board);
    layer.classList.toggle('has-board', showingBoard);
    if (!showingBoard) {
      if (!homeShowing && !inTab) view.classList.add('arriving');
      homeShowing = !inTab;
    } else homeShowing = false;
    el.replaceChildren(view);
    const kanban = el.querySelector('.kanban');
    if (kanban) {
      kanban.scrollLeft = across;
      for (const list of el.querySelectorAll('.kanban-list')) list.scrollTop = downs.get(list.dataset.listId) ?? 0;
    }
    const list = el.querySelector('.browser-list');
    if (list) {
      list.scrollTop = listTop;
      rubberBand(list);
    }
    goalEl.textContent = view.board?.description ?? '';
    goalEl.title = view.board?.description ?? '';
    showBar(view.said ?? null, view.bar ?? null);
    onCards([], view.shortcuts ?? []);
    showCard(view.board ?? null);
  }

  // --- Home ---------------------------------------------------------------------------------

  // Home: the user's boards, in folders (the user's choice, 2026-11-28, as SmartDoc's documents and
  // SmartSpec's domains: @openp41ge/ui's main/folders.js), a column for each folder open from the
  // top level, each subfolder's stacked over its folder's so their titles read as breadcrumbs
  // (column-browser.js). A column is its folders, by name, then its boards, most recently changed
  // first; under its title, New folder and New board. Each board's row is its icon and name, what
  // it's for, its lists and how many cards; clicking one opens it in its tab; its right-click menu
  // opens it in a new tab, renames it, cuts it, changes its icon or deletes it. Boards and folders
  // move by dragging (onto a folder, held there a moment to open it, or a column's list) or by Cut
  // and Paste.
  let folderState = { folders: [], placement: {} };
  let shownFolder = null; // the last folder open, its column the last, or null for the top level
  let folderNaming = null; // a folder's name being typed: { id } to rename, or { id: null, place } for a new one
  let cut = null; // { kind: 'board' | 'folder', id }, waiting to be pasted
  let drag = null; // { kind, id, from }: what's being moved (home-drag.js)
  const folderById = (id) => folderState.folders.find((f) => f.id === id);
  const folderOfBoard = (id) => folderState.placement[id] ?? null;
  const foldersIn = (place) => folderState.folders.filter((f) => (f.parentId ?? null) === place).sort((a, b) => a.name.localeCompare(b.name));
  function pathTo(folderId) {
    const path = [];
    const seen = new Set();
    for (let f = folderById(folderId); f && !seen.has(f.id); f = folderById(f.parentId)) {
      seen.add(f.id);
      path.unshift(f);
    }
    return path;
  }
  // Whether a board or folder can go to a place: not where it is already, nor a folder inside itself.
  function canGo({ kind, id }, place) {
    if (kind === 'board') return folderOfBoard(id) !== place;
    if ((folderById(id)?.parentId ?? null) === place) return false;
    return !pathTo(place).some((f) => f.id === id);
  }
  const moveItem = ({ kind, id }, place) => (kind === 'board' ? api.moveBoard(id, place) : api.moveFolder(id, place));
  function showFolder(id) {
    shownFolder = id;
    folderNaming = null;
    render();
  }
  api.onFolders?.((next) => {
    folderState = next;
    if (shownFolder && !folderById(shownFolder)) shownFolder = null;
    if (!here) render();
  });

  async function homeView() {
    onShown({ chatId: 'home', name: null, line: { text: 'Went home', detail: 'The window shows SmartPlan\'s home.' } });
    // (A row being dragged stays in the page while home is drawn again under it, or the drag ends.)
    const [all, state] = await Promise.all([api.listBoards(), api.folders?.() ?? folderState]);
    folderState = state;
    if (shownFolder && !folderById(shownFolder)) shownFolder = null;
    const boards = homeSort.order(all);
    if (naming && !boards.some((board) => board.id === naming)) naming = null;
    if (cut && !(cut.kind === 'folder' ? folderById(cut.id) : boards.some((board) => board.id === cut.id))) cut = null;
    // How much in a folder, at any depth, the user hasn't opened since the AI wrote it.
    const unreadIn = (folderId, seen = new Set()) => {
      if (seen.has(folderId)) return 0;
      seen.add(folderId);
      return boards.filter((board) => folderOfBoard(board.id) === folderId).reduce((sum, board) => sum + (board.unread ?? 0), 0)
        + foldersIn(folderId).reduce((sum, f) => sum + unreadIn(f.id, seen), 0);
    };
    const levels = [null, ...pathTo(shownFolder).map((f) => f.id)];
    const columns = levels.map((place, index) => {
      const open = levels[index + 1] ?? null;
      const newRow = folderNaming && !folderNaming.id && folderNaming.place === place && folderNamingRow('');
      const rows = [
        ...(newRow ? [newRow] : []),
        ...foldersIn(place).map((f) => folderRow(f, f.id === open, unreadIn(f.id), boards)),
        ...boards.filter((board) => folderOfBoard(board.id) === place).map((board) => (naming === board.id ? namingRow(board) : boardRow(board))),
      ];
      return { key: `folder:${place ?? 'top'}`, el: column(place, rows), stack: index > 0 };
    });
    return homeColumns.show(columns);
  }

  const when = (iso) => new Date(iso).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

  function boardRow(board) {
    const mark = h('span', { className: 'home-doc-icon', 'aria-hidden': 'true' });
    mark.innerHTML = iconSvg(board.icon, 15);
    const lists = board.lists.map((list) => `${list.name} ${list.cards}`).join(' · ');
    const button = h('button', { className: `browser-row${cut?.kind === 'board' && cut.id === board.id ? ' browser-cut' : ''}`, type: 'button', 'data-board': board.id, title: board.name, onclick: () => open({ boardId: board.id, name: board.name }) },
      h('span', { className: 'title-row' }, h('strong', {}, mark, board.name), statusPills(board.unread > 0 && pill(`${board.unread} unread`, 'proposed'))),
      board.description && h('span', { className: 'browser-row-text' }, board.description),
      h('span', { className: 'browser-row-meta' }, `${lists || 'No lists yet'} · ${when(board.updatedAt)}`));
    button.addEventListener('contextmenu', async (event) => {
      event.preventDefault();
      event.stopPropagation();
      const box = button.getBoundingClientRect();
      const chosen = await api.showHomeMenu([
        { id: 'open', label: 'Open in New Tab' },
        { separator: true },
        { id: 'rename', label: 'Rename…' },
        { id: 'cut', label: 'Cut' },
        { id: 'icon', label: 'Change Icon…' },
        { separator: true },
        { id: 'delete', label: 'Delete Board…' },
      ]);
      if (chosen === 'open') open({ boardId: board.id, name: board.name }, { newTab: true });
      else if (chosen === 'rename') {
        naming = board.id;
        render();
      } else if (chosen === 'cut') cutItem({ kind: 'board', id: board.id });
      else if (chosen === 'icon') onChooseIcon({ docId: board.id, current: board.icon, name: board.name, at: { left: box.left + 24, top: box.bottom + 4 } });
      else if (chosen === 'delete' && await api.deleteBoard(board.id)) render();
    });
    makeDraggable(button, 'board', board.id);
    // Rename and Delete in a row of their own at its foot, at its right (row-actions.js).
    const box = h('div', {}, button);
    rowActions(box, button, {
      name: board.name,
      rename: () => {
        naming = board.id;
        render();
      },
      remove: async () => { if (await api.deleteBoard(board.id)) render(); },
    });
    return box;
  }

  // `open`: whether it's open, its column after this one.
  function folderRow(folder, open, unread, boards) {
    if (folderNaming?.id === folder.id) return folderNamingRow(folder.name);
    const inside = foldersIn(folder.id).length + boards.filter((board) => folderOfBoard(board.id) === folder.id).length;
    const name = h('strong', { className: 'folder-title' }, svg(FOLDER_ICON, 'home-doc-icon'), folder.name);
    const arrow = svg(ARROW_ICON, 'browser-arrow');
    const button = h('button', { className: `browser-row folder-row${cut?.kind === 'folder' && cut.id === folder.id ? ' browser-cut' : ''}`, type: 'button', 'data-folder': folder.id, 'aria-pressed': String(open), title: folder.name, onclick: () => showFolder(folder.id) },
      h('span', { className: 'title-row' }, name, statusPills(unread > 0 && pill(`${unread} unread`, 'proposed'))),
      h('span', { className: 'browser-row-meta' }, inside ? many(inside, 'item') : 'Empty'),
      arrow);
    button.addEventListener('contextmenu', (event) => {
      event.preventDefault();
      event.stopPropagation();
      openMenu([
        { id: 'open', label: 'Open' },
        { id: 'rename', label: 'Rename' },
        { id: 'cut', label: 'Cut' },
        { separator: true },
        { id: 'delete', label: 'Delete Folder' },
      ], {
        open: () => showFolder(folder.id),
        rename: () => startFolderNaming({ id: folder.id }),
        cut: () => cutItem({ kind: 'folder', id: folder.id }),
        // (What was in it goes up a level: deleting a folder never deletes a board.)
        delete: () => api.deleteFolder(folder.id),
      });
    });
    makeDraggable(button, 'folder', folder.id);
    dropTarget(button, folder.id, { opens: true });
    return button;
  }

  async function openMenu(items, actions) {
    const chosen = await api.showHomeMenu(items);
    actions[chosen]?.();
  }
  function cutItem(item) {
    cut = item;
    render();
  }
  // Into a column's folder (the last open, from the Edit menu).
  async function paste(place = shownFolder) {
    if (!cut || !canGo(cut, place)) return;
    const item = cut;
    cut = null;
    await moveItem(item, place);
    render();
  }
  // The Edit menu's Cut and Paste, and their keys, on home, outside anything being typed in.
  const typing = (event) => event.target.closest?.('input, textarea, select, [contenteditable]') || here || layer.querySelector('dialog[open]');
  const onCut = (event) => {
    if (typing(event) || window.getSelection()?.toString()) return;
    const on = focusedFrom(el)?.closest?.('[data-folder], [data-board]');
    if (on?.dataset.folder) cutItem({ kind: 'folder', id: on.dataset.folder });
    else if (on?.dataset.board) cutItem({ kind: 'board', id: on.dataset.board });
  };
  const onPaste = (event) => {
    if (!typing(event) && cut) paste();
  };
  const onEscape = (event) => {
    if (event.key === 'Escape' && cut && !here) cutItem(null);
  };
  document.addEventListener('cut', onCut);
  document.addEventListener('paste', onPaste);
  document.addEventListener('keydown', onEscape);

  function startFolderNaming(target) {
    folderNaming = target;
    render();
  }
  // A folder's name being written: a new one's, at the top of its column, or a rename. Enter or
  // leaving it saves, Escape doesn't, and a name that's refused says why, keeping what was typed.
  function folderNamingRow(name) {
    const target = folderNaming;
    const field = h('input', { className: 'name-input', type: 'text', value: name, 'aria-label': target.id ? 'Folder name' : 'New folder name', placeholder: 'Folder name', maxlength: '80' });
    const said = h('span', { className: 'name-error', role: 'alert' });
    let done = false;
    const finish = async (save) => {
      if (done) return;
      const named = field.value.trim();
      done = true;
      if (!save || !named || named === name) {
        folderNaming = null;
        return render();
      }
      try {
        if (target.id) await api.renameFolder(target.id, named);
        else await api.createFolder(named, target.place ?? null);
        folderNaming = null;
        render();
      } catch (error) {
        done = false;
        said.textContent = String(error.message ?? error).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
        field.focus();
      }
    };
    field.addEventListener('keydown', (event) => {
      event.stopPropagation();
      if (event.key === 'Enter') finish(true);
      else if (event.key === 'Escape') finish(false);
    });
    field.addEventListener('blur', () => setTimeout(() => focusedFrom(field) !== field && finish(true)));
    setTimeout(() => {
      field.focus();
      field.select();
    });
    // (A skeleton of the folder's row: its icon, the name where its title goes, a bar for its line.)
    return h('div', { className: 'naming' }, h('span', { className: 'naming-title' }, svg(FOLDER_ICON, 'naming-icon'), field), said, h('span', { className: 'naming-bar' }));
  }

  // Moving boards and folders: a long press and a drag, the family's (home-drag.js; the user's choice,
  // 2026-11-28, as in every app with folders). What can be dropped on is a folder's row or a column's
  // list (its folder, TOP for the top level); a folder's row opens when held over, the drag going on
  // into its column.
  const TOP = 'top';
  const placeOf = (target) => (target === TOP ? null : target);
  function dropTarget(node, place, { opens = false } = {}) {
    node.dataset.drop = place ?? TOP;
    if (opens) node.dataset.dropOpens = '';
  }
  function makeDraggable(node, kind, id) {
    node.dataset.drag = `${kind}:${id}`;
  }
  watchHomeDrag(el, {
    layer,
    canDrop: (item, target) => canGo(item, placeOf(target)),
    async drop(item, target) {
      await moveItem(item, placeOf(target));
      render();
    },
    open: (target) => showFolder(placeOf(target)),
    onStart: (item) => {
      drag = { ...item, from: shownFolder };
    },
    onEnd: (dropped) => {
      const { from } = drag ?? {};
      drag = null;
      // Called off: back where it started, with nothing moved.
      if (!dropped) shownFolder = from ?? null;
      render();
    },
  });

  // A board's name being written over its row. Enter or leaving it saves, Escape doesn't, and a name
  // that's refused says why, keeping what was typed.
  function namingRow(board) {
    const field = h('input', { className: 'name-input', type: 'text', value: board.name, 'aria-label': 'Board name', maxlength: '200' });
    const said = h('span', { className: 'name-error', role: 'alert' });
    let done = false;
    const finish = async (save) => {
      if (done) return;
      const named = field.value.trim();
      done = true;
      if (!save || !named || named === board.name) {
        naming = null;
        return render();
      }
      try {
        // (Asked first: false if the user kept the old name.)
        if (await api.renameBoard(board.id, named) !== false) onNote({ text: `Renamed “${board.name}” to “${named}”`, detail: `Renamed the board “${board.name}” (board_id ${board.id}) to “${named}”` });
        naming = null;
        render();
      } catch (error) {
        done = false;
        said.textContent = String(error.message ?? error).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
        field.focus();
      }
    };
    field.addEventListener('keydown', (event) => {
      event.stopPropagation();
      if (event.key === 'Enter') finish(true);
      else if (event.key === 'Escape') finish(false);
    });
    field.addEventListener('blur', () => setTimeout(() => focusedFrom(field) !== field && finish(true)));
    setTimeout(() => {
      field.focus();
      field.select();
    });
    const mark = h('span', { className: 'naming-icon', 'aria-hidden': 'true' });
    mark.innerHTML = iconSvg(board.icon, 15);
    return h('div', { className: 'naming' }, h('span', { className: 'naming-title' }, mark, field), said, h('span', { className: 'naming-bar' }));
  }

  // A folder's column (`place`, null for the top level): its title (the top level's the selection
  // box of what home shows, home-type.js), its sort, then New folder and New board in a row of
  // their own under it, at its left (the user's choice), then its list, which takes what's dropped
  // on it. The top level with nothing in it says so ("No boards yet"; the user's choice, 2026-11-28:
  // it showed placeholder rows, fading out); an empty folder says how to fill it.
  function column(place, rows) {
    const name = place === null ? 'Boards' : folderById(place)?.name ?? '';
    const tool = (label, icon, onclick) => {
      const button = h('button', { className: 'icon-button', type: 'button', title: label, 'aria-label': label, onclick });
      button.innerHTML = icon;
      return button;
    };
    let list;
    if (rows.length) list = h('ul', { className: 'browser-list' }, ...rows.map((one) => h('li', {}, one)));
    else if (place !== null) list = h('ul', { className: 'browser-list' }, h('li', { className: 'browser-empty' }, 'This folder is empty. Drag boards here, or start one with New board above.'));
    else list = h('ul', { className: 'browser-list' }, h('li', { className: 'browser-empty' }, 'No boards yet'));
    dropTarget(list, place);
    list.addEventListener('contextmenu', (event) => {
      if (event.target.closest('.browser-row, .naming')) return;
      event.preventDefault();
      openMenu([
        { id: 'board', label: 'New Board…' },
        { id: 'folder', label: 'New Folder' },
        { id: 'paste', label: 'Paste', enabled: Boolean(cut && canGo(cut, place)) },
      ], {
        board: () => newBoard(place),
        folder: () => startFolderNaming({ id: null, place }),
        paste: () => paste(place),
      });
    });
    return h('section', { className: `browser-column${rows.length || place !== null ? '' : ' browser-column-unused'}`, 'aria-label': name },
      h('div', { className: 'browser-head' }, h('h2', { title: place === null ? '' : name }, place === null ? homeTypePicker(api, 'Boards') : h('span', { className: 'browser-column-name' }, name)), homeSort.el),
      h('div', { className: 'browser-tools' },
        tool('New folder', NEW_FOLDER_ICON, () => startFolderNaming({ id: null, place })),
        tool('New board', NEW_BOARD_ICON, () => newBoard(place))),
      list);
  }

  // A new board, from the File menu, or New board in a folder's column (`place`, where it goes).
  // The user names it and makes it themselves (Create Board: To do, Doing and Done, opened in a tab),
  // or sends the chat's AI what it's for, to set up its lists and first cards (the user's choice,
  // 2026-12-12: no prompt to copy). The AI's button shows only while openp41ge is installed.
  async function newBoard(place = null) {
    const folder = typeof place === 'string' ? folderById(place) : null;
    if (layer.querySelector('.prompt-dialog')) return;
    const name = h('input', { className: 'prompt-input prompt-name', type: 'text', maxlength: '200', 'aria-label': 'Board name', placeholder: 'Name, such as Website relaunch' });
    const about = h('textarea', { className: 'prompt-input', rows: 3, 'aria-label': 'What it’s for', placeholder: 'What are you planning? Optional, for your AI: relaunching our website by March, or moving house' });
    const said = h('p', { className: 'name-error', role: 'alert' });
    const create = h('button', { className: 'primary-button', type: 'button', disabled: true }, 'Create Board');
    const ask = h('button', { className: 'secondary-button prompt-ask', type: 'button' }, 'Ask My AI to Set It Up');
    const where = folder ? ` in “${folder.name}”` : '';
    const fail = (error) => {
      said.textContent = String(error.message ?? error).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
    };
    name.addEventListener('input', () => { create.disabled = !name.value.trim(); });
    name.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' && name.value.trim()) create.click();
    });
    create.addEventListener('click', async () => {
      const named = name.value.trim();
      if (!named) return;
      create.disabled = true;
      try {
        const { board } = await api.createBoard({ name: named, description: about.value.trim(), folderId: folder?.id ?? null });
        onNote({ text: `Made the board “${named}”`, detail: `Made the board “${named}” (board_id ${board})${where}, with To do, Doing and Done` });
        dialog.close();
        open({ boardId: board, name: named });
      } catch (error) {
        create.disabled = false;
        fail(error);
      }
    });
    ask.addEventListener('click', async () => {
      const named = name.value.trim();
      const purpose = about.value.trim();
      try {
        await api.chatAsk([
          named || purpose
            ? `Start a new board in SmartPlan${named ? ` called “${named}”` : ''}${purpose ? `, for ${purpose}` : ''}. Ask me anything you need to know first.`
            : 'Ask me what I’m planning, then start a new board in SmartPlan for it.',
          folder && `Put it in my folder “${folder.name}” (create_board's folder_id ${folder.id}).`,
        ].filter(Boolean).join(' '));
        dialog.close();
      } catch (error) {
        fail(error);
      }
    });
    const dialog = h('dialog', { className: 'prompt-dialog', 'aria-labelledby': 'prompt-title' },
      h('h2', { id: 'prompt-title' }, `New board${where}`),
      h('p', {}, 'Name it to start with To do, Doing and Done, or tell your AI what it’s for and it sets up the lists and first cards.'),
      name,
      about,
      said,
      h('div', { className: 'prompt-buttons' },
        ask,
        h('span', { className: 'prompt-gap' }),
        h('button', { className: 'secondary-button', type: 'button', onclick: () => dialog.close() }, 'Cancel'),
        create));
    dialog.addEventListener('close', () => dialog.remove());
    layer.append(dialog);
    dialog.showModal();
    name.focus();
    // No openp41ge on this Mac: no chat to send it to.
    const status = await api.desktopStatus?.().catch(() => null);
    if (status === 'missing') ask.remove();
  }

  // --- One board ----------------------------------------------------------------------------

  async function boardView(at) {
    const board = await api.getBoard(at.boardId).catch(() => null);
    if (!board) {
      // It's gone (deleted): a board's tab with nothing left in it closes.
      if (inTab && hadBoard) api.tabClose();
      here = null;
      return inTab ? h('div', { className: 'tab-waiting-view' }) : homeView();
    }
    hadBoard = true;
    at.name = board.name;
    const cards = board.lists.flatMap((list) => list.cards);
    if (at.card && !cards.some((card) => card.id === at.card)) at.card = null;
    const shown = shownMilestone(board);
    at.milestone = shown;
    at.milestones = board.milestones ?? [];
    const view = h('div', { className: 'kanban' }, ...board.lists.map((list) => listView(at, list, inMilestone(shown))), addListView(at));
    watchListDrop(at, view);
    view.board = board;
    const unread = cards.filter((card) => card.unread).length;
    view.said = board.name;
    // The bottom bar holds only the board's own buttons, no words (the user's choice, 2026-12-12):
    // the milestone shown on its left, then Mark All Read (while any card is unread) and Add List.
    const adding = view.lastElementChild;
    view.bar = {
      boardId: board.id,
      total: cards.length,
      milestones: board.milestones ?? [],
      shown,
      unread,
      markAllRead: async () => {
        for (const list of board.lists) if (list.cards.some((card) => card.unread)) await api.markListRead(at.boardId, list.id);
      },
      addList: () => adding.startNaming(),
    };
    const opened = `Opened “${board.name}”`;
    onShown({ chatId: at.boardId, name: board.name, opened: at.card, line: { text: opened, detail: `${opened} (board_id ${at.boardId})` } });
    return view;
  }

  function listView(at, list, keep = () => true) {
    const showing = list.cards.filter(keep);
    const cards = h('div', { className: 'kanban-cards', 'data-list': list.id }, ...showing.map((card) => cardView(at, list, card)));
    watchDrop(at, list, cards);
    // Dragged by its title to another place among the lists (the user's choice, 2026-12-12).
    // While any of its cards is unread, a button marks them all read (the user's choice, 2026-12-12).
    const unread = list.cards.filter((card) => card.unread).length;
    const allRead = unread > 0 && h('button', { className: 'kanban-icon-button kanban-read-all', type: 'button', draggable: 'false', 'aria-label': 'Mark all read', title: `Mark ${unread === 1 ? 'the unread card' : `all ${unread} unread cards`} in “${list.name}” as read` }, svg(ICON_READ));
    // A card of the user's own, at the list's top (the user's choice, 2026-12-12).
    const addCard = h('button', { className: 'kanban-icon-button kanban-add-card', type: 'button', draggable: 'false', 'aria-label': 'Add a card', title: `Add a card to the top of “${list.name}”`, onclick: () => nameCard(at, list, cards) }, svg(ICON_ADD));
    if (allRead) {
      allRead.addEventListener('click', () => {
        allRead.disabled = true;
        api.markListRead(at.boardId, list.id).catch(() => render());
      });
    }
    // Its name and count, then a second row for Mark all read, kept (empty) on every list so their
    // cards start level (the user's choice, 2026-12-12).
    const head = h('header', { className: 'kanban-list-head', draggable: 'true', title: 'Drag to move this list' },
      h('div', { className: 'kanban-list-title' }, h('h2', {}, list.name), h('span', { className: 'kanban-count' }, String(showing.length))),
      h('div', { className: 'kanban-list-tools' }, addCard, allRead));
    const section = h('section', { className: 'kanban-list', 'aria-label': list.name, 'data-list-id': list.id }, head, cards);
    head.addEventListener('dragstart', (event) => {
      draggingList = { listId: list.id, name: list.name };
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', list.name);
      event.dataTransfer.setDragImage(section, event.offsetX, event.offsetY);
      requestAnimationFrame(() => section.classList.add('dragged'));
    });
    head.addEventListener('dragend', () => {
      section.classList.remove('dragged', 'drop-here');
      draggingList = null;
      for (const marker of el.querySelectorAll('.kanban-list-drop')) marker.remove();
    });
    return section;
  }

  // Where a list dragged over the board would go: before the first list whose middle is right of
  // the pointer, counted among the lists that stay, with a line between them showing it.
  function listDropIndex(view, x) {
    const others = [...view.querySelectorAll('.kanban-list')].filter((one) => one.dataset.listId !== draggingList?.listId);
    const index = others.findIndex((one) => {
      const box = one.getBoundingClientRect();
      return x < box.left + box.width / 2;
    });
    return { index: index < 0 ? others.length : index, before: index < 0 ? view.querySelector('.kanban-add-list') : others[index] };
  }
  function watchListDrop(at, view) {
    view.addEventListener('dragover', (event) => {
      if (!draggingList) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'move';
      const { index, before } = listDropIndex(view, event.clientX);
      // Where it is already: a blue box in its own place (a line either side of it would say one
      // side; the user's choice, 2026-12-12). Anywhere else, a line where it would go.
      const from = (view.board?.lists ?? []).findIndex((one) => one.id === draggingList.listId);
      const own = view.querySelector(`.kanban-list[data-list-id="${CSS.escape(draggingList.listId)}"]`);
      own?.classList.toggle('drop-here', index === from);
      if (index === from) return view.querySelector('.kanban-list-drop')?.remove();
      let marker = view.querySelector('.kanban-list-drop');
      if (!marker) marker = h('div', { className: 'kanban-list-drop', 'aria-hidden': 'true' });
      if (marker.nextElementSibling !== before) view.insertBefore(marker, before);
    });
    view.addEventListener('dragleave', (event) => {
      if (view.contains(event.relatedTarget)) return;
      view.querySelector('.kanban-list-drop')?.remove();
      view.querySelector('.kanban-list.drop-here')?.classList.remove('drop-here');
    });
    view.addEventListener('drop', async (event) => {
      if (!draggingList) return;
      event.preventDefault();
      const moved = draggingList;
      const lists = view.board?.lists ?? [];
      const from = lists.findIndex((one) => one.id === moved.listId);
      const { index } = listDropIndex(view, event.clientX);
      draggingList = null;
      view.querySelector('.kanban-list-drop')?.remove();
      view.querySelector('.kanban-list.drop-here')?.classList.remove('drop-here');
      if (index === from) return;
      await api.moveList(at.boardId, moved.listId, index).catch(() => {});
      onNote({ text: `Moved the list “${moved.name}”`, detail: `Moved the list “${moved.name}” (${moved.listId}) to position ${index + 1} of ${lists.length} on the board “${at.name}” (board_id ${at.boardId})` });
    });
  }

  // The user's own new list, at the board's end (the user's choice, 2026-12-12): Add a list, then
  // its name; Enter adds it, Escape or leaving it empty doesn't, and a name refused says why.
  function addListView(at) {
    // (Empty, and so hidden, until the bottom bar's Add List names one: see boardView.)
    const box = h('section', { className: 'kanban-add-list' });
    box.startNaming = () => naming();
    function naming() {
      if (box.querySelector('input')) return box.querySelector('input').focus();
      const field = h('input', { className: 'name-input', type: 'text', placeholder: 'List name', 'aria-label': 'New list name', maxlength: '200' });
      const said = h('span', { className: 'name-error', role: 'alert' });
      let done = false;
      const stop = () => {
        done = true;
        box.replaceChildren();
      };
      const add = async () => {
        if (done) return;
        const name = field.value.trim();
        if (!name) return stop();
        done = true;
        // (The board is drawn again as it changes; another list can be named straight away.)
        addingList = true;
        try {
          await api.addList(at.boardId, name);
          onNote({ text: `Added the list “${name}”`, detail: `Added the list “${name}” at the end of the board “${at.name}” (board_id ${at.boardId})` });
        } catch (error) {
          addingList = false;
          done = false;
          said.textContent = String(error.message ?? error).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
          field.focus();
        }
      };
      field.addEventListener('keydown', (event) => {
        event.stopPropagation();
        if (event.key === 'Enter') add();
        else if (event.key === 'Escape') stop();
      });
      field.addEventListener('blur', () => setTimeout(() => focusedFrom(field) !== field && !done && (field.value.trim() ? add() : stop())));
      box.replaceChildren(field, said);
      setTimeout(() => {
        field.focus();
        box.scrollIntoView({ behavior: 'smooth', inline: 'end', block: 'nearest' });
      });
    }
    if (addingList) {
      addingList = false;
      naming();
    }
    return box;
  }

  // A field at the top of a list for the new card's title: Enter adds it there, Escape or leaving
  // it empty doesn't. The AI hears of it as a line of context, as of a list the user adds.
  function nameCard(at, list, cards) {
    const open = cards.querySelector('.kanban-new-card input');
    if (open) return open.focus();
    const field = h('input', { className: 'name-input', type: 'text', placeholder: 'Card title', 'aria-label': `New card in “${list.name}”`, maxlength: '300' });
    const said = h('span', { className: 'name-error', role: 'alert' });
    const box = h('div', { className: 'kanban-new-card' }, field, said);
    let done = false;
    const stop = () => {
      done = true;
      box.remove();
    };
    const add = async () => {
      if (done) return;
      const title = field.value.trim();
      if (!title) return stop();
      done = true;
      try {
        // Shown one milestone, a new card goes in it.
        const milestone = at.milestone && at.milestone !== 'all' && at.milestone !== 'none' ? at.milestone : null;
        await api.addCard(at.boardId, list.id, title, milestone);
        onNote({ text: `Added the card “${title}”`, detail: `Added the card “${title}” at the top of “${list.name}” (${list.id}) on the board “${at.name}” (board_id ${at.boardId})` });
      } catch (error) {
        done = false;
        said.textContent = String(error.message ?? error).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
        field.focus();
      }
    };
    field.addEventListener('keydown', (event) => {
      event.stopPropagation();
      if (event.key === 'Enter') add();
      else if (event.key === 'Escape') stop();
    });
    field.addEventListener('blur', () => setTimeout(() => focusedFrom(field) !== field && !done && (field.value.trim() ? add() : stop())));
    cards.prepend(box);
    cards.closest('.kanban-list').scrollTop = 0;
    setTimeout(() => field.focus());
  }

  const milestoneOf = (at, card) => (card.milestone ? at?.milestones?.find((m) => m.id === card.milestone) ?? null : null);

  function cardView(at, list, card) {
    const due = dueOf(card.due);
    const done = card.checklist?.filter((item) => item.done).length ?? 0;
    const badges = [
      due && h('span', { className: `kanban-badge ${due.state}`, title: `Due ${card.due}` }, svg(ICON_CLOCK), due.text),
      card.description && h('span', { className: 'kanban-badge', title: 'It has a description' }, svg(ICON_TEXT)),
      card.checklist?.length > 0 && h('span', { className: `kanban-badge${done === card.checklist.length ? ' complete' : ''}`, title: 'Checklist' }, svg(ICON_CHECK), `${done}/${card.checklist.length}`),
      // Its milestone, while the board shows them all.
      at.milestone === 'all' && milestoneOf(at, card) && h('span', { className: 'kanban-badge', title: 'Milestone' }, svg(ICON_FLAG), milestoneOf(at, card).name),
    ].filter(Boolean);
    const button = h('button', { className: 'kanban-card', type: 'button', draggable: 'true', 'data-card': card.id, ...(card.unread && { 'data-unread': card.unread }), onclick: () => openCard(card.id) },
      // The app's own status first, as pills (New, Updated), in place of a coloured border; then
      // the title and its details; then its labels, square with rounded corners, at the foot (the
      // user's choices, 2026-12-12).
      card.unread && h('span', { className: 'kanban-pills' }, unreadPill(card.unread)),
      h('span', { className: 'kanban-title' }, card.title),
      badges.length > 0 && h('span', { className: 'kanban-badges' }, ...badges),
      card.labels?.length > 0 && h('span', { className: 'kanban-labels' }, ...card.labels.map((label) => h('span', { className: `kanban-label ${label.color}`, title: label.name }, label.name))));
    button.addEventListener('dragstart', (event) => {
      dragging = { cardId: card.id, title: card.title, fromList: list.id };
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', card.title);
      requestAnimationFrame(() => button.classList.add('dragged'));
    });
    button.addEventListener('dragend', () => {
      button.classList.remove('dragged');
      dragging = null;
      for (const marker of el.querySelectorAll('.kanban-drop')) marker.remove();
    });
    return button;
  }

  // Where a card dragged over a list would go: before the first card whose middle is below the
  // pointer, counted among the cards that stay (the one dragged left out), with a line showing it.
  function dropIndex(cardsEl, y) {
    const others = [...cardsEl.querySelectorAll('.kanban-card')].filter((one) => one.dataset.card !== dragging?.cardId);
    const index = others.findIndex((one) => {
      const box = one.getBoundingClientRect();
      return y < box.top + box.height / 2;
    });
    return { index: index < 0 ? others.length : index, before: index < 0 ? null : others[index] };
  }
  function watchDrop(at, list, cardsEl) {
    cardsEl.addEventListener('dragover', (event) => {
      if (!dragging) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'move';
      const { before } = dropIndex(cardsEl, event.clientY);
      let marker = el.querySelector('.kanban-drop');
      if (!marker) marker = h('div', { className: 'kanban-drop', 'aria-hidden': 'true' });
      if (marker.parentElement !== cardsEl || marker.nextElementSibling !== before) cardsEl.insertBefore(marker, before);
    });
    cardsEl.addEventListener('dragleave', (event) => {
      if (!cardsEl.contains(event.relatedTarget)) cardsEl.querySelector('.kanban-drop')?.remove();
    });
    cardsEl.addEventListener('drop', async (event) => {
      if (!dragging) return;
      event.preventDefault();
      const moved = dragging;
      const { index, before } = dropIndex(cardsEl, event.clientY);
      dragging = null;
      cardsEl.querySelector('.kanban-drop')?.remove();
      // Counted among all the list's cards, those another milestone hides too: before the card it
      // was let go above, else just after the last one showing.
      const stay = list.cards.filter((card) => card.id !== moved.cardId);
      const shownHere = [...cardsEl.querySelectorAll('.kanban-card')].map((one) => one.dataset.card).filter((id) => id !== moved.cardId);
      const position = before
        ? stay.findIndex((card) => card.id === before.dataset.card)
        : shownHere.length ? stay.findIndex((card) => card.id === shownHere.at(-1)) + 1 : index === 0 && stay.length ? stay.length : index;
      await api.moveCard(at.boardId, moved.cardId, list.id, position).catch(() => {});
      if (moved.fromList !== list.id) onNote({ text: `Moved “${moved.title}” to ${list.name}`, detail: `Moved the card “${moved.title}” (${moved.cardId}) to the list “${list.name}” (${list.id}) on the board “${at.name}” (board_id ${at.boardId})` });
    });
  }

  // --- A card, open ---------------------------------------------------------------------------

  function openCard(cardId) {
    if (!here) return;
    here.card = cardId;
    remember();
    render();
  }
  function closeCard() {
    if (!here?.card) return;
    here.card = null;
    remember();
    render();
  }

  // The card open, in a dialog over the board: its labels, title, list, due date, description and
  // checklist, all to read. Opening it marks it read.
  let cardDialog = null;
  function showCard(board) {
    const found = board && here?.card && board.lists.map((list) => ({ list, card: list.cards.find((one) => one.id === here.card) })).find((one) => one.card);
    if (!found) {
      if (cardDialog?.open) {
        cardDialog.dataset.closing = '1';
        cardDialog.close();
      }
      cardDialog?.remove();
      cardDialog = null;
      return;
    }
    const { list, card } = found;
    if (card.unread) api.markRead(here.boardId, card.id).catch(() => {});
    const due = dueOf(card.due);
    const description = h('div', { className: 'card-description' });
    if (card.description) renderMarkdown(description, card.description);
    else description.append(h('p', { className: 'muted' }, 'No description.'));
    const done = card.checklist?.filter((item) => item.done).length ?? 0;
    const body = h('div', { className: 'card-dialog-body' },
      h('div', { className: 'card-dialog-head' },
        h('div', { className: 'card-dialog-title' },
          card.labels?.length > 0 && h('span', { className: 'kanban-labels' }, ...card.labels.map((label) => h('span', { className: `kanban-label ${label.color}` }, label.name))),
          h('h2', { id: 'card-dialog-title' }, card.title),
          h('p', { className: 'muted' }, `In ${list.name}`, card.milestone && milestoneOf(here, card) && ` · ${milestoneOf(here, card).name}`, due && ` · Due ${due.text}`))),
      h('section', {}, h('h3', {}, 'Description'), description),
      card.checklist?.length > 0 && h('section', {},
        h('h3', {}, `Checklist · ${done}/${card.checklist.length}`),
        h('ul', { className: 'card-checklist' }, ...card.checklist.map((item) => h('li', { className: item.done ? 'done' : '' }, h('input', { type: 'checkbox', disabled: true, ...(item.done && { checked: true }) }), h('span', {}, item.text))))));
    if (!cardDialog) {
      cardDialog = h('dialog', { className: 'card-dialog', 'aria-labelledby': 'card-dialog-title' });
      cardDialog.addEventListener('close', () => {
        if (!cardDialog?.dataset.closing) closeCard();
      });
      cardDialog.addEventListener('click', (event) => {
        if (event.target === cardDialog) closeCard();
      });
      layer.append(cardDialog);
    }
    // The close button is the dialog's, outside what scrolls, so it stays in the top right corner.
    const close = h('button', { className: 'icon-button card-dialog-close', type: 'button', 'aria-label': 'Close', title: 'Close', onclick: closeCard }, svg(ICON_CLOSE, 'icon'));
    cardDialog.replaceChildren(close, body);
    if (!cardDialog.open) cardDialog.showModal();
  }

  // --- The bottom bar -------------------------------------------------------------------------

  // The bottom bar is the actions bar: with nothing to decide (as yet), a sentence on what's going on.
  // The milestone picker, made as the other apps' draft picker is (the user's choice, 2026-12-12):
  // a button in a floating capsule naming what's shown, opening a card of choices over it, each a
  // name with a line under it (its due date and cards), the one shown highlighted.
  let milestoneCard = null;
  function milestonePicker(bar) {
    const named = bar.shown === 'all' ? 'All milestones' : bar.shown === 'none' ? 'No milestone' : bar.milestones.find((m) => m.id === bar.shown)?.name ?? 'All milestones';
    const button = h('button', { className: 'tool-button milestone-button', type: 'button', 'aria-haspopup': 'menu', 'aria-expanded': 'false', title: 'Show one milestone, or all' },
      h('span', { className: 'milestone-label' }, named), svg(ICON_CHEVRON_DOWN));
    const cardsIn = (n) => many(n, 'card');
    const options = [
      { id: 'all', name: 'All milestones', about: `Every card on the board · ${cardsIn(bar.total)}` },
      ...bar.milestones.map((m) => ({ id: m.id, name: m.name, about: [m.due && `Due ${dueOf(m.due).text}`, cardsIn(m.cards ?? 0)].filter(Boolean).join(' · ') })),
      { id: 'none', name: 'No milestone', about: `Cards in no milestone · ${cardsIn(bar.total - bar.milestones.reduce((sum, m) => sum + (m.cards ?? 0), 0))}` },
    ];
    const close = () => {
      milestoneCard?.remove();
      milestoneCard = null;
      button.setAttribute('aria-expanded', 'false');
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('keydown', escape, true);
    };
    const outside = (event) => {
      if (!milestoneCard?.contains(event.target) && !button.contains(event.target)) close();
    };
    const escape = (event) => {
      if (event.key === 'Escape') { event.stopPropagation(); close(); button.focus(); }
    };
    const choose = (id) => {
      close();
      if (id === bar.shown) return;
      localStorage.setItem(milestoneKey(bar.boardId), id);
      const name = id === 'all' ? 'all milestones' : id === 'none' ? 'cards in no milestone' : `the milestone “${bar.milestones.find((m) => m.id === id)?.name}”`;
      onNote({ text: `Showing ${name}`, detail: `Showing ${name}${id !== 'all' && id !== 'none' ? ` (${id})` : ''} on the board (board_id ${bar.boardId})` });
      render();
    };
    button.addEventListener('click', () => {
      if (milestoneCard) return close();
      milestoneCard = h('div', { className: 'tool-card milestone-card', role: 'menu' }, ...options.map((option) =>
        h('button', { className: 'tool-option milestone-option', type: 'button', role: 'menuitemradio', 'aria-checked': String(option.id === bar.shown), onclick: () => choose(option.id) },
          h('span', { className: 'tool-option-text' }, h('strong', {}, option.name), h('span', {}, option.about)))));
      layer.append(milestoneCard);
      // Where SmartDoc's drafts card opens: centred on the button, inside the window, its foot just
      // over the bottom bar (the bar's height less 4px).
      const at = button.getBoundingClientRect();
      const width = milestoneCard.offsetWidth;
      milestoneCard.style.left = `${Math.max(8, Math.min(innerWidth - width - 8, at.left + at.width / 2 - width / 2))}px`;
      milestoneCard.style.bottom = `${bottomBar.offsetHeight - 4}px`;
      button.setAttribute('aria-expanded', 'true');
      document.addEventListener('pointerdown', outside, true);
      document.addEventListener('keydown', escape, true);
    });
    return h('div', { className: 'toolbar-group milestone-nav' }, button);
  }

  function showBar(said, bar = null) {
    bottomBar.hidden = !said;
    if (!said) return bottomBar.replaceChildren();
    if (!bar) return bottomBar.replaceChildren(h('p', { className: 'review-bar-text', title: said }, said));
    const markAll = bar.unread > 0 && toolbarButton({
      label: 'Mark All Read',
      id: 'mark-all-read',
      title: `Mark ${bar.unread === 1 ? 'the unread card' : `all ${bar.unread} unread cards`} on this board as read`,
      onClick: () => {
        markAll.disabled = true;
        bar.markAllRead().catch(() => render());
      },
    });
    const addList = toolbarButton({ label: 'Add List', id: 'add-list', title: 'Add a list at the end of the board', onClick: () => bar.addList() });
    // The milestone shown, on the left, once the board has any (the AI makes them).
    const picker = bar.milestones.length > 0 && milestonePicker(bar);
    bottomBar.replaceChildren(
      h('div', { className: 'review-bar-start' }, picker || null),
      h('div', { className: 'review-bar-actions' }, decideGroup([markAll, addList].filter(Boolean))),
    );
  }

  api.onBoardsChanged(() => render());
  api.onNewBoard(() => newBoard(here ? null : shownFolder));
  // A board opened from Home, or an AI's cards, in this tab (see main.js's openInTab).
  api.onOpenBoard?.((request) => {
    if (!request?.boardId) return;
    if (inHome) return open(request);
    here = { boardId: request.boardId, name: request.name ?? '', card: request.card ?? null };
    remember();
    render();
  });
  // A card the AI shows the user (show_card), opened.
  api.onShowCard?.(({ boardId, card } = {}) => {
    if (here?.boardId === boardId && card) openCard(card);
  });
  const ready = render();
  return {
    ready,
    stop: () => {
      document.removeEventListener('keydown', historyKeys);
      document.removeEventListener('cut', onCut);
      document.removeEventListener('paste', onPaste);
      document.removeEventListener('keydown', onEscape);
    },
  };
}

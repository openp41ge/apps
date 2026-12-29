2026-12-19

# Cards in place of the apps, and Schema and Topic tabs

What SmartDoc, SmartSpec, SmartPlan and SmartPrep did moves into openp41ge as kinds of card and two
new kinds of tab, not as apps. The user's decisions, 2026-12-19, unless marked **(proposed)**. (Tab
kinds were dropped and brought back on 2026-12-22, the ordinary tab named Playground; and everything
is in a space, for syncing later: see Spaces.)

## Names

- "SmartDoc" is retired: it was a **document card** (built 2026-12-19), then split into a **PDF card** and
  a **Markdown card** (the user's choice, 2026-12-21, built that day): each lists its own kind, with
  folders of its own, as tables will. One library holds them all, so drafts, variations, threads and
  links work alike for each.
- SmartSpec and SmartPrep aren't brought over as apps: a tab's middle and sides are their board
  already, so only their cards were missing.
- The **Smart app card is gone** from the bar under the cards, the PDF and Markdown cards in its place, which
  shows all the documents. (Built 2026-12-19.) "Smart apps" stays free for cards users register
  themselves.

## The cards

| Card | What it is |
|---|---|
| PDF | As the document card was. Word, Excel, PowerPoint files and pictures become one. |
| Markdown | Writing, with links to other cards. A Markdown file dropped opens as one, not as a document. |
| Table | As Notion's databases: simple data, or tables related to each other. |
| Diagram | Flows, sequences, mind maps, timelines, trees and quadrants, written by the AI as data and drawn by the app, as SmartSpec's. |
| Contract | A schema's promises, their checks, where its code is and how it's run, and the test runner's results. |

**Diagram** (built 2026-12-22, from wireframes the user reviewed and approved that day)
- Kept in the library as a document of kind "diagram", each draft docs/<id>.diagram, JSON: its kind,
  its own fields and its lists, every item with an id kept for good (`src/diagram.rs`). Nothing about
  where things go is kept: the app lays each kind out itself (`ui/diagram-draw.js`).
- Six kinds (the user's choice, 2026-12-22: the two planned and four more, each with its drafts
  compared): flow, on a grid of even rows and columns, a box to a cell, going back dashed; sequence,
  each message a row of the same height, numbered; mind map, a branch a colour, a line two branches
  share striped in both; timeline, above and below by turns, the next or today's marked; tree, the
  subject, its parts, then an outline to any depth under each, a point with its own folded or not,
  saying how many it holds; quadrant, points on two scales, a quarter shaded as where to start. A
  state diagram held back.
- The key is a small box in the bottom-left corner, one item under another, growing upwards, then
  scrolling.
- It's read, not drawn by hand: the AI makes one (new_diagram) and changes one (change_diagram, an
  item at a time, all or none) as a draft preview, as with Markdown and tables.
- A draft preview isn't drawn beside the draft before it: what it changed is marked where it is, green
  added, red removed, amber changed, each with its sign and word and its own switch, Before or After,
  and Changed where its words were edited rather than replaced (or a quadrant's point moved), After to
  start; the lines go with their boxes. The row along the bottom has Before and After for all of them
  at once, beside Discard and Accept. No grid lines are drawn: only a changed part's place is tinted.
- Not yet: threads on a diagram's parts, by a long press.

**Markdown** (built 2026-12-20)
- Kept in the library as a document of kind "note", its text as docs/<id>.md, beside the others in
  the Markdown card's list. A .md file dropped opens as one.
- It's read, not typed in: changing it is the AI's. A long press on it, or on words highlighted, begins a
  thread about them, as on a PDF. (The user's choice, 2026-12-20, once typing had been tried. So there's
  no making an empty one by hand, and its boxes aren't ticked by hand.)
- Nothing in it is taken as HTML, and no picture is fetched: a picture is a link to it.
- `#<heading>` in a link is the heading's words in small letters joined by dashes.
- The AI reads those in its tab, unless they're kept out, as PDFs. It changes one by writing its next
  draft, a preview only the user accepts or discards, and its suggestions are threads beside their
  passages. Any web address the draft adds is said in the thread.
- It makes new ones when asked: kept in the Markdown card's list, with a button in the thread to open it.
- The row along the bottom is a PDF's, without the page layouts. (The user's, 2026-12-20.) A preview is
  compared in one page, what's gone and what's new marked in their places.
- Only the one line of drafts: no variations yet.

**Tables** (the card, its drafts, the AI's tools, threads on cells and the board built 2026-12-21)
- A card of their own, listing the tables, with folders of their own, as PDFs and Markdown have. (The
  user's choice, 2026-12-21.) Kept as a document of kind "table", each draft as docs/<id>.table
  (JSON: src/table.rs), drawn by ui/table.js.
- Drawn in a box with a line all round, the card's width at least, that scrolls inside its edges, as
  Notion's; only the rows in sight are drawn, as a table may be very big (ui/table-grid.js; the
  user's choice, 2026-12-21). Find looks in the whole table, not only what's drawn. (A preview
  compared, and the board, still draw every row.)
- Cells are picked as a spreadsheet's: a click picks one, ⌘-click adds or takes out one, dragging
  picks a group (the arrows and Tab move); a long press on them begins a thread about them all, as on
  words highlighted on a PDF; Escape lets them go, ⌘C copies them, Delete empties them. A click anywhere else lets them go. (The user's choices,
  2026-12-22.)
- A column's head opens its menu, as Notion's: sorted by it either way, or the table's own order
  again (only as it's shown, not on the board); for a choice column, the board's lanes by it; and
  "Ask your AI to change this column…", a thread about its cells, as what a column is stays the AI's.
  Its sort and lanes are kept for the table on this Mac, whichever card shows it, as its columns'
  widths are; a card's address keeps only whether it's a board. (The user's choices, 2026-12-22.)
- Columns have types: text, number, date, choice, check, and link, to rows of another table. Rows
  and columns have ids kept for good, for threads and links.
- Its cells can be typed in by hand (the user's choice, 2026-12-22, in place of 2026-12-20's, that it's
  read, not typed in, as Markdown is): a cell picked, typing takes the place of what's in it; Enter,
  a double click or a click on it again changes it (ui/table-edit.js). A choice is picked from its
  options, a check's box clicked (an empty one shows as it's pointed at); links are the AI's. Each
  change is made to the newest draft straight away (library.rs's table_by_hand), those one soon after
  another (15 minutes) going into the same draft, so a few cells typed in aren't a draft each.
  Columns are made wider or narrower by their heads' edges, kept for the table on this Mac, not in
  its drafts.
- The AI reads it (read_table) and writes its next draft
  (change_table: cells set, rows and columns added, moved, changed or taken out, all or none), a
  preview compared in one table. A column whose type changes is compared as one gone and one new.
  It makes new ones (new_table). No suggestions on tables yet.
- Each row opens as a Markdown card, with a link of its own. (proposed)
- A board is a way of viewing a table, grouped by a choice column such as Status, so SmartPlan needs
  no card of its own (built 2026-12-21: the Board button in the card's bottom row, where a PDF's page
  layouts are; the column chosen in its menu, in the table). Its cards can be dragged to another lane, or
  another place in theirs, by hand, as that's convenient, though moving them is mostly the AI's. (The
  user's choice, 2026-12-21.) A move is the next draft straight away, as it's the user's own
  (library.rs's table_by_hand), made only to the newest draft; a preview waiting has it made too,
  and holds it up if it can't be. A long press on a card's field begins a thread on that cell.
- An Excel file is a document, with Open as Table in its card's menu.
- Totals and formulas across tables come later. (proposed)
- A thread about cells, as SmartSpec's had (built 2026-12-21: ui/cells.js, and table.js's marks; the
  user's choice, 2026-12-21: bring it over; SmartSpec's
  `cellsCard` in schemas.js, and `targetAt`, `cellsIn` and `markCells` in packages/ui's comments.js,
  in tw050x/smartdesktop):
  - A long press on a cell begins a thread about that cell.
  - The thread's card shows the table, the cells chosen strong and the rest faded, with one line round
    the shape they make together, opened at them.
  - Until its first message is sent, clicking or dragging over cells adds them or takes them out, in
    any shape, not only rectangles (the user's choice then: corners made only rectangles). Dragging does
    to each cell what the first did, and at least one stays chosen. The table's own card marks them as
    they change. Once it's sent, it's fixed.
  - The table's card marks cells that have threads, as passages are marked, and pressing them opens the
    thread.
  - The AI is given the cells by row and column, with their words, and told they're only some of the
    table, to read the rest before saying what isn't in them (it said a date was missing when it was
    only in a cell not picked).
  - A thread's cells are of the draft it was asked in, as a PDF's passages are.
  - The same could do for a Markdown card's tables, whose long press now picks a cell's words.
    (proposed)

### Code

A human readable description of some code, in a file or in the order it runs across files (the
user's idea and design, 2026-12-23, worked out on a wireframe canvas). Built 2026-12-23
(`src/repo.rs`, `src/code.rs`, `ui/code.js`, `ui/code-lay.js`).

- A code card is of a repository the app has downloaded, at one commit: later commits are forgotten.
  Tracking a repository's progress belongs to a contract tied to it (step 7), whose test runner the
  downloads are for. (The user's choice, 2026-12-23.)
- Downloaded as a bare clone (spaces/local/repos/<id>.git, listed in repos.json), from a web address
  or a folder on the Mac, with git, never asking for a password. What .gitignore leaves out is never in it;
  files that may hold secrets (.env files, keys, certificates, credentials) are never read by the AI or
  shown, and the card says both, and that what the AI reads is sent to its company. (The user's
  choice, 2026-12-23: "Secrets and ignored files".)
- The AI opens a repository, as the user asks in a thread (open_repo), never the user in the card
  (the user's choice, 2026-12-23): opened again if it was downloaded before, unless the latest is asked
  for, which is got into the same copy (Get Latest; the commits of its code cards held first, in
  refs/kept/). The empty card, as the user drags it out, lists the repositories and code cards in
  columns as the other lists (the user's design, 2026-12-23, from the wireframes): by where each came
  from, stacked as folders (Repositories › GitHub › openp41ge; a folder on this Mac under This Mac),
  copies of one address as one; then its branches, a branch's commits (newest first, 50 more as it's
  scrolled to its end), the code cards at a commit. Every column the same width, the row scrolling
  sideways, every other one tinted; no headings in a column, and where it's from only in the first.
  With none, it says to ask the AI to open a repository in it, giving its number (#13, from its view),
  which the AI is told too. The commit chosen in it, or the one the AI opened it at, is the one the AI
  reads, should it fill the card (new_code, into). The AI reads it with list_code, read_code and
  search_code; besides what it opens, only the repositories of code cards in the tab, or of one
  waiting. A repository cleared is listed by the commits of its code cards (each card keeps its
  commit's first line and when), with Download Again.
- The AI chooses what a card holds (the user's choice: no switch between them):
  - a map of one file, all of it, in parts, with the execution flows through it found and each a
    colour; a part in several striped in all of theirs, a key under the column's head;
  - or what runs, from where it starts, in parts in order, across files: each part's title says where
    it came from ("next, from line 284", "further down", "back up", another file), with an arrow, and
    lines join a part to the next in another column.
- A column a file, shown as an editor would, scrolling sideways when there are many; new files to the
  right. Each column switches between Explain and Code (the part's lines with the two either side
  faded). Each part one block, its title always shown, one colour with its parts alternating in two
  shades; a larger gap only where the order leaves the file and comes back. Its file's line numbers
  beside its explanation, one to a row, the first, a ⋮ and the last (never a range on one line), and
  the explanation one line, centred. A file map down each column's right edge, as VS Code's, which
  isn't a scroll bar. No bottom row, nor drafts: a card can't be changed, and the AI makes another.
- Cleared in the background (`src/tidy.rs`, a minute after opening, then every six hours): a
  repository no kept card needs, in a tab open, among Home's recent tabs or in a topic (a schema's too,
  once there are schemas), and that the AI hasn't used for a day. Only its copy goes: its entry (where
  it came from, its commit) and its code cards stay, which still show their parts, and download it again
  at that commit with Download Again. Settings › Code removes what's cleared for good, cards and all,
  asked first. (The user's choices, 2026-12-23.)
- What housekeeping does is written down, to be looked back on: each run (or why it cleared nothing),
  each repository cleared (where from, its commit, the space it took, when last used, and why), each
  downloaded again (and which card asked), and what the user removed for good, one line each in the
  space's `tidy-history.jsonl` (the newest 5,000), shown in Settings › Code › Housekeeping history.
  Removing for good also takes out what the history says of those removed (where from, commit, card
  names), the lines staying as of "a repository since removed". (The user's choices, 2026-12-23.)
- Later (proposed): a thread on a part, and the file map clicked to go to a part.

Later, or not at all: a picture card, and audio and video with SmartStudio's timeline, later
(proposed). Adverts are left out for now. SmartSpec's overview, a map of everything in it with its
links drawn, is dropped: the user never really used it.

## Three kinds of tab

**Playground**, **Schema** and **Topic**. (The user's choice, 2026-12-19, kept 2026-12-22 after a day
of trying without: a schema card owning a tab of its own, a canvas in it, or no schema at all, each
put the same rules somewhere less clear. "I'd rather have the Playground where you can do whatever,
then the Schema and a Topic with different rules.") A Playground is the ordinary tab, renamed.

| | Playground | Schema | Topic |
|---|---|---|---|
| For | Browsing and everyday work, anything goes | Designing a system | Learning or preparing for something |
| Cards of its own | None | Contracts, as many as wanted (the user's choice, 2026-12-29), and Markdown, tables and diagrams | Markdown, tables and diagrams |
| The AI's changes | As now | A draft of the whole schema, accepted together, as SmartSpec's | Previews, as everywhere (the user's choice, 2026-12-22, in place of SmartPrep's written straight in) |
| A long press | A thread | A thread | A thread, whose answer can become a new card, the words asked about linked to it |
| Closing it | The tab goes, as now | Put away on Home | Put away on Home |

- A tab's kind is shown on the tab itself, in the tab bar, by its own icon and a tint, and nowhere in
  the cards' room: a label there would take room for nothing. (proposed, 2026-12-22: the user's
  worry that saying what a tab is "seems like a total waste of space")
- Links between cards work across every kind of tab: the rules are about closing and deleting, not
  linking.

The details below are proposed, put to the user 2026-12-19 and not objected to.

**Cards that can't be deleted by accident**
- A schema's or topic's own cards can't be closed, only moved between the middle and the sides. (The
  user's choice, 2026-12-22, over closing one putting it aside.)
- Deleting one is separate, in its ⋯ menu. It asks first, naming the cards that link to it.
- The contract goes only with its schema.
- Anything else opened there (web pages, threads, documents) closes as usual, and is there again when
  the tab is, but isn't part of it.

**Where things live** (in each space: the user's choice, 2026-12-22)
- Every card has one home: a schema, a topic, or its space's library (Markdown and tables made in a
  Playground, beside the documents). A topic's own are listed only in it, not in the Markdown and
  table cards' lists. (The user's choice, 2026-12-22.)
- It can be opened in any tab of its space: the same card, so a change shows everywhere. Closing it
  away from its home changes nothing there.
- It moves from one home to another only by Move to This Schema or Move to This Topic in its ⋯ menu.
  Dragging it onto a tab only opens it there.
- Home has no sections or folders for them: it only lists tabs used recently, and a schema or topic
  put away is among them, by when it was last open, its tile marked with its kind (the user's
  choice, 2026-12-22, in place of sections of their own with folders). ⌘T is still a Playground.

## Convert to

The user's choice, 2026-12-19, confirmed 2026-12-22.

- A right click on a Playground has **Convert to**, a submenu of **Schema** and **Topic**, so kinds
  added later don't lengthen the menu.
- Only a Playground has it. A schema or topic never becomes a Playground again, and neither becomes
  the other.
- It's named after the tab's front card, asking nothing (the user's choice, 2026-12-22: renamed by
  asking the AI), and changes the tab where it is, its layout and threads as they were.
- The tab's PDFs, Markdown and tables all become its own, and so does any opened in it later (the
  user's choice, 2026-12-22). (In place of a ticked list, proposed before.)
- Web pages, documents and threads stay open, not part of it. (proposed)
- A schema gets an empty contract, which the AI can offer to draft. (proposed)
- As there's no way back, it says so before it's done. (proposed)

## Spaces

For backups and syncing to accounts later, not built now but prepared for. (The user's choices,
2026-12-22, unless marked.)

- Everything is in one **space**: **Local**, on this Mac only and never synced (all there is now),
  or one for each account the user's signed into. Documents, drafts, tables, threads, tabs, folders,
  schemas and topics each belong to exactly one, and nothing refers from one to another.
- **Never crossing, not even to an AI.** A tab is of one space, its cards all of it; a thread's AI
  reads, finds and writes in its space only, its tools given that space's folder and nothing else.
- **One window, tabs of several spaces**, each tab's space shown by its colour in the tab bar. (Not a
  window a space, as browsers' profiles are.)
- The AIs: each space may have its own accounts with them later; for now, whatever's signed in
  already, as now.
- Prepared for (proposed):
  - On disk, a folder for each space, with its library, documents, threads and records; only the
    app's own (settings, the update track, windows' places) outside them. Signing out of an account
    can take its folder away whole. Today's data becomes the Local space's.
  - The AIs' own records (Claude Code's and Codex's sessions and memory, in the home folder) kept a
    space apart, each space running them with a folder of its own.
  - Web cards' cookies and logins a space apart (a web data store each), so a work login never shows
    in a personal space.
  - Links within a space, each naming its space (see Links).
  - Moved or copied from one space to another only by the user, in a menu, never by the AI.
  - Ids that can't clash between Macs: random, for things made from now (today's are from the clock).
  - Each document's details in a file of its own, not all in library.json, so two Macs changing
    different documents don't collide.
  - History that only grows: drafts already never change once written; changes made in place (edits
    by hand going into the newest draft) and deletions leave a mark (when changed, and that it was
    deleted), which syncing needs.
  - A key for each space, when there's syncing, so a backup can be kept without being read.
- Built 2026-12-22: spaces/local/ in the app's data, holding library/ (documents/<id>.json and
  folders/<id>.json), docs/, threads/, managers/ and ai/, moved there on the first start (renamed,
  so nothing's copied; the old library.json kept beside, as library-before-spaces.json); ids of
  things made since are random (`d-<24 hex>`, and t-, f-, v-). The window's tabs (session.json) and
  their snapshots stay the app's until tabs have spaces. Still to do: deletions and in-place changes
  leaving their mark, the AIs' records, web data and tabs a space apart, and the tab's colour.

## Links

By id, as built 2026-12-20, and always: readable links (names made by the app over hidden ids, and
links without a scheme inside the app) were weighed on 2026-12-22 and dropped, as the user sees them
as one with the scheme. The id never needs reading: the AI writes a link with the thing's name as
its words.

- `openp41ge://<space>/card/<id>`, and `#page-3`, `#<heading>`, a row or a promise for a part of it,
  `?variation=<id>` for a variation. A schema or topic has one too, which opens its tab. They survive
  renaming and moving, as the id never changes.
- **The space is in the link** (the user's, 2026-12-22): `local`, or an account's space by an id of
  its own (`s-<random>`), never the account's name or email, so a link pasted elsewhere gives nothing
  away. **"local" is the Local space's and no other's**: an account's space is never named it. Links
  written before spaces have none, and are Local's.
- **Inside openp41ge, a link opens only in its own space.** One to another space's isn't followed:
  it says it's in another space, and not what it is, as even its name would cross. The AI is given
  and told only its own space's, so it can't write one to another. (proposed)
- **From outside** (Notes, Mail), a link opens in a tab of its space. (proposed)
- An account space's links work on any Mac signed into it, its ids the same on each; Local's only on
  this Mac. Signed out, its links say it isn't on this Mac. (proposed)
- Moved to another space by the user, a thing keeps its id (links left in the old space say it's
  gone); copied, the copy's ids are new, so no link quietly opens it. (proposed)
- A click brings the card forward if it's in the tab, and opens it there if it isn't. One to a card
  that has been deleted says so. (proposed)
- A link only ever opens something. A web page can't follow one without the user being asked, as a
  page could otherwise open the user's own cards. (proposed)
- They work only on Macs with the space, as what they're to is only there.
- A development copy needs a scheme of its own, or macOS could send it the released app's links.
  (proposed)
- The AI writes them. Typing one works, but nothing's provided for making one: no picker, and no Copy
  Link. (The user's, 2026-12-20: it's meant to be AI driven.)
- Built 2026-12-20, as `openp41ge://card/<id>`: documents (`?variation=<id>`, `#page-3`), Markdown
  headings and threads, from threads' replies, documents, the address box, Home and other apps.
  Still to come: the space in them, tabs, and parts of tables and contracts.

## To decide

- Whether there are other kinds of tab: a Project, with a board and its documents, say.

## Order

1. SmartDoc renamed, and the Smart app card gone. Done 2026-12-19.
2. Links, and the Markdown card. Done 2026-12-20.
3. Tables, with the board view. Done 2026-12-22.
4. Spaces, made ready: today's data the Local space's, new ids random, each document's details a file
   of its own. Nothing to see. Done 2026-12-22 (`src/space.rs`).
5. Topic, and Convert to › Topic. Begun 2026-12-22 (`src/topic.rs`): topics/<id>.json in the space,
   its tab's key its id; Convert to › Topic on a Playground's right-click (Schema there, not yet);
   its tab's book and tint; its own cards unclosable, and those its AI makes its own; closing its tab
   putting it away on Home, under Topics, as it was laid out. Its AI told it's in a topic, and what
   it makes there kept there; a thread's answer offered as a card (a button under the reply, which
   keeps it), or made when asked; a card made from a thread about a passage opened by a button
   beside the passage's thread button (the user's choices, 2026-12-22). Renamed by its AI when asked;
   deleted from its tile on Home, asked first there, with its own documents, its threads and its AI's
   record. Put away, among Home's recent tabs (no folders). Done 2026-12-22.
6. Diagrams. Done 2026-12-22 (`src/diagram.rs`, `ui/diagram.js`): see Diagram, above.
   Code, with repositories downloaded. Done 2026-12-23: see Code, above.
7. Contracts and the test runner, Schema, and Convert to › Schema. Planned in `2026-12-29-contracts.md`.

What's left of `2026-12-18-threads.md` (the AI reading web cards, the researcher, acting on web cards)
isn't placed among these yet.

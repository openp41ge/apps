2026-12-19

# Cards in place of the apps, and Schema and Topic tabs

What SmartDoc, SmartSpec, SmartPlan and SmartPrep did moves into openp41ge as kinds of card and two
new kinds of tab, not as apps. The user's decisions, 2026-12-19, unless marked **(proposed)**.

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
| Diagram | Flows and sequences, written by the AI as data and drawn by the app, as SmartSpec's. (proposed) |
| Contract | A schema's promises, their checks, where its code is and how it's run, and the test runner's results. |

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

Later, or not at all: a picture card, and audio and video with SmartStudio's timeline, later
(proposed). Adverts are left out for now. SmartSpec's overview, a map of everything in it with its
links drawn, is dropped: the user never really used it.

## Three kinds of tab

There's no keeping of an ordinary tab, and no marking of its cards (both suggested, and turned down:
they didn't separate what each tab is for). What a tab is for is its kind.

| | Tab | Schema | Topic |
|---|---|---|---|
| For | Browsing and everyday work, as now | Designing a system | Learning or preparing for something |
| Cards of its own | None | One contract, and Markdown, tables and diagrams | Markdown, tables and diagrams |
| The AI's changes | As now | A draft of the whole schema, accepted together, as SmartSpec's | Written straight in, marked New or Updated until read, as SmartPrep's |
| A long press | A thread | A thread | A thread, whose answer can become a new card, the words asked about linked to it |
| Closing it | The tab goes, as now | Put away on Home | Put away on Home |

The details below are proposed, put to the user 2026-12-19 and not objected to.

**Cards that can't be deleted by accident**
- A schema's or topic's own cards can't be closed, only moved between the middle and the sides.
- Deleting one is separate, in its ⋯ menu. It asks first, naming the cards that link to it.
- The contract goes only with its schema.
- Anything else opened there (web pages, threads, documents) closes as usual, and is there again when
  the tab is, but isn't part of it.

**Where things live**
- Every card has one home: a schema, a topic, or the library (Markdown and tables made in an ordinary
  tab, beside the documents).
- It can be opened in any tab: the same card, so a change shows everywhere. Closing it away from its
  home changes nothing there.
- It moves from one home to another only by Move to This Schema or Move to This Topic in its ⋯ menu.
  Dragging it onto a tab only opens it there.
- Schemas and topics have sections of their own on Home, with folders. New ones are made there, or
  from a right click on the tab bar's +. ⌘T is still an ordinary tab.
- Their tabs show their own icon and name.

## Convert to

- A right click on an ordinary tab has **Convert to**, a submenu of **Schema** and **Topic**, so kinds
  added later don't lengthen the menu.
- Only an ordinary tab has it. A schema or topic never becomes an ordinary tab again, and neither
  becomes the other.
- It asks for a name and a folder, and changes the tab where it is, its layout and threads as they
  were. (proposed)
- The tab's Markdown, tables and diagrams are listed, ticked: those left ticked move from the library
  into it; the others stay in the library, and open in the tab. (proposed)
- Web pages, documents and threads stay open, not part of it. (proposed)
- A schema gets an empty contract, which the AI can offer to draft. (proposed)
- As there's no way back, it says so before it's done. (proposed)

## Links

- `openp41ge://card/<id>#part` for a card, or a heading, row or promise in it, and
  `openp41ge://tab/<id>` for a schema or topic. By id, so renaming or moving breaks none.
- A click brings the card forward if it's in the tab, and opens it there if it isn't. One to a card
  that has been deleted says so. (proposed)
- A link only ever opens something. A web page can't follow one without the user being asked, as a
  page could otherwise open the user's own cards. (proposed)
- They work only on this Mac, as what they're to is only here.
- A development copy needs a scheme of its own, or macOS could send it the released app's links.
  (proposed)
- The AI writes them. Typing one works, but nothing's provided for making one: no picker, and no Copy
  Link. (The user's, 2026-12-20: it's meant to be AI driven.) Markdown isn't
  changed by hand at all. (the user's, the same day)
- Built 2026-12-20 for documents (`?variation=<id>`, and `#page-3` for a page) and threads: from
  threads' replies, documents, the address box, Home and other apps. The AI is told each document's, and
  links the pages it names. Headings of Markdown cards too.
  Still to come: tabs, and parts of tables and contracts.

## To decide

- Whether there are other kinds of tab: a Project, with a board and its documents, say.

## Order

1. SmartDoc renamed, and the Smart app card gone. Done 2026-12-19.
2. Links, and the Markdown card. Done 2026-12-20.
3. Tables, with the board view.
4. Topic, and Convert to › Topic.
5. Diagrams.
6. Contracts and the test runner, Schema, and Convert to › Schema.

What's left of `2026-12-18-threads.md` (the AI reading web cards, the researcher, acting on web cards)
isn't placed among these yet.

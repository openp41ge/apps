2026-12-29

# Extensions, storefronts and tab types

The user's direction, 2026-12-29: people define their own kinds of tab and which cards each offers,
and every card but the web and thread cards is an **extension** (the user's word, never "plugin"),
made on this Mac with their AI or installed from a **storefront**. It changes
`2026-12-19-cards-schemas-topics.md` (Schema and Topic as kinds the app defines) and
`2026-12-29-contracts.md` (the contract card in a Schema tab). Marked **(proposed)** where it's mine
and the user hasn't seen it yet.

## What's built in

- **Cards:** the web card and the thread card, on every tab (the user's choice). Nothing else: the
  cards there are now (PDF, Markdown, table, diagram, code) become extensions in the openp41ge
  storefront (the user's choice: "I don't expect the cards we currently have to be built in").
- **Tabs:** the Playground, which can't be deleted (the user's choice); and the app's own pages that
  fill a tab, Home, Settings and the **Storefront** (below).

## Tab types

- People define their own, and which cards each offers (the user's choice); threads and web cards are
  always there. A Schema tab is then one a person defines, with contract cards in it.
- **(proposed)** A tab type is a few rules, those the Topic and Schema tabs differed by:
  - the cards that can be made in it, from those installed;
  - whether what's made there is its own (kept in it, listed nowhere else) or goes to the library;
  - what closing it does: the tab goes, or it's put away on Home;
  - how the AI's changes come: a preview a card, or one draft of the whole tab, accepted together;
  - its name, icon and tint, and what the AI should know in it.
- **(proposed)** The topics made so far become tabs of a "Topic" type made for them, as they are.
- **Saved tabs and Playgrounds** (the user's choice, 2026-12-29): a tab of any type but the Playground
  is saved: closing it puts it away on Home, kept until it's deleted (**(proposed)** in its menu,
  asking first, naming its cards; never the files, databases and repositories they use). A Playground
  is for playing: put away on Home as it closes, but short lived, a week at most (in place of 30
  days), then gone with its cards. **(proposed)** Home says how long one has left ("Goes in 2 days"),
  and its menu has Save as…, to make it a tab of a type that's saved, as it is.
- **On disk** (built 2026-12-29, src/place.rs; the user's choice: the files moved, not marked): each
  space has resources/ (docs/ and library/ for the files and tables, repos/) and tabs/<key>/ (its
  diagrams' and code cards' docs/ and library/, its threads/, manager.json and .jsonl, topic.json).
  What was there before is put aside whole in before-tabs/, for 30 days, then cleared by
  housekeeping (tidy.rs; the user's choice, 2026-12-31). One shown
  in two tabs went to the newest's (none was); those shown in none, and threads with no tab, to a
  topic of their own, "From before tabs" (tabs/topic-earlier/).
- **Built 2026-12-29** (src/tabs.rs): every tab's record, tabs/<key>/tab.json ({ key, type, name,
  made, used, layout }), kept as it changes, so after a restart every tab is on Home; session.json
  keeps only the cards' count. Types in the space's types/<id>.json ({ id, name, cards }), made in
  Settings › Tab types; the Playground the app's own, with every card; "Topic" made for the topics.
  A tab's card bar offers only its type's cards, its AI is given only those makers, and a card of
  another kind (a file dropped, a link followed) opens in a new Playground. New Tab on Home, and the
  + right-clicked, give a menu of the types; a tab's menu has Save as (its key and everything kept),
  Copy Link and Delete Tab… (asked first). Home says a Playground's days left; deleting any tab put
  away asks first there. A tab's lists (diagrams, code cards, threads, threads on a file) are its
  own. A card let go in another tab asks Copy or Move (the user's choice, 2026-12-29): Copy
  (`card_copy`: a thread's words, a diagram's or code card's drafts, under new ids) leaves it here
  too; Move (`card_move`) takes it and what's its own there; Cancel puts it back; a kind that tab's type can't make
  goes back at once. Links: `openp41ge://tab/<key>[/card/<card>]`, `…/file|table|repo/<id>`, and a
  card link to what's a tab's own going to that tab. A topic deleted keeps the files and tables
  that were its own, listed for every tab now (they were deleted with it before).

## Extensions

- An extension is a kind of card (one card each **(proposed)**). It comes one of two ways (the user's
  choice): **made on this Mac** by a person with their AI, kept on this Mac; or **installed from a
  storefront**.
- **(proposed)** Either way it's the same thing: a manifest (its id, name, icon, version, the
  permissions it asks for, the AI tools it offers, the kind of data it keeps), its card's page (HTML,
  CSS and JavaScript) and its pictures. No native code: what needs the app's Rust (the library and its
  drafts, variations and previews, rendering PDFs, converting Office files, colouring code, threads
  from a long press, links between cards) is a service of the app's that a card's page calls.
- **(proposed)** An extension's AI tools are declared in its manifest and answered by its card's page,
  as a PDF card's page answers the AI's questions about its pages now (`reading.rs`'s `ask_card`).
- **(proposed)** Permissions are enforced, not only shown: a card's page sees its own card's data and
  nothing else, with a strict content security policy and no network, unless its manifest asks and
  the person accepts as they install it (or as a version asks for more).

**Made on this Mac**
- Made through openp41ge, by a person's AI; not edited by hand in openp41ge, though the person can do
  whatever they like with its files (the user's choice). **(proposed)** Its files are in a folder of
  the space the person can open in the Finder; a change made to them outside is a new version, as a
  change the AI makes is, so either can be gone back from.
- **(proposed)** The AI's changes are drafts, tried in a card of the draft, against sample data rather
  than the person's own, then accepted or discarded, as everything the AI writes.
- No publishing through openp41ge in the first version (the user's choice).

**Made on this Mac, built 2026-12-29** (`src/maker.rs`, `maker/`)
- The maker is an extension of the app's own (built into the program, installed from "app", never
  removed or listed as installed): its cards, kind `extension`, are extensions being made, each a
  document of the library whose data is its files by path, so its drafts, previews, accept and
  discard are every document's. Its AI tools, `new_extension`, `read_extension` and
  `change_extension`, are checked as it'd be installed, and more: an id `local.…` kept as it was, its
  card's page and tools.js among its files, a kind no other extension has.
- Its card tries a draft on the left: its files written out and served at `p-try-<draft>` as a store
  page is (sandboxed, no IPC, no network), its `/_app/1/card.js` answering from its `sample.json`
  only (`ui/extension-sample.js`); the maker's card alone may frame one. Its files on the right, a
  preview's marked against the draft it was written from.
- Made, it's installed at once; a draft accepted is installed, from "Made on this Mac" (the store's,
  with Make an Extension…: a tab with an empty extension card and a thread). Each version accepted is
  written to its folder, `spaces/local/extensions/<id>/` (Show in Finder); what's changed there since
  is the next draft's preview, "Changed in its folder", as the card's looked at again (not while
  another's waiting).
- Not yet: its tools tried against the sample before it's accepted; an extension made in one tab is
  that tab's own document, listed only there.

## Storefronts

- A **storefront** is a git repository holding any number of extensions (the user's choice: "a single
  repo to be home to multiple cards"). A person registers one, by **any git address** (the user's
  choice), then installs the extensions they want from it.
- **Free**: nothing is bought or sold (the user's choice). A company that wants its cards kept to
  itself keeps its storefront's repository private **(proposed:** reached with the person's own git
  sign-in, as any private repository is; the app never asks for or keeps a password**)**.
- **The openp41ge storefront** is registered by default, and its home is a new repository,
  **openp41ge/storefront**, of the cards openp41ge has now, and the contract card when it's made (the
  user's choice).
- **(proposed)** At its root a catalogue (storefront.json): its name, who publishes it, its extensions,
  each in a folder of its own. A version is a tag, so an extension installed is pinned to a commit,
  and only updated when the person says so.

## The Storefront tab

- A page of the app's own, as Settings is (the user's choice: "a built in storefront tab type").
  "Really a store front" (the user's words): a storefront opened, its extensions to install.
- **(proposed)** The storefronts registered, and one to add; in one, its extensions as tiles (name,
  icon, what it is, pictures, who made it, its version and the permissions it asks for), each with
  Install, or Update and Remove; and everything installed, from every storefront and made here, with
  any updates waiting.
- **First run**: a person chooses what to install (the user's choice), with a short onboarding that
  explains storefronts and installing cards.

## Storefronts built, 2026-12-29

- `src/storefront.rs`: a storefront registered by its git address (checked as a repository's is,
  repo.rs: https, ssh, or a folder on this Mac; cloned with the person's own git sign-in, never one the
  app asks for), kept as a bare clone and its tree at its newest commit (`storefronts/<id>/`), its
  storefront.json naming it. The built-in openp41ge storefront is `extensions/`, written out as its
  tree as the app starts, until openp41ge/storefront is made (the user's yes first).
- The store's tab (store.html) shows the storefronts, one at a time, the tab named as the one shown
  names itself; Add Storefront… by address; Check for Updates (a fetch) and Remove Storefront… (asked
  first; what was installed from it stays, with no updates).
- An extension's store page is served from the storefront's tree before it's installed (a preview
  address, `p-…`, sandboxed as a banner is, no network). Install, Update to a newer version, Remove…
  (asked first; its cards and what they show stay, to open again once it's installed again; one of
  the built-in storefront's stays removed).
- What can't be installed says why, before Install: its id, version or kind not plain; a kind that's
  the app's or another extension's; an AI tool not named a verb and `_<kind>` (so no two extensions'
  tools, or the app's, share a name); one already installed from another storefront. Only plain files
  are installed (no links), 400 at most, 25 MB.
- The app goes by what's installed, never naming the diagram: the library's kinds and files, the
  manager's cards and empty cards, threads' card letters and words (the manifest's `data.letter`,
  `called`, `plural`), tab types (a type made before an extension's installed doesn't offer its cards
  until they're switched on in Settings, as for any type), copying and moving between tabs, the
  menus' new cards, the agent's empty cards, the window's cards, lists, glyphs and card bar, the lists
  page.
- Checked with a test storefront (a git repository in the scratchpad): registered, named; Sticky 1.0.0
  installed, its tools run and offered to the AI; 1.1.0 found and updated, the old version gone; two
  bad ones refused with their reasons; a sticky note made the AI's way and opened in a Playground, in
  its own sandboxed card. The diagram as before.
- openp41ge/storefront made (the user's yes, 2026-12-29), public, with the diagram and storefront.json,
  which gives its address. The app's copy (`extensions/`) is the built-in storefront's tree until
  it's first fetched (Check for Updates), so a new install works with no network; its extensions are
  installed from the copy only the first time, and newer ones offered, never installed unasked. (A
  development build always shows the copy.)
- The store's Installed: everything installed, from every storefront, each with its storefront's
  name and any update waiting (as its storefront offers it now, or as installed if that storefront's
  gone). The app's menu is made again as an extension's installed or removed, its New … Card with it.
- `@openp41ge/create-storefront` (npm, 0.1.0, in openp41ge/storefront's packages/): makes a
  storefront with an example extension, and checks one as the app will; its test/cases.json, an
  example of each rule, is run by the app's `cargo test` too.
- The first run (the user's choice: a person chooses what to install): with no extensions.json yet,
  nothing's installed, but a built-in extension whose kind of card was kept before there were
  extensions (so a diagram kept goes on working); the store's opened, with a welcome explaining cards,
  storefronts and installing, until Done (`welcome` in extensions.json). A built-in extension new
  since is offered in the store, never installed unasked.

## Tabs keep their cards; resources are shared

The user's choice, 2026-12-29: each tab's cards are its own, and what they're made from can be
shared by every tab.

- **Resources, shared by every tab:** repositories, files and databases. A file's drafts are the file,
  so they're shared too: a draft accepted in one tab is the file's newest in every tab (the user's
  choice). A table is a relational database, a resource, as any number of cards can show; a
  document database is something else, not a table (the user's words).
- **Cards, a tab's own:** a card, and what belongs to it, is in one tab only: where it is, how it's
  shown, the threads and suggestions on it, a code card's explanation, a diagram **(proposed:** a
  diagram as a card's own, not a resource**)**.
- **Dragging a card to another tab copies it**, after asking (the user's choice: "a copy confirmation
  modal"): the copy has its own copy of the card's own data, and the same resources. Nothing is
  moved. **(proposed)** The question names the tab, and says the card stays where it was.
- **Links**, two kinds (the user's choice: links that can't come from outside would make a protocol
  pointless):
  - **Internal links**, in what a card says, to another card in the same tab, found in whatever tab
    they're shown in. **(proposed)** When cards are copied together, their links to each other are
    to the copies.
  - **Ingress links**, from outside the app (another app, a message, the web), which say where they
    go. **(proposed)** `openp41ge://tab/<tab>` opens a tab, `openp41ge://tab/<tab>/card/<card>` a card in
    it, and a resource's (`openp41ge://file/<id>`, `…/table/<id>`, `…/repo/<id>`) opens it in a new
    Playground, as a link from outside always opened a new tab. Links already made
    (`openp41ge://card/<draft>`) keep working, as a file's.
  - **(proposed)** Links in a shared file (a Markdown document's) are to resources, not to cards, as
    a file is seen in many tabs.
- **What's kept now is moved over** (the user's choice: "make all necessary migrations"): each
  document becomes a file, each table a database, and each tab that shows one gets a card of its own.

## What already exists

- **(proposed)** A person's files, databases and repositories are theirs whether or not the extension
  that shows them is installed, and their cards open in it once it is. After the update that moves
  the cards out, the app offers to install the ones the person has something kept for.

## Order **(proposed)**

1. Tab types, the Topic tabs made one; cards a tab's own, resources shared, and what's kept moved
   over; dragging a card to another tab copying it; internal and ingress links.
2. The extension's manifest, its sandbox and the app's services, proved by moving the diagram card
   (its own file format, small AI tools) to openp41ge/storefront. Written out in
   `2026-12-29-extension-format.md`.
3. Storefronts: registering one, the Storefront tab, installing, updating and removing, and the first
   run's onboarding.
4. Extensions made on this Mac by the person's AI.
5. The contract card, as an extension in openp41ge/storefront, in a Schema tab a person defines
   (`2026-12-29-contracts.md`; openp41ge/contract-suite goes ahead beside all this).
6. The other cards moved, one at a time, the PDF card last.

## Still open

- Whether an extension can hold more than one kind of card.
- How links and threads reach across extensions (a table linking to a diagram's item).
- Updates: offered one at a time, or a storefront's together.

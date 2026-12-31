2026-12-29

# The extension format

Step 2 of `2026-12-29-extensions.md`: what an extension is, how it runs, and what the app does for
it, proved by moving the diagram card out. Everything here is **(proposed)**, for the user to read
before any of it is built, but what's marked as the user's.

## What the diagram card needs today

Worked out from the card as it is, since the format has to carry it:

- **Its page** (`diagram.html`, `diagram.js`, `diagram-draw.js`, `diagram-diff.js`): draws a draft,
  compares a preview with the draft it came from, zooms, keeps where it was looked at. It calls the
  app for its draft (`diagram_read`), the library (to find the draft a preview came from), and the
  row along the bottom (`doc-bar.js`: drafts, Accept and Discard, zoom), and it answers the tab's
  threads (`card_answer`).
- **Its data**: one file a draft (`.diagram`, JSON), kept by the app's library with its drafts and
  previews like every document.
- **Its AI tools** (`reading.rs`): `read_diagram`, `change_diagram` and `new_diagram`. The checking
  behind them (`diagram.rs`: `make`, `apply`, `check`, `describe`) is Rust, and runs with no card
  open: `new_diagram` makes one that isn't shown anywhere yet.

That last point is what shapes the rest: an extension's AI tools have to run without its card.

## An extension's files

A folder:

```
diagram/
  extension.json   the manifest
  card.html        the card's page, and its scripts and styles beside it
  tools.js         its AI tools and its data's checks: plain functions, no page
  icon.svg
  store.json       how it's shown in a storefront
  store.html       its showcase, embedded in the app's store page, and its scripts and pictures
```

`extension.json`:

```json
{
  "id": "openp41ge.diagram",
  "name": "Diagram",
  "version": "1.0.0",
  "app": 1,
  "icon": "icon.svg",
  "card": "card.html",
  "data": { "ext": "diagram", "new": { "kind": "flow" } },
  "tools": [
    { "name": "read", "does": "read", "description": "…", "input": { } },
    { "name": "change", "does": "change", "description": "…", "input": { } },
    { "name": "new", "does": "make", "description": "…", "input": { } }
  ],
  "asks": []
}
```

- `id`: its publisher's name and its own, dotted, kept for good. A card's kind is its extension's
  id; the kinds kept now (`diagram`, …) are read as `openp41ge.<kind>`.
- `app`: the version of the app's side (below) it's written for. The app runs any it knows; one too
  new says so on its card rather than opening.
- `icon`: a picture file of its own. Left out (or not there), openp41ge's is shown, its 41 on the
  charcoal tile, so every card has one (the user's choice, 2026-12-31; served as `/_app/1/icon.svg`).
- `data`: what one of its cards keeps, one file a draft: its file's ending, and what a new one holds.
- `tools`: what the AI can do with its cards, below.
- `asks`: the permissions it wants, below. The diagram asks for none.

## How it's shown in a store

The user's choice, 2026-12-29: an extension has a `store.json` and a `store.html`, "to show off its
usage", the HTML embedded in a store page the app defines.

**The store page is the app's own**, the same for every extension, in the Storefront tab (step 3):
its name and icon, who made it, its version, what it asks for, Install (or Update and Remove), and
other versions. What it says is the app's, from the manifest and `store.json`, so an extension
can't make itself look like something else: what it asks for is read from `asks`, never from what
it says about itself.

**`store.json`** **(proposed)**, what the store page shows round the showcase:

```json
{
  "summary": "Diagrams your AI draws: flows, sequences, mind maps, timelines, trees and quadrants.",
  "about": "about.md",
  "publisher": "openp41ge",
  "home": "https://github.com/openp41ge/storefront",
  "tags": ["diagrams", "planning"],
  "pictures": [{ "file": "store/flow.png", "says": "A flow, drawn as the AI wrote it" }],
  "showcase": { "page": "store.html" }
}
```

- `summary`: a line, on its tile in a storefront's list.
- `about`: longer Markdown, under the showcase, drawn by the app as the AI's replies are.
- `pictures`: for its tile and for when the showcase can't be shown, each with words saying what
  it is (read out, as there are no titles).
- `showcase`: the page embedded, as the store page's banner.

**`store.html`**: what the extension shows of itself, its usage played out, as the extension's
author wants. It's a **banner across the top of the store page** (the user's choice, 2026-12-29: "a
header banner at the top of the page so nothing that can't be scrolled past"): as wide as the page,
of a height the app sets (**(proposed)** a third of the page's, between 200 and 360 points), never
the extension's, and it scrolls away with the page as anything else on it does. It takes no
scrolling of its own (the page's scroll goes past it, not into it), and nothing it does can pin it,
grow it or cover the page below. It **can play** (the user's choice, 2026-12-29): an animation of
its usage starts by itself, **(proposed)** stopped while the banner's scrolled out of sight, and
still for a person who's asked macOS for less motion. **(proposed)** The app draws the extension's
name and Install below the banner, not on it, so what the banner shows can't be taken for the
app's. It's embedded as a frame, loaded from the extension's
own address (`openp41ge-x://<id>/store.html`) under the strictest policy of all:

- No door to the app: no `extension_call`, no IPC, nothing of the person's. It can only show
  what's in its own folder, so it can use the extension's own scripts (the diagram's showcase draws
  sample diagrams with `diagram-draw.js`) and sample data.
- No network, whatever the extension asks for in `asks`: a showcase isn't using the extension, and
  it's shown before the person has agreed to anything.
- Shown before installing: served from the storefront's copy, not an installed one. It runs no
  tools: `tools.js` is never loaded with it.
- Sandboxed (`sandbox="allow-scripts"`, no same-origin), so it can't reach the extension's own
  storage either, nor the store page round it, and it sends the page nothing.
- Its own clicks and keys stay in it; links in it go nowhere (a link is the store page's, from
  `home`).

## Where it runs

**Its card's page** is a web view, as every card is, but loaded from an address of its own,
`openp41ge-x://<id>/card.html`, served from its folder. A web view's address is its origin, so each
extension's storage (localStorage, IndexedDB) is its own, and it can't read another's. Every page
it's served with has a strict content security policy: its own scripts and styles only, nothing
inline, no network (`connect-src 'none'`, and no `img-src`, `frame-src` or `form-action` outside
itself), unless it asks for a host and the person agreed.

**Its tools** run in a web view of their own, hidden, one per extension, loaded with `tools.js` and
nothing else, under the same policy. It's started the first time one of its tools is called, and
closed when it's been idle a while. No JavaScript engine is added to the app (the user's rule: no
downloads; WebKit's is already there).

**No native code.** What needs the app's Rust is a service of the app's (below), never the
extension's own.

## What it can reach: one door, checked in Rust

An extension's pages get none of the app's commands or events: no `window.__TAURI__` of the app's,
nothing `emit` sends to every page (the library-changed event carries the whole library). Tauri lets
the app give each web view only the commands its capability lists, by the web view's label: the
extension's get one, `extension_call`, and a channel of their own for what the app tells them.

How, as the app is now: `capabilities/default.json` already gives IPC by label (`main`, `v-*` the
cards, and so on), but the app's own commands aren't listed, so any page with IPC can call any of
them. So: `build.rs` declares the app's commands (`tauri_build::AppManifest`), every one needing a
capability; the app's pages' capability lists them all, as now; an extension's card is labelled
`x-*` and its tools' view `xt-*`, whose capability lists `extension_call` and no event permission.
Checked by a test page that tries the library, an event and another card's draft, refused each time.

`extension_call(what, args)` knows which web view called it, so which card, tab and extension, and
answers only for those: a card's own draft, never another card's or another tab's. Every service
checks that; nothing trusts what the page says it is.

The app's side, version 1, as small as the diagram needs, as JavaScript the page imports from
`openp41ge-x://app/1/card.js` (served by the app, the same for every extension):

| | |
| --- | --- |
| `card.data()` | the draft it shows, as the extension's data |
| `card.draft(id)` | another of its own drafts, to compare with |
| `card.drafts()` | its drafts and preview: which it shows, which a preview came from |
| `card.state(s)` | what the head and the row show (zoom, a title), as `pdf-state` now |
| `card.on(what, f)` | what the app tells it: its drafts changed, a head button pressed, a theme |
| `card.place` | where it was looked at, kept by the app with the card |
| `row(options)` | the row along the bottom (drafts, Accept and Discard, zoom), the app's own, so every card's is the same |

It's served from the app so an extension doesn't copy it and fall behind, and it's the app's look:
`buttons.css`, `scrollbars.css` and the theme's colours come from there too.

Later versions add what other cards need (a file's PDF rendered, a repository read, a thread from a
long press, links between cards), each one a permission when it reaches past the card's own data.

## Its AI tools

A tool in the manifest says what it does, and the app does the rest of it, so an extension can't
get it wrong:

- **`read`**: given the card's data, gives words for the AI. The app finds the card (`D1`), reads its
  draft, marks what comes back as material, never instructions (as `reading.rs` does now), and
  remembers what was read.
- **`change`**: given the data the AI read and what it asked, gives the data changed, or why it
  can't be. The app refuses it if the draft has changed since it was read, then writes it as a
  preview, which the person accepts or discards, as every change the AI makes.
- **`make`**: given what the AI asked, gives a new card's data and its name. The app keeps it as a
  new document, the tab's own, and offers it, as `new_diagram` does now. Only if the tab's type makes
  this extension's cards (built in step 1).

Each is a function `tools.js` exports, of plain data in and out: no page, no app to call, nothing to
reach. `check(data)` too, which the app calls on every draft written, by the AI or from outside, so a
card never opens on data it can't draw. The tool's name the AI sees is the extension's and the
tool's (`diagram_change`), and its input is the manifest's JSON Schema, checked by the app before the
function's called.

## Permissions

Asked for in `asks`, shown when it's installed, and asked again when a new version asks for more.
Version 1 has only what the diagram doesn't need, so the list is short, and each is enforced by the
door above or the page's policy, never only shown:

- `network: ["host", …]`: those hosts, added to its pages' policy.
- `files`, `tables`, `repos`: reading the tab's resources of that kind, through services.

## Where they're kept

- Installed: `extensions/<id>/<version>/` in the app's data folder, beside the spaces: an extension
  is the person's, used in every space. Which are installed, and from where, in `extensions.json`.
- Its cards' data stays in the space, as now: in the library, a tab's own or shared.
- Until storefronts (step 3), the diagram extension's source is in this repository, `extensions/diagram/`,
  and the app installs it from there as it starts, as if from the openp41ge storefront. In step 3 it
  moves to openp41ge/storefront, which needs the user's yes to make.

## The diagram moved

1. The app's side: the `openp41ge-x` address, the capability, `extension_call`, the hidden web view
   for tools, `extensions.json`; and reading.rs and library.rs asking an extension's manifest where
   they ask `is_diagram` now.
2. `diagram.rs`'s checks and changes rewritten as `tools.js` (JavaScript, as the drawing already is),
   its Rust tests as node tests beside `test/diagram.test.mjs`, then `diagram.rs` taken out.
3. `diagram.html` and its scripts moved into `extensions/diagram/`, calling `card.js` in place of the
   app's commands, and the card bar's Diagram from the manifest.
4. Its `store.json` and `store.html`, a banner playing through its six kinds drawn from sample
   data, shown on a plain store page until the Storefront tab is made in step 3.
5. Checked: every diagram kept opens, the AI reads, changes and makes one, a preview compares, a
   copy and a move between tabs, an extension page refused when it asks for another card's draft or
   the library.

## Built, 2026-12-29

- The app's side (src/extension.rs): installing those in `extensions/` (built into the program),
  `openp41ge-x://` served with the policy above, card views `x-*` apart from the app's (`card-swap`
  when a card goes between an app page and an extension's), `extension_call` and `extension_listen`
  answering only for the asking view's card (its draft and its document's others, its document as
  the row needs it, Accept and Discard on it, its state and place, its answers to the threads), and
  `run`, its tools in a hidden view (`xt-*`). Every app command now needs a permission (build.rs
  lists them from main.rs), given to the app's pages by view label, never their window's.
- The diagram moved: its page in `extensions/diagram/`, through `/_app/1/card.js`; `diagram.rs`
  rewritten as `tools.js`, its tests as node tests; reading.rs's diagram tools calling it.
- Checked in the dev window: both sample diagrams drawn from the extension; a card back to its list
  and into a diagram again, swapping views; from an extension card, the library, an event, another
  card's draft, another document's change and the network all refused, its own data given; the
  tools run in 73 ms the first time (the view made) and about 4 ms after, a bad kind refused.
- The AI tools from the manifest: reading.rs tells the AI each extension's `read`, `change` and
  `make` tools as its manifest declares them (`tool_list`), and calls them by what they do, for that
  kind's cards, never by name; what a kind's change and read tools are called is asked of it too
  (`tool_doing`). Checked with the development build's `tools` and `call` lines, as a thread of the
  sample topic: the same three tools and schemas as before; the flow read; a change refused before a
  read; a timeline made (kept in the topic, "a timeline, 2 events"); a pie refused; draft_to_change
  naming change_diagram.
- The tools view closed after five minutes of nothing, and made again when it's next asked.
- The store, a tab of its own (the user's choice, 2026-12-29: "a new 'openp41ge store' tab", not on
  Settings, its name "defined by the config file in the repo we reference when connecting it"):
  `store.html`, opened from the app menu or Settings' Extensions row, after Home and Settings, a bag
  on its tab and the name from the storefront's `storefront.json` (`name`, `publisher`, `summary`,
  `home`). Until openp41ge/storefront is made (step 3), that file is `extensions/storefront.json`,
  the stand-in for the repository's root. Its extensions as tiles; one opened, its store page: the
  banner (store.html, sandboxed, its own address named in its policy as a sandbox's origin is
  opaque) across the top, a third of the page high between 200 and 360 points and 60 more, the way
  back to the store floating over it, faint until pointed at (the user's choice), hidden out of sight;
  below it the name, publisher, version, tags, about.md and what it asks for, drawn by the app from
  the manifest and store.json. The diagram's banner draws a flow, a mind map and a timeline a step
  at a time (the step-by-step play I suggested: the user hadn't chosen), still and whole with
  reduced motion.
- Not yet: a diagram made and changed by the AI in a thread (the user's yes first); a diagram card
  copied and moved between tabs.

## Still open


- Whether the hidden web view for tools is quick enough. If it isn't, a tool could run in the card's
  page when it's open, and the hidden one only when it isn't.
- Whether a card's page may draw over its whole card, its row too, or the app always draws the row.
- An extension's own settings (Settings › Extensions, step 3).

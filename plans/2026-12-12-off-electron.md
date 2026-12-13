2026-12-12

# openp41ge without Electron

openp41ge moves off Electron onto the browser built in October (openp41ge/browser: our own browser
on Chromium's `//content`, with columns of tabs and its UI as openp41ge:// pages). Its windows get a
real web browser and tabs side by side, and a tab can be much more than a web page: an app's page
(a SmartDoc document, a SmartPlan board), openp41ge's own pages (Home, the chat), or a tab app a
user made themselves. Electron goes from every app.

The user's decisions (2026-12-12):

- It's **openp41ge**, with the new 41 logo. "explorer" is retired entirely.
- The browser's code comes **into this repo**, its tests too. Everything is public.
- The **family's newer tab bar** is the design, with the old browser's **columns** (never top and
  bottom splits).
- **One row**: each column's tabs sit in the top row, cut where the columns are. The first column
  makes room for the traffic lights (to be tried and judged).
- **A Home tab in every column.**
- **A thin empty strip across the window's top**, so the window can be dragged from anywhere along
  it without catching a tab.
- **The chat stays a separate window**, in the browser too.
- **No Electron**: apps should be simple and easy to build, and users will make their own tab apps.
  Electron in each would cost every user's Mac too much.

## Why Electron goes

- **Size.** Each app is a whole Electron: 274 MB installed (SmartPlan), nearly all of it Chromium
  and Node. The five apps on this Mac come to about 1.4 GB, the same engine copied five times, and
  every app a user makes would add another copy.
- **Memory.** Each app runs its own Electron main process, even with no window (they're backends
  now, their pages shown by openp41ge).
- **It can't do what openp41ge needs.** A real browser tab, pages side by side, a page laid over
  another: the fork already does these, on Chromium itself.
- **Building an app shouldn't mean building a desktop app.** A tab app should be a folder of web
  files and, if it needs one, a small program. No packaging, signing, notarising or updater of its
  own.

## What an app uses Electron for today

Counted across every app's main process and `@openp41ge/ui/main` (36 files):

| Electron | What for | Without Electron |
|---|---|---|
| `app` | lifecycle, paths, Dock icon, single instance | the runtime gives the app its data folder and its life; openp41ge owns the Dock |
| `BrowserWindow`, `WebContentsView` | windows of tabs (now openp41ge's), sheets, tooltips, drag pictures | openp41ge's windows and its own floating windows (the fork already has them) |
| `BrowserWindow` hidden | SmartDoc's HTML → PDF (`printToPDF`), SmartAd's frames (`capturePage`), SmartDoc's page pictures | a **host service**: openp41ge draws a page off screen and returns a PDF or pictures |
| `ipcMain` | the page's calls | already HTTP: the guest server's `tabs/<id>/call` and events stream |
| `Menu` | menu bar items, right-click menus | already data (`menu-wire.js`, `popupMenu`): openp41ge shows them |
| `dialog` | message boxes, open and save panels | host services (already routed through `messageBox`, `openDialog`, `saveDialog`) |
| `clipboard`, `shell` | copy text, open links and folders | host services |
| `nativeTheme`, `nativeImage` | appearance, icons | the page's own `prefers-color-scheme`; icons are files |
| `safeStorage` | SmartSpec's secrets in the Keychain | a host service: openp41ge keeps them in the Keychain, per app |
| `protocol`, `net` | SmartStudio's `studio-media://` | already served over HTTP in byte ranges (`media/take/…`) |
| `electron-updater` | each app's updates | openp41ge updates apps (they're folders, not .apps) |
| `ELECTRON_RUN_AS_NODE` | SmartSpec's runner, SmartDoc's PDF reader thread | the bundled Node |

Most of the work toward this was already done for the move to openp41ge's windows (2026-11-26):
pages talk to their app only through its API, served over HTTP, and the desktop-only things already
go through a few calls the window's host answers.

## The shape

```
openp41ge.app  (the fork: Chromium's //content and our C++ browser)
├── windows: columns of tabs, the chat windows, menus, sheets, drags      (C++ + openp41ge:// pages)
├── host services: menus, questions, pickers, drops, clipboard, Keychain,
│   PDF and pictures drawn off screen, open in browser                    (C++)
├── Node (one copy, bundled)
│   ├── openp41ge's own backend: the hub, the chat's AIs, its MCP tools,
│   │   the chat history, family updates                                   (today's Electron main, in Node)
│   └── each app's backend, a process of its own: SmartDoc, SmartPlan, …
│       its API (the guest server), its MCP server, its data
└── apps/<id>/ in openp41ge's data: each app's files, updated by openp41ge
```

### A tab app

A folder:

```
my-app/
├── openp41ge.json     id, name, icon, version, its tab kinds, files it takes, what it may use
├── ui/                its pages: HTML, CSS, JS (built however it likes)
└── server.js          optional: its backend, run by openp41ge's Node
```

- **Front end only** is enough for many apps: openp41ge gives every page `openp41ge.*` (storage
  in the app's own folder, files the user picks or drops, menus, questions, and the AI: the chat's
  steps and shortcuts).
- **With a backend**, `server.js` exports its API (calls and events, as `main/api.js` does today)
  and, if it wants AIs to work in it, its MCP tools. openp41ge starts it in its own process, gives
  it its data folder and a port, and shows its pages; the page gets `window.<app>` from a small
  client script, the HTTP half of today's preload.
- **What it may use is declared** (`openp41ge.json`'s permissions: files, the network, the
  Keychain, running programs) and shown when it's installed, as the browser's extensions are.
- **Installed from a folder** while making it (as an unpacked extension), **from GitHub** to share
  it (the browser already installs extensions from GitHub), and the family's apps the same way.

### The family's apps as tab apps

Each app becomes exactly that: `packages/app/src/main` → `server.js` (its handlers, store, MCP
server), `src/renderer` → `ui/`. Its CLI keeps working: `mcp` asks openp41ge to start the app
instead of opening an .app.

What changes for the user: one app to install, openp41ge. SmartDoc, SmartPlan and the rest are in
it, not in /Applications, and don't have Dock icons of their own (they haven't shown one while
openp41ge runs since November). Their data moves from `~/Library/Application Support/SmartPlan` to
openp41ge's, once.

## Steps

Each step leaves something that works.

1. **The browser comes in.** `browser/` here (its C++, mojom, renderer, patches, scripts), its tests
   in `browser/test/`, its plans in `plans/`. Renamed openp41ge throughout (bundle, strings, the
   `openp41ge://` pages stay), the 41 icon. Builds on this Mac with `scripts/sync` and
   `scripts/build`, as now.
2. **Building releases.** GitHub's hosted Mac runners can't build Chromium (a full build is about 3
   hours on an M5 with 45 GB of disk; theirs have 3 cores and 14 GB). Choose: a self-hosted runner
   (this Mac or another), GitHub's larger runners (paid), or builds made here and uploaded. The
   browser's workflows still build CEF and need redoing whichever is chosen.
3. **The window.** One row: each column's tabs in the top row, the traffic lights in the first
   column, a Home tab in every column, the thin strip across the top to drag the window by,
   back and forward per column. The family's tab bar and top bar styles (`top-bar.css`,
   `tab-strip.js`) on the browser's columns, splitters and tab drags.
4. **App tabs.** The client script giving a page `window.<app>` over HTTP (the web client the
   architecture planned); openp41ge's Home and the family's homes as modules, as now; the host
   services above in C++, answering what `guest-ui` asks today. The apps still run on Electron,
   without windows, at this step.
5. **openp41ge's own backend on Node.** The hub, the chat's AIs (Claude Code and Codex), its MCP
   tools and the history move from the Electron main process into Node, started by the browser;
   the chat windows are browser windows of the chat's pages. The Electron openp41ge is retired.
6. **Apps on Node.** One app first (SmartPlan: no hidden windows, no Keychain), then the rest,
   each `electron` import replaced by the table above; SmartDoc's PDF and pictures and SmartAd's
   frames through the host's off-screen drawing; SmartSpec's secrets through the host's Keychain.
   Each app's data moved across on first run.
7. **Tab apps for everyone.** `openp41ge.json`, permissions shown on install, installing from a
   folder and from GitHub, `npm create openp41ge-app`, its docs.
8. **One release.** openp41ge.app alone, updated by Sparkle as the browser was; the apps updated by
   openp41ge. The per-app installers, `.app`s, electron-builder and electron-updater go.

## To settle

- **Where builds happen** (step 2).
- **Node's version and size**: bundled once (about 100 MB), or a smaller runtime. Node is what the
  apps' backends and the AIs' tools are written for today.
- **What a user's app may do** by default, and how its permissions are asked for.
- **Keeping each app separate**: a process each (as now), and the host services check which app is
  asking.
- **Apps outside openp41ge**: with no .app of their own, Spotlight and Launchpad won't find
  SmartDoc. Whether openp41ge should offer shortcuts for them.
- **The canvas, element views and the browser's other October work**: kept as they are, and
  restyled when their turn comes.

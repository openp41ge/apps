# openp41ge storefront

The extensions openp41ge offers: each a kind of card, in a folder of its own, and `storefront.json`
at the root, which names the storefront (its name is the store tab's).

openp41ge registers this storefront by default. Anyone can make a storefront of their own: a git
repository laid out as this one is, which people add by its address in openp41ge's store.

An extension's folder holds its manifest (`extension.json`), its card's page, its AI tools
(`tools.js`), its icon, and its store page (`store.json`, `store.html`). The format is written out in
openp41ge/apps, `plans/2026-12-29-extension-format.md`.

- `diagram/`: diagrams your AI draws: flows, sequences, mind maps, timelines, trees and quadrants.

## Your own storefront

    npm create @openp41ge/storefront my-cards

makes one, with an example extension to start from; `npx @openp41ge/create-storefront check` checks
it as openp41ge will before installing anything from it. The package is `packages/create-storefront/`
(folders with no `extension.json` aren't extensions). Its `test/cases.json` holds an example of every
rule, which openp41ge's own tests run too.

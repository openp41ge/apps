# @openp41ge/create-storefront

Make your own [openp41ge](https://openp41ge.dev) storefront: a git repository of extensions, each a
kind of card, which people add in openp41ge's store by its address.

    npm create @openp41ge/storefront my-cards

It makes `my-cards/`, a git repository with `storefront.json` (its name is the store tab's, when
it's shown), an example extension (`quote/`) to start from, and a README saying what's in an
extension.

Check it as openp41ge will before it installs anything from it, before you push:

    npx @openp41ge/create-storefront check my-cards

It says what openp41ge would refuse, and why: an id, version or kind that isn't plain, a kind
that's openp41ge's own or another extension's here, AI tools not named for their kind, links,
too many files or too big.

The extension format is written out in openp41ge/apps, `plans/2026-12-29-extension-format.md`.

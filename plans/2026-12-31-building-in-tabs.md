# Building a new kind of card in a tab (31 December 2026)

The user's direction, 31 December 2026: "allow a user to build a new card type in the tab only (to
start). They can move the best builds to the 'made on this mac' … which puts it in a shared place where
it can be used by all tabs its assigned to. In the future users can run their own storefront." Their
answers: changes take effect "straight away, only use drafts with shared ones"; while it's built, "the
card itself" shows it; once shared, it's offered in the "tab types it's added to". And (later that
day): "if a card is not allowed then reject it. The only way to add a card type to a tab is to select
it in the settings": so a kind is built only in a Playground, which takes any kind, and moving it adds
it to no type of tab.

## In a tab

- The person asks their AI, in a thread of a Playground tab (a typed tab isn't offered the tool, and
  refuses it), for a kind of card. `new_extension` (reading.rs) writes its
  files to the tab's `extensions/<id>/`, keeps version 1 in `extension-versions/<id>/1/`, and opens a
  card of it, showing its `sample.json`, in the tab. Only that tab offers it, whatever its type.
- `change_extension` writes files straight away, as a new version; its cards reload. So do edits made
  in its folder by anything else (maker.rs's `watch`, every 700 ms).
- Its cards report what goes wrong (extension.rs's `WATCH`: errors, failed loads, the policy's
  refusals, `console.error`, a card showing nothing), and the AI is told how they went after each make
  or change (`how_it_went`), so it fixes them in the same thread. `try_extension` loads them again.
- `restore_extension`, or Go Back to This in the Extensions tab, puts back a version as a new one.

## Made on this Mac

- Its card's ⋯ menu: Move to Made on this Mac…, asked first. Installed from "local", its files moved to
  `spaces/local/extensions/<id>/`; offered in every Playground, and in a type of tab once it's chosen
  for it in Settings › Tab types.
- From then on, the same tools write its maker document's next draft (maker.rs's `change_shared`),
  opened in the tab in the maker's card, tried against its sample, accepted (installed, its cards
  reloading everywhere) or discarded.

## The Extensions tab

Those being built are listed after the installed ones, "Being built in ‹tab›": choosing one shows its
versions, Open Tab, Move to Made on this Mac… and Remove… (asked first; its files and versions
deleted, its cards in the tab closed, their data kept).

## Every card has an icon

An extension's `icon`, or, with none, openp41ge's (`ui/extension-icon.svg`, served as
`/_app/1/icon.svg`), shown in card heads' breadcrumbs, the card bar, Home and the Extensions tab.

## Next

- A storefront of the person's own, listing what they've made (the user's "in the future").

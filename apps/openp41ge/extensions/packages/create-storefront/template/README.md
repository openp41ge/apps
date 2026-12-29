# {{name}}

An openp41ge storefront: each folder with an `extension.json` is an extension, a kind of card people
can install in openp41ge. People add this storefront in openp41ge's store by its git address.

- `quote/`: an example to start from, a card showing a quote, which your AI makes and changes.

Before you push, check it as openp41ge will before installing anything from it:

    npx @openp41ge/create-storefront check

## An extension

- `extension.json`: its id (unique, such as `you.name`), name, version, `app: 1`, its card's page,
  its icon, `data` (its `kind` of card, the file ending its data is kept as, the `letter` threads
  call its cards by, such as Q1, and what one is `called`), its AI tools and what it `asks` for.
- `card.html` and its scripts: the card, in a sandbox of its own. It reaches openp41ge only through
  `/_app/1/card.js`: `card.data()` is the draft it shows; `card.on('library-changed', …)` hears when
  it changes.
- `tools.js`: its AI tools' functions, each named by a tool's `run`, given its data and what the AI
  asked, giving back data (a `change` tool gives `{ data }`). Also `words` and `size`, which say its
  data in words. They run in a sandbox too, with no network.
- Each AI tool is named a verb and `_<kind>` (`read_quote`, `change_quote`, `new_quote`), and says
  whether it `read`s, `change`s or `make`s a card.
- `store.json` and `about.md`: what its page in the store says; `store.html`, a banner across the top
  of it, which can play.

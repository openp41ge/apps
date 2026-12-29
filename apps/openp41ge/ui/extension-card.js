// The app's side of an extension's card page, version 1 (plans/2026-12-29-extension-format.md),
// served under every extension's own address as /_app/1/card.js. An extension's page has one door
// to the app, extension_call, and one channel it hears the app on (src/extension.rs): this is them
// made plain, for its own card only, and the row along the bottom every document card has, the
// app's own (doc-bar.js), so every card's is the same.
import { createDocBar, useApp } from './doc-bar.js';

const { invoke, Channel } = window.__TAURI__.core;
const call = (what, args = null) => invoke('extension_call', { what, args });

const heard = new Map();
const channel = new Channel();
channel.onmessage = ({ what, payload }) => { for (const f of heard.get(what) ?? []) f(payload); };
const listening = invoke('extension_listen', { channel });

export const card = {
  /** The draft it shows, or another of its document's (to compare with), as its data. */
  data: (id = null) => call('data', id ? { id } : null),
  /** The library as this card may see it: its own document, its variations, drafts and preview. */
  library: () => call('library'),
  /** What its head and row show (as a document card's page says: zoom, layout and so on). */
  state: (s) => call('state', s),
  /** Where it was looked at, kept with the documents' (they're sorted by it). */
  place: (place) => call('place', { place }),
  /** What the app tells it: `library-changed`, `pdf-act` (its head's buttons), `show-waiting`,
   * `card-ask` (a question for the tab's threads, answered with `answer`), `card-number`. */
  on(what, f) { if (!heard.has(what)) heard.set(what, []); heard.get(what).push(f); return listening; },
  answer: (id, said) => call('answer', { id, said }),
};

// The row: doc-bar.js, given the library as this card may see it (its own document) and the
// preview's Accept and Discard, in place of the app's commands.
useApp({
  invoke: (cmd, args) => (cmd === 'library' ? call('library') : cmd === 'library_change' ? call('library_change', args) : Promise.reject(new Error(`${cmd} isn’t a card’s`))),
  listen: (event, f) => card.on(event, (payload) => f({ payload })),
});
export const row = (options) => createDocBar(options);

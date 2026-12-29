// What an extension's draft is tried with in the maker's card (src/maker.rs): /_app/1/card.js as an
// extension's page knows it, but answering only from its sample data (sample.json, served as
// /_app/1/sample.js), with no way to the app at all: its page is sandboxed, with no network.
import sample from './sample.js';

const nothing = () => {};
export const card = {
  data: async () => structuredClone(sample),
  library: async () => ({ documents: [] }),
  state: async () => {},
  place: async () => {},
  on: () => Promise.resolve(),
  answer: async () => {},
};
export const row = () => ({ update: nothing });

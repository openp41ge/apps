// The quote's AI tools (extension.json's `run`), each given its data and what the AI asked. A thrown
// Error is what the AI's told.
const clean = (s) => (typeof s === 'string' ? s.trim() : '');

export function make(quote) {
  const text = clean(quote?.text);
  if (!text) throw new Error('a quote needs its words');
  return { text, who: clean(quote?.who) };
}
export function read(d) { return JSON.stringify(d); }
export function change(d, quote) {
  const next = { text: clean(quote?.text) || d.text, who: quote?.who === undefined ? d.who : clean(quote.who) };
  return { data: next };
}
// (In words: what the app says of it, and links in it.)
export const words = (d) => (d.who ? `${d.text} (${d.who})` : d.text);
export const size = (d) => `a quote of ${d.text.split(/\s+/).length} words`;

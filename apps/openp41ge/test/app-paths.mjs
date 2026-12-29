// An extension's scripts import the app's side as a page has it, /_app/1/<file> (src/extension.rs
// serves ui/'s there): run here, from ui/.
const UI = new URL('../ui/', import.meta.url);
const NAMES = { 'card.js': 'extension-card.js' };
export async function resolve(specifier, context, next) {
  const name = specifier.match(/^\/_app\/1\/(.+)$/)?.[1];
  return next(name ? new URL(NAMES[name] ?? name, UI).href : specifier, context);
}

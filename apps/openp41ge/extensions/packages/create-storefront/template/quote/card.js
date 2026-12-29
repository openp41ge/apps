// The quote's card: its draft's data, drawn, and again when it changes.
import { card } from '/_app/1/card.js';

async function draw() {
  const d = await card.data();
  document.getElementById('text').textContent = d?.text ?? '';
  document.getElementById('who').textContent = d?.who ?? '';
}
card.on('library-changed', draw);
draw();

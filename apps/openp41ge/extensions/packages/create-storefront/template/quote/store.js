// The quote's banner in the store: a few quotes, one after another. Still, for less motion.
const QUOTES = [
  { text: 'Simplicity is prerequisite for reliability.', who: 'Edsger W. Dijkstra' },
  { text: 'The best way to predict the future is to invent it.', who: 'Alan Kay' },
];
const figure = document.querySelector('figure'), still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const show = (q) => { document.getElementById('text').textContent = q.text; document.getElementById('who').textContent = q.who; };
show(QUOTES[0]);
let n = 0;
if (!still) setInterval(() => { figure.classList.add('out'); setTimeout(() => { show(QUOTES[++n % QUOTES.length]); figure.classList.remove('out'); }, 600); }, 4000);

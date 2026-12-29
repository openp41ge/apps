// The diagram extension's showcase (store.html): samples drawn a step at a time, as the AI draws one,
// each kind in turn. Still, and whole, for a person who's asked for less motion.
import { drawDiagram } from './diagram-draw.js';

const SAMPLES = [
  { caption: 'A flow: steps and decisions, in order', kind: 'flow', nodes: [
    { id: 'n1', label: 'Order coffee', shape: 'start' }, { id: 'n2', label: 'Beans in stock?', shape: 'decision' },
    { id: 'n3', label: 'Grind and brew' }, { id: 'n4', label: 'Offer tea instead' }, { id: 'n5', label: 'Serve', shape: 'end' }],
    links: [{ id: 'l1', from: 'n1', to: 'n2' }, { id: 'l2', from: 'n2', to: 'n3', label: 'yes' }, { id: 'l3', from: 'n2', to: 'n4', label: 'no' }, { id: 'l4', from: 'n3', to: 'n5' }, { id: 'l5', from: 'n4', to: 'n5' }] },
  { caption: 'A mind map: a center, its branches and their points', kind: 'mindmap', center: 'A weekend away', branches: [
    { id: 'b1', label: 'Getting there' }, { id: 'b2', label: 'Food' }, { id: 'b3', label: 'Packing' }],
    points: [{ id: 't1', branch: 'b1', label: 'Train' }, { id: 't2', branch: 'b1', label: 'Walking' }, { id: 't3', branch: 'b2', label: 'Market' },
      { id: 't4', branch: 'b2', label: 'Bakery' }, { id: 't5', branch: 'b3', label: 'Comfy shoes' }, { id: 't6', branch: 'b3', label: 'Light jacket' }] },
  { caption: 'A timeline: what happens when', kind: 'timeline', events: [
    { id: 'e1', when: 'Week 1', label: 'Plan' }, { id: 'e2', when: 'Week 2', label: 'Build' }, { id: 'e3', when: 'Week 3', label: 'Try it out' }, { id: 'e4', when: 'Week 4', label: 'Launch' }] },
];
// Each sample's steps: its lists' items added one at a time, those that refer to another only once
// it's there.
function steps(d) {
  const lists = Object.keys(d).filter((k) => Array.isArray(d[k]));
  const all = lists.flatMap((l) => d[l].map((item) => [l, item]));
  const out = [];
  const shown = Object.fromEntries(lists.map((l) => [l, []]));
  const has = (id) => lists.some((l) => shown[l].some((x) => x.id === id));
  const left = [...all];
  while (left.length) {
    const i = left.findIndex(([, item]) => ['from', 'to', 'branch', 'parent'].every((k) => !item[k] || has(item[k])));
    const [l, item] = left.splice(i < 0 ? 0 : i, 1)[0];
    shown[l].push(item);
    out.push({ ...Object.fromEntries(Object.entries(d).filter(([k]) => !lists.includes(k) && k !== 'caption')), ...structuredClone(shown) });
  }
  return out;
}
const stage = document.getElementById('stage'), page = document.getElementById('page'), caption = document.getElementById('caption');
function show(d) {
  page.replaceChildren(drawDiagram(d).el);
  // (Fitted to the banner, never bigger than it's drawn.)
  const w = page.scrollWidth, h = page.scrollHeight, W = stage.clientWidth, H = stage.clientHeight;
  const s = Math.min(1, (W - 32) / w, (H - 24) / h);
  page.style.transform = `translate(${(W - w * s) / 2}px, ${(H - h * s) / 2}px) scale(${s})`;
}
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
async function play() {
  if (still) { caption.textContent = SAMPLES[0].caption; return show(steps(SAMPLES[0]).at(-1)); }
  for (;;) {
    for (const sample of SAMPLES) {
      caption.textContent = sample.caption;
      for (const step of steps(sample)) { show(step); await wait(650); }
      await wait(2200);
    }
  }
}
play();

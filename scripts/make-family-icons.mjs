// Writes every app's icon source, apps/<app>/packages/app/resources/icon.svg, on the family's one
// rule (the user's choice, 2026-12-01: one card for every app): a tile in the app's own colour
// holding the same cream card, turned the same way with its side showing, and on it the app's
// symbol in the tile's darker colour; one shadow, one gradient. Then run each app's
// `node scripts/make-icons.mjs` for its icon.png and icon.icns. A new app's icon is a new entry in
// `symbols`: its tile's two colours and what's drawn on the card.
//
// It also writes each app's development icon, `icon-dev.svg` and `icon-dev.png` (the user's
// choice, 2026-12-02: a development build should be told apart at a glance): the same icon with
// black and yellow tape across its lower corner and a traffic cone in front. A development build
// puts it in the Dock (`app.dock.setIcon` when not packaged); it's never packaged.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const apps = fileURLToPath(new URL('../apps/', import.meta.url));
const CREAM = '#fffaf0';

const icon = (name, top, bottom, art, extra = '', flat = false) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <!-- ${name}'s icon, written by scripts/make-family-icons.mjs: change it there. -->
  <defs>
    <filter id="lift" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="10" stdDeviation="14" flood-color="#000" flood-opacity="0.25"/></filter>
    <filter id="obj" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="#000" flood-opacity="0.28"/></filter>
    <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${top}"/><stop offset="1" stop-color="${bottom}"/></linearGradient>
  </defs>
  <rect x="100" y="100" width="824" height="824" rx="185" fill="url(#tile)" filter="url(#lift)"/>
${flat ? art(bottom) : `  <g filter="url(#obj)">
${art(bottom)}
  </g>`}${extra}
</svg>
`;

// The card's side: its own shape stepped back along DEPTH, the cream shaded with the tile's dark
// colour at 30% (in steps, so the side is solid from front to back).
const fillOf = (colour, opacity = 1) => `fill="${colour}"${opacity < 1 ? ` opacity="${opacity}"` : ''}`;
const shaded = (shape, d) => `${shape(CREAM)}${shape(d, 0.3)}`;
const DEPTH = [30, 6];
const STEPS = 6;
const thickness = (shape, d) => Array.from({ length: STEPS }, (_, i) => STEPS - i)
  .map((k) => `<g transform="translate(${(DEPTH[0] * k) / STEPS} ${(DEPTH[1] * k) / STEPS})">${shaded(shape, d)}</g>`).join('');
// The card turned about its upright axis (the user's choice: turned in depth, showing its side, not
// tilted in the picture's plane): an oblique view, its face narrowed and its right edge rising,
// turned about the tile's centre.
const TURN = -0.16;
const turn = (markup) => `<g transform="matrix(0.84 ${TURN} 0 1 ${(512 * 0.16).toFixed(2)} ${(-512 * TURN).toFixed(2)})">${markup}</g>`;
const turned = (shape) => (c, o) => turn(shape(c, o));

const card = (c, o) => `<rect x="292" y="252" width="440" height="520" rx="40" ${fillOf(c, o)}/>`;
const line = (d, x, y, w) => `<rect x="${x}" y="${y}" width="${w}" height="40" rx="20" fill="${d}"/>`;

// Each app's tile (top and bottom of its gradient, the bottom also its symbol's colour) and symbol,
// drawn on the card as it faces us (x 292–732, y 252–772).
const symbols = {
  // 41, the number in its name, as the wordmark sets it: cream on the charcoal tile, facing
  // forward, with no card (the user's choices, 2026-12-12: it was a window holding tabs on the card,
  // then 41 on the card, turned; they wanted it flat and smaller, with room round it). Space
  // Grotesk Bold as outlines, so drawing it needs no font (488 px, tracked -0.03 em, centred: 57% of
  // the tile's width, as the 41 fills the wordmark's block; the user's choice, after 40%).
  openp41ge: ['#4a4e69', '#2b2d42', () => `
    <path fill="${CREAM}" d="M444.2 682.8V613.5H276.3V541.3L394.4 341.2H506.6V557.9H563.2V613.5H506.6V682.8ZM335.8 557.9H444.2V381.2H435.4L335.8 550.1Z M685.2 682.8V387.1H676.5L630.6 495.4H565.2L635 341.2H747.7V682.8Z"/>`, { flat: true, devMarks: 'middle' }],
  // Lines of text.
  smartdoc: ['#4f8cf7', '#2a62d6', (d) => `${line(d, 362, 382, 300)}${line(d, 362, 462, 230)}${line(d, 362, 542, 300)}${line(d, 362, 622, 170)}`],
  // Three linked parts.
  smartspec: ['#26b5c9', '#0e7c96', (d) => `
    <g fill="none" stroke="${d}" stroke-width="22" stroke-linejoin="round">
      <rect x="352" y="362" width="120" height="90" rx="18"/>
      <rect x="552" y="362" width="120" height="90" rx="18"/>
      <rect x="452" y="572" width="120" height="90" rx="18"/>
      <path d="M472 407 H552"/>
      <path d="M412 452 V617 H452"/>
    </g>`],
  // Columns of cards.
  smartplan: ['#40c472', '#1a8f45', (d) => `
    <rect x="352" y="352" width="92" height="320" rx="20" fill="${d}" opacity="0.3"/>
    <rect x="466" y="352" width="92" height="240" rx="20" fill="${d}" opacity="0.3"/>
    <rect x="580" y="352" width="92" height="160" rx="20" fill="${d}" opacity="0.3"/>
    <g fill="${d}">
      <rect x="364" y="366" width="68" height="56" rx="12"/><rect x="364" y="434" width="68" height="56" rx="12"/><rect x="364" y="502" width="68" height="56" rx="12"/>
      <rect x="478" y="366" width="68" height="56" rx="12"/><rect x="478" y="434" width="68" height="56" rx="12"/>
      <rect x="592" y="366" width="68" height="56" rx="12"/>
    </g>`],
  // A question.
  smartprep: ['#9b72f6', '#6b3fd9', (d) => `
    <path d="M444 440 Q444 360 512 360 Q580 360 580 428 Q580 474 540 494 Q512 508 512 552 V566" fill="none" stroke="${d}" stroke-width="48" stroke-linecap="round" stroke-linejoin="round"/>
    <circle cx="512" cy="652" r="30" fill="${d}"/>`],
  // A waveform.
  smartstudio: ['#f6735f', '#d63c2a', (d) => `
    <g fill="${d}">${[80, 150, 230, 300, 190, 260, 120, 70].map((h, i) => `<rect x="${350 + i * 42}" y="${512 - h / 2}" width="24" height="${h}" rx="12"/>`).join('')}</g>`],
  // Play, with a spark: its ads move.
  smartad: ['#f9b233', '#de7800', (d) => `
    <path d="M440 400 L600 512 L440 624 Z" fill="${d}" stroke="${d}" stroke-width="40" stroke-linejoin="round"/>
    <path d="M640 330 Q646 366 676 372 Q646 378 640 414 Q634 378 604 372 Q634 366 640 330 Z" fill="${d}"/>`],
};

// The development build's marks: tape across the tile's lower right corner (clipped to the tile),
// and a traffic cone standing at its lower left.
const YELLOW = '#ffcc00';
const INK = '#1d1d1f';
const tape = `
  <defs>
    <clipPath id="tile-edge"><rect x="100" y="100" width="824" height="824" rx="185"/></clipPath>
    <pattern id="hazard" width="72" height="72" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
      <rect width="72" height="72" fill="${YELLOW}"/><rect width="36" height="72" fill="${INK}"/>
    </pattern>
    <filter id="tape-shadow" x="-10%" y="-40%" width="120%" height="180%"><feDropShadow dx="0" dy="6" stdDeviation="8" flood-color="#000" flood-opacity="0.3"/></filter>
  </defs>
  <g clip-path="url(#tile-edge)">
    <g transform="rotate(-32 700 760)" filter="url(#tape-shadow)">
      <rect x="160" y="712" width="1100" height="96" fill="url(#hazard)"/>
      <rect x="160" y="712" width="1100" height="96" fill="none" stroke="${INK}" stroke-opacity="0.35" stroke-width="4"/>
    </g>
  </g>`;
const cone = `
  <g filter="url(#obj)">
    <rect x="126" y="842" width="252" height="52" rx="14" fill="#c2410c"/>
    <path d="M232 556 Q252 540 272 556 L346 852 H158 Z" fill="#ff7a1a"/>
    <path d="M210 646 H294 L310 710 H194 Z" fill="#fff"/>
    <path d="M184 754 H320 L334 808 H170 Z" fill="#fff"/>
    <path d="M252 548 Q240 548 232 556 L158 852 H196 L254 556 Z" fill="#fff" opacity="0.18"/>
  </g>`;

// openp41ge's are centred (the user's choice, 2026-12-12): the tape across the middle at the same
// angle, and the cone standing in the middle in front of it.
const tapeMiddle = tape
  .replace('rotate(-32 700 760)', 'rotate(-32 512 512)')
  .replaceAll('x="160" y="712"', 'x="-38" y="464"');
const coneMiddle = `<g transform="translate(260 -205)">${cone}</g>`;

const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
function drawPng(svg, png) {
  const work = mkdtempSync(path.join(os.tmpdir(), 'family-icons-'));
  try {
    const page = path.join(work, 'icon.html');
    writeFileSync(page, `<!doctype html><style>html,body{margin:0;background:transparent}img{display:block}</style><img src="file://${svg}" width="1024" height="1024">`);
    execFileSync(chrome, ['--headless=new', '--hide-scrollbars', '--default-background-color=00000000', '--window-size=1024,1024', `--screenshot=${png}`, `file://${page}`], { stdio: 'ignore' });
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

// `node scripts/make-family-icons.mjs openp41ge` writes only the apps named.
const only = process.argv.slice(2);
for (const [name, [top, bottom, art, { flat = false, devMarks = 'corner' } = {}]] of Object.entries(symbols)) {
  if (only.length && !only.includes(name)) continue;
  // (openp41ge is a Tauri app now: its icons are in its own icons folder.)
  const dir = name === 'openp41ge' ? path.join(apps, name, 'icons') : path.join(apps, name, 'packages/app/resources');
  // A flat symbol (openp41ge's) is drawn straight on the tile: no card, no turn, no shadow.
  const drawn = flat ? art : (d) => `
    ${thickness(turned(card), d)}
    ${turn(`${card(CREAM)}${art(d)}`)}`;
  writeFileSync(path.join(dir, 'icon.svg'), icon(name, top, bottom, drawn, '', flat));
  writeFileSync(path.join(dir, 'icon-dev.svg'), icon(`${name} (development)`, top, bottom, drawn, devMarks === 'middle' ? `${tapeMiddle}${coneMiddle}` : `${tape}${cone}`, flat));
  drawPng(path.join(dir, 'icon-dev.svg'), path.join(dir, 'icon-dev.png'));
  console.log(`Wrote ${path.relative(process.cwd(), dir)}/icon.svg, icon-dev.svg and icon-dev.png`);
}

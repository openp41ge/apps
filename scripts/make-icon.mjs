// Writes openp41ge's icon source, apps/openp41ge/icons/icon.svg: its 41 in cream on a charcoal tile.
// icon.png and icon.icns are made from it by hand, and ui/icons/openp41ge.svg is a copy.
//
// It also writes the development build's icon, `icon-dev.svg` and `icon-dev.png` (the user's
// choice, 2026-12-02: a development build should be told apart at a glance): the same icon with
// black and yellow tape across it and a traffic cone in front, set in the Dock by main.rs.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = fileURLToPath(new URL('../apps/openp41ge/icons/', import.meta.url));
const CREAM = '#fffaf0';

const icon = (name, marks = '') => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <!-- ${name}'s icon, written by scripts/make-icon.mjs: change it there. -->
  <defs>
    <filter id="lift" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="10" stdDeviation="14" flood-color="#000" flood-opacity="0.25"/></filter>
    <filter id="obj" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="#000" flood-opacity="0.28"/></filter>
    <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4a4e69"/><stop offset="1" stop-color="#2b2d42"/></linearGradient>
  </defs>
  <rect x="100" y="100" width="824" height="824" rx="185" fill="url(#tile)" filter="url(#lift)"/>
${art}${marks}
</svg>
`;

// 41, the number in its name, as the wordmark sets it: cream on the charcoal tile, facing forward
// (the user's choices, 2026-12-12). Space Grotesk Bold as outlines, so drawing it needs no font
// (488 px, tracked -0.03 em, centred: 57% of the tile's width, as the 41 fills the wordmark's block;
// the user's choice, after 40%).
const art = `
    <path fill="${CREAM}" d="M444.2 682.8V613.5H276.3V541.3L394.4 341.2H506.6V557.9H563.2V613.5H506.6V682.8ZM335.8 557.9H444.2V381.2H435.4L335.8 550.1Z M685.2 682.8V387.1H676.5L630.6 495.4H565.2L635 341.2H747.7V682.8Z"/>`;

// The development build's marks: tape (clipped to the tile) and a traffic cone.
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

// Both are centred (the user's choice, 2026-12-12): the tape across the middle at the same
// angle, and the cone standing in the middle in front of it.
const tapeMiddle = tape
  .replace('rotate(-32 700 760)', 'rotate(-32 512 512)')
  .replaceAll('x="160" y="712"', 'x="-38" y="464"');
const coneMiddle = `<g transform="translate(260 -205)">${cone}</g>`;

const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
function drawPng(svg, png) {
  const work = mkdtempSync(path.join(os.tmpdir(), 'openp41ge-icon-'));
  try {
    const page = path.join(work, 'icon.html');
    writeFileSync(page, `<!doctype html><style>html,body{margin:0;background:transparent}img{display:block}</style><img src="file://${svg}" width="1024" height="1024">`);
    execFileSync(chrome, ['--headless=new', '--hide-scrollbars', '--default-background-color=00000000', '--window-size=1024,1024', `--screenshot=${png}`, `file://${page}`], { stdio: 'ignore' });
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

writeFileSync(path.join(dir, 'icon.svg'), icon('openp41ge'));
writeFileSync(path.join(dir, 'icon-dev.svg'), icon('openp41ge (development)', `${tapeMiddle}${coneMiddle}`));
drawPng(path.join(dir, 'icon-dev.svg'), path.join(dir, 'icon-dev.png'));
console.log(`Wrote ${path.relative(process.cwd(), dir)}/icon.svg, icon-dev.svg and icon-dev.png`);

// The way through what's changed between two drafts (compare.js, note-compare.js): which is which and
// a button to each change, along the bottom of the comparison, and where they are, marked over its
// scrollbar. `el`: what scrolls, `track` the marks' strip.
const node = (tag, className, text) => Object.assign(document.createElement(tag), className && { className }, text != null && { textContent: text });

export function createSteps({ el, track }) {
  let changes = [], at = -1, status = null, buttons = []; // changes: each one's marks, `removed` and `added`
  // What's gone on the left half of the strip and what's new on the right: all bright, until they're
  // gone through, then only the one gone to.
  function draw() {
    const top = el.getBoundingClientRect().top - el.scrollTop, height = el.scrollHeight || 1;
    track.replaceChildren(...changes.flatMap((marks, i) => ['removed', 'added'].flatMap((kind) => {
      const first = marks.find((m) => m.classList.contains(kind));
      if (!first) return [];
      const tick = node('i', `${kind}${at < 0 || at === i ? '' : ' dim'}`);
      tick.style.top = `${((first.getBoundingClientRect().top - top) / height) * 100}%`;
      return [tick];
    })));
  }
  function step(by) {
    const total = changes.length;
    at = at < 0 ? (by > 0 ? 0 : total - 1) : (at + by + total) % total;
    el.classList.add('stepping'); // (the others fade)
    for (const m of el.querySelectorAll('.change.current')) m.classList.remove('current');
    changes[at].forEach((m) => m.classList.add('current'));
    const to = (changes[at].find((m) => m.classList.contains('added')) ?? changes[at][0])?.getBoundingClientRect();
    if (to) el.scrollTo({ top: el.scrollTop + to.top - el.getBoundingClientRect().top - el.clientHeight / 2, behavior: 'smooth' });
    status.textContent = `Change ${at + 1} of ${total}`;
    draw();
  }
  return {
    draw,
    // Its row, for drafts called these.
    begin(before, after) {
      const nav = node('div', 'capsule'), head = node('div', 'compare-head');
      const button = (name, path, by) => {
        const b = node('button', 'icon');
        b.innerHTML = `<svg viewBox="0 0 24 24"><path d="${path}"/></svg>`;
        Object.assign(b, { title: name, disabled: true });
        b.setAttribute('aria-label', name);
        b.addEventListener('click', () => step(by));
        return b;
      };
      status = node('span', 'status', 'Comparing…');
      status.setAttribute('role', 'status');
      buttons = [button('Previous change', 'M15 6l-6 6 6 6', -1), button('Next change', 'M9 6l6 6-6 6', 1)];
      nav.append(buttons[0], status, buttons[1]);
      head.append(node('div', 'capsule side removed', before), nav, node('div', 'capsule side added', after));
      return head;
    },
    found(all, none) {
      changes = all;
      status.textContent = !all.length ? none : all.length === 1 ? '1 change' : `${all.length} changes`;
      for (const b of buttons) b.disabled = !all.length;
      draw();
    },
    failed() { status.textContent = 'Couldn’t compare'; },
    clear() { changes = []; at = -1; el.classList.remove('stepping'); track.replaceChildren(); },
  };
}

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { startGuestServer } from '../main/guests.js';
import { listen } from '../main/listen.js';

async function tab() {
  let send;
  const closed = [];
  const guests = await startGuestServer({
    files: '/', api: { id: 'smarttest', calls: {}, events: {} }, call: () => {},
    open: (given) => ((send = given), { id: 'g-1' }),
    close: (one) => closed.push(one.id),
  });
  guests.open();
  return { guests, closed, send: (...args) => send(...args), url: `${guests.url}/tabs/g-1/events` };
}

test('hears a tab’s events, bytes and all, and ends when its app closes it', async () => {
  const { guests, send, url } = await tab();
  const heard = [];
  send('things', ['é']);
  const ended = listen(url, undefined, (event) => {
    heard.push(event);
    if (heard.length === 1) send('bytes', new Uint8Array([1, 2]));
    else guests.stop();
  });
  await ended;
  assert.deepEqual(heard[0], { channel: 'things', value: ['é'] });
  assert.deepEqual([...heard[1].value], [1, 2]);
});

test('stops when let go, its tab closing, and refuses a tab that isn’t there', async () => {
  const { guests, closed, send, url } = await tab();
  const controller = new AbortController();
  send('things', null);
  await assert.rejects(listen(url, controller.signal, () => controller.abort()));
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.deepEqual(closed, ['g-1']);
  await assert.rejects(listen(url, undefined, () => {}), /404/);
  guests.stop();
});

// fetch ends a stream that's been quiet for 5 minutes, which closed tabs left open (2026-12-18).
test('never reads a stream with fetch', () => {
  assert.doesNotMatch(readFileSync(new URL('../main/listen.js', import.meta.url), 'utf8'), /\bfetch\(/);
});

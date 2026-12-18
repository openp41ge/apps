// A guest server's events (guests.js: { channel, value }), each to `heard`, until the stream ends
// (resolving), or it breaks or `signal` aborts it (rejecting). Node's own http, not fetch: fetch gives
// up on a stream that's been quiet for 5 minutes, and its tab, taken for one whose app had quit,
// closed on a user who had only left it open. This waits as long as the app is there.
import { get } from 'node:http';
import { decode } from './wire.js';

export async function listen(url, signal, heard) {
  // (A connection of its own: the shared agent's sockets have a time limit.)
  const res = await new Promise((resolve, reject) => get(url, { signal, agent: false }, resolve).on('error', reject));
  if (res.statusCode !== 200) {
    res.resume();
    throw new Error(`${res.statusCode}`);
  }
  const decoder = new TextDecoder();
  let text = '';
  for await (const part of res) {
    text += decoder.decode(part, { stream: true });
    let at;
    while ((at = text.indexOf('\n\n')) >= 0) {
      const data = text.slice(0, at).split('\n').find((line) => line.startsWith('data: '));
      text = text.slice(at + 2);
      // (Bytes come as base64: see wire.js.)
      if (data) heard(decode(JSON.parse(data.slice(6))));
    }
  }
}

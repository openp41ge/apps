// Runs an extension's tools.js for the app (src/extension.rs's `run`): each function asked for, with
// what it's given, its answer or why it couldn't, back through extension_call. Nothing else: the
// functions are plain, data in and out, with nothing of the app's to reach.
const { invoke, Channel } = window.__TAURI__.core;
const said = (args) => invoke('extension_call', { what: 'result', args });
let tools = null, failed = null;
try { tools = await import('/tools.js'); } catch (error) { failed = `its tools.js couldn’t be read: ${error?.message ?? error}`; }
const channel = new Channel();
channel.onmessage = async ({ what, payload }) => {
  if (what !== 'run') return;
  const { id, name, input } = payload;
  try {
    if (failed) throw new Error(failed);
    const f = Object.hasOwn(tools, name) ? tools[name] : null;
    if (typeof f !== 'function') throw new Error(`it has no tool ${name}`);
    said({ id, ok: true, value: await f(...(Array.isArray(input) ? input : [])) ?? null });
  } catch (error) {
    said({ id, ok: false, error: String(error?.message ?? error) });
  }
};
await invoke('extension_listen', { channel });
said({ ready: true });

// One engine per worker. A crash of the engine is reported and the next request gets a fresh one.
let engine = null, bytes = null;
async function start() {
  bytes ??= await WebAssembly.compileStreaming(fetch("engine.wasm", { cache: "no-cache" })).catch(async () => WebAssembly.compile(await (await fetch("engine.wasm", { cache: "no-cache" })).arrayBuffer()));
  engine = (await WebAssembly.instantiate(bytes, {})).exports;
}
async function call(q) {
  if (!engine) await start();
  const text = new TextEncoder().encode(JSON.stringify(q));
  const p = engine.web_alloc(text.length);
  new Uint8Array(engine.memory.buffer, p, text.length).set(text);
  const a = engine.web_call(p, text.length);
  const n = new DataView(engine.memory.buffer).getUint32(a, true);
  const out = new TextDecoder().decode(new Uint8Array(engine.memory.buffer, a + 4, n));
  engine.web_free(a);
  return JSON.parse(out);
}
let queue = Promise.resolve();
onmessage = e => {
  queue = queue.then(async () => {
    let r;
    try { r = await call(e.data.q); } catch (x) { engine = null; r = { error: "The engine stopped: " + x.message }; }
    postMessage({ id: e.data.id, r });
  });
};

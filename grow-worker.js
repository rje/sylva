// Sylva itself, beside the page so that the page keeps moving. One message in, one answer out.
const text = new TextEncoder(), back = new TextDecoder();
let module, sylva;

async function load(url) {
  const r = await fetch(url); if (!r.ok) throw Error(`the server answered ${r.status}`);
  const all = +r.headers.get('content-length'); let got = 0;
  const count = new TransformStream({ transform(part, to) { got += part.length; postMessage({ got, all }); to.enqueue(part) } });
  const plain = r.body.pipeThrough(count).pipeThrough(new DecompressionStream('gzip'));
  module = await WebAssembly.compileStreaming(new Response(plain, { headers: { 'content-type': 'application/wasm' } }));
}
const said = () => new Uint8Array(sylva.memory.buffer, sylva.out(), sylva.size());
async function ask(what, words, ...rest) {
  // Memory only ever grows, so after a large plant the next one starts afresh.
  if (!sylva || sylva.memory.buffer.byteLength > 5e8) sylva = (await WebAssembly.instantiate(module, {})).exports;
  const bytes = text.encode(words), at = sylva.room(bytes.length);
  new Uint8Array(sylva.memory.buffer, at, bytes.length).set(bytes);
  try { if (sylva[what](at, bytes.length, ...rest) === 1) return said().slice() } catch (e) {
    // It stopped for good; what it said last is the reason.
    let why = ''; try { why = back.decode(said()) } catch {} sylva = null; throw Error(why.split('\n').slice(1).join(' ') || why || e.message);
  }
  throw Error(back.decode(said()));
}
onmessage = async ({ data: m }) => {
  try {
    if (m.load) return await load(m.load), postMessage({ ready: 1, module });
    if (m.module) return void (module = m.module);
    if (m.recipe) return postMessage({ recipe: back.decode(await ask('recipe', m.recipe)), id: m.recipe });
    const t = performance.now(), { buffer } = await ask('grow', m.grow, m.seed, m.age, m.season, m.pixels);
    postMessage({ plant: buffer, ms: performance.now() - t, run: m.run }, [buffer]);
  } catch (e) { postMessage({ wrong: e.message, run: m.run, fatal: !!m.load }) }
};

// node suite_mem.mjs <wasm> [cap] [from] [a,b,…]: JetStream benchmarks (from `from`, or only the listed ones) in one cerxes-jit instance, as the playground worker runs them; WebAssembly memory after each. NOJIT=1 turns the JIT off, SLICE=n logs memory as it grows.
import fs from "node:fs";
import { cerxes } from "./src/engines/cerxes.js";
import { script, parse } from "./src/jetstream-core.js";
const wasmPath = process.argv[2], cap = Number(process.argv[3] || 5), from = process.argv[4] || "", only = (process.argv[5] || "").split(",").filter(Boolean);
const DIST = new URL("./dist/", import.meta.url).pathname;
globalThis.fetch = async (u) => {
  const p = String(u).startsWith("file:") ? new URL(u).pathname : String(u);
  const real = p.endsWith("cerxes-jit.wasm") ? wasmPath : p;
  const b = fs.readFileSync(real);
  return { ok: true, status: 200, arrayBuffer: async () => b.buffer.slice(b.byteOffset, b.byteOffset + b.length), text: async () => b.toString("utf8"), json: async () => JSON.parse(b.toString("utf8")) };
};
let inst = null;
const orig = WebAssembly.instantiate;
WebAssembly.instantiate = async (...a) => { const r = await orig(...a); if (!inst) { inst = r.instance; if (process.env.SLICE) { const ex = inst.exports; let last = 0, t0 = Date.now(); const wrap = (f) => (...q) => { const v = f(...q); const m = ex.memory.buffer.byteLength >> 20; if (m !== last) { console.log("  t", Date.now() - t0, "ms mem", m); last = m; } return v; }; const e2 = Object.assign({}, ex); e2.cx_resume = wrap(ex.cx_resume); e2.cx_start = wrap(ex.cx_start); inst = { exports: e2 }; r.instance = inst; } } return r; };
const eng = cerxes({ id: "cerxes-jit", wasm: "cerxes-jit.wasm", flags: 0, jit: process.env.NOJIT ? 0 : 64, slice: process.env.SLICE ? Number(process.env.SLICE) : 0 });
const e = await eng.load(DIST);
const man = JSON.parse(fs.readFileSync(DIST + "jetstream/manifest.json", "utf8"));
const load = async (f, bin) => { const b = fs.readFileSync(DIST + "jetstream/" + f); return bin ? new Uint8Array(b) : b.toString("utf8"); };
let on = !from;
for (const b of man.benchmarks) {
  if (b.name === from) on = true;
  if (!on || (only.length && !only.includes(b.name))) continue;
  for (const m of b.subs || [b]) {
    const s = await script(m, cap, load);
    const t0 = Date.now();
    e.reset();
    let r = e.run(s.src), got = parse(r.out), k = 0;
    while (!got && s.async && !r.error && k++ < 2000) { r = e.run(""); got = parse(r.out); }
    const mem = inst.exports.memory.buffer.byteLength / 1048576;
    console.log(`${(b.name + (b.subs ? "/" + m.name : "")).padEnd(34)} ${got ? (got.error ? "ERR " + got.error.slice(0, 40) : "ok") : "noanswer"} ${((Date.now() - t0) / 1000).toFixed(1)}s mem ${mem.toFixed(0)}MB table ${inst.exports.__indirect_function_table.length}`);
  }
}

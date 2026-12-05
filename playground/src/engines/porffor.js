// SPDX-License-Identifier: AGPL-3.0-or-later
// Porffor (Oliver Medhurst, MIT): an ahead-of-time JS -> WebAssembly compiler
// written in JavaScript, no interpreter or JIT. Here its compiler runs in the
// worker: the first run of a script compiles it to a Wasm module; later runs
// of the same script reuse that compile and only instantiate and run it, so
// the median time is the compiled code's. Only a subset of JS compiles.
import "./porffor-process.js";
import compileJS from "porffor/compiler/index.js";
import runWasm from "porffor/compiler/wrap.js";
import { createImport } from "porffor/compiler/builtins.js";
import { PRELUDE } from "../workloads.js";

// Porffor has a print of its own (one value, no newline), which the
// benchmark's prelude would pick up; this prelude always defines its own.
const OWN_PRINT = PRELUDE.replace('typeof print === "function" ? print : ', "");

export default {
  id: "porffor",
  name: "Porffor · JS → WASM (AOT)",
  about: "Porffor 0.61, an ahead-of-time compiler from JavaScript to WebAssembly, run in the worker: a script is compiled once, then its Wasm runs (no interpreter, no JIT; a subset of JS).",
  async load() {
    // the host imports compiled code calls; runWasm sets them again with
    // its print, but a compile before the first runWasm needs them known
    createImport("print", 1, 0, () => {});
    createImport("printChar", 1, 0, () => {});
    createImport("time", 0, 1, () => performance.now());
    createImport("timeOrigin", 0, 1, () => performance.timeOrigin);
    let lastSrc = null;
    let compiled = null; // compileJS(lastSrc)
    return {
      run(src) {
        const out = [];
        let line = "";
        const print = (s) => {
          line += s;
          let i;
          while ((i = line.indexOf("\n")) >= 0) (out.push(line.slice(0, i)), (line = line.slice(i + 1)));
        };
        let error = false;
        try {
          if (src !== lastSrc) {
            lastSrc = null;
            compiled = compileJS(src.startsWith(PRELUDE) ? OWN_PRINT + src.slice(PRELUDE.length) : src, false);
            lastSrc = src;
          }
          const { exports } = runWasm(compiled, false, print);
          exports.main();
        } catch (e) {
          error = true;
          if (line) (out.push(line), (line = ""));
          out.push("Uncaught " + (e && e.name ? e.name + ": " + e.message : String(e)));
        }
        if (line) out.push(line);
        return { out, error };
      },
    };
  },
};

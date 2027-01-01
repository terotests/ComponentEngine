// SPDX-License-Identifier: AGPL-3.0-or-later
// QuickJS-NG (the community fork of QuickJS, MIT) compiled to wasm32-wasi,
// from Vercel Labs' quickjs-wasi package (MIT): a newer QuickJS than the
// "quickjs" engine (Bellard's, by emscripten), built with wasi-sdk, whose
// whole VM can be written out as a snapshot and restored.
import { QuickJS, JSException, MAX_STACK_SIZE } from "quickjs-wasi";

export default {
  id: "quickjs-wasi",
  name: "QuickJS-NG · C → WASI",
  about: "QuickJS-NG, the community fork of QuickJS, compiled to wasm32-wasi with wasi-sdk (Vercel Labs' quickjs-wasi, snapshotable VM).",
  async load(base) {
    // compiled once; a reset instantiates a new VM from it
    const module = await WebAssembly.compileStreaming(fetch(base + "wasm/quickjs-wasi.wasm"));
    let out = [];
    const make = async () => {
      const vm = await QuickJS.create({ wasm: module, maxStackSize: MAX_STACK_SIZE });
      // print, console.log and performance.now (Octane's timer)
      const log = vm.newFunction("log", (...args) => {
        out.push(args.map((h) => String(vm.dump(h))).join(" "));
        return vm.undefined; // a host function has to return a handle
      });
      vm.setProp(vm.global, "print", log);
      const con = vm.newObject();
      vm.setProp(con, "log", log);
      vm.setProp(vm.global, "console", con);
      const now = vm.newFunction("now", () => vm.newNumber(performance.now()));
      const perf = vm.newObject();
      vm.setProp(perf, "now", now);
      vm.setProp(vm.global, "performance", perf);
      for (const h of [con, log, now, perf]) h.dispose();
      return vm;
    };
    let vm = await make();
    return {
      reset() {
        if (vm) vm.dispose();
        vm = null;
      },
      async run(src) {
        if (!vm) vm = await make();
        out = [];
        let error = false;
        try {
          vm.evalCode(src).dispose();
        } catch (e) {
          error = true;
          if (e instanceof JSException) {
            out.push("Uncaught " + (e.name ? e.name + ": " + e.message : e.message));
            e.dispose();
          } else {
            // a trap (out of memory, stack): the next run gets a new VM
            out.push("Uncaught " + String(e && e.message ? e.message : e));
            try { vm.dispose(); } catch {}
            vm = null;
            return { out, error };
          }
        }
        try {
          vm.executePendingJobs();
        } catch (e) {
          if (e instanceof JSException) e.dispose();
        }
        return { out, error };
      },
    };
  },
};

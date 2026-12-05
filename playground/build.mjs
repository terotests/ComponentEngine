#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Builds the playground into playground/dist:
//
//   wasm/cer.wasm      CEr (cer/) by cargo, --target wasm32-wasip1
//   wasm/cerxes.wasm   CErXes (cerxes/: TypeScript + JSX on CEr's VM) the same
//                      way; the register-VM and stack-VM engines share it
//   wasm/cerxes-small.wasm  the same crate at opt-level s
//   wasm/cerxes-jit.wasm    the same crate with the baseline JIT (--features wjit)
//   workers/<id>.js    one worker per engine (esbuild): the browser's own
//                      engine, CEr, QuickJS, and CEr compiled by rgrc to
//                      JavaScript (cer/bin/Cer.cjs) as a curiosity
//   engines.json       which engines this build has, and why one is missing
//   evg/               the CErXes + EVG game demo: CErXes by cargo for
//                      wasm32-wasip1 (evg/cerxes.wasm), EvgGameHost.rgr (EVG's
//                      layout engine) by rgrc to JavaScript, EVG's SVG painter
//                      and text measurer, the page and its worker
//   sandbox/           the sandbox demo: four CErXes engines (wasm/cerxes.wasm)
//                      running endless programs in time slices on the page,
//                      in Web Workers or in iframes
//   jetstream/         JetStream 3's JavaScript benchmarks (jetstream/update.mjs
//                      fetches them from WebKit/JetStream at a pinned revision)
//   travel/            the travelling-engine demo: snapshot speed, and one
//                      query over hosts in Web Workers three ways
//
// A step whose toolchain is missing is skipped and its engine marked
// unavailable, unless --strict (CI) makes that a failure.
//
//   node playground/build.mjs [--strict] [--skip=cer-wasm,cer-js]

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { REPO, rgrc } from "../scripts/compiler.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SRC = path.join(HERE, "src");
const DIST = path.join(HERE, "dist");
const args = process.argv.slice(2);
const strict = args.includes("--strict");
const skip = new Set((args.find((a) => a.startsWith("--skip=")) || "--skip=").slice(7).split(",").filter(Boolean));

const ENGINES = ["native", "cer-wasm", "cerxes-wasm", "cerxes-stack", "cerxes-small", "cerxes-jit", "cerxes-slices", "cerxes-moving", "quickjs", "quickjs-wasi", "porffor", "hermes", "spidermonkey", "cer-js"];
// the WebAssembly file each engine loads, for its size; the CErXes variants
// stand on the step that builds their file
const WASM = { "cer-wasm": "cer.wasm", "cerxes-wasm": "cerxes.wasm", "cerxes-stack": "cerxes.wasm", "cerxes-small": "cerxes-small.wasm", "cerxes-jit": "cerxes-jit.wasm", "cerxes-slices": "cerxes.wasm", "cerxes-moving": "cerxes.wasm", "quickjs-wasi": "quickjs-wasi.wasm", hermes: "hermes.wasm", spidermonkey: "spidermonkey.wasm" };
const STEP = { "cerxes-stack": "cerxes-wasm", "cerxes-slices": "cerxes-wasm", "cerxes-moving": "cerxes-wasm" };
const status = {}; // id -> { available, reason, size }

function log(s) {
  process.stdout.write(s + "\n");
}

function run(cmd, argv, opts = {}) {
  const r = spawnSync(cmd, argv, { encoding: "utf8", maxBuffer: 512 * 1024 * 1024, ...opts });
  const out = (r.stdout || "") + (r.stderr || "");
  if (r.error) throw new Error(`${cmd}: ${r.error.message}`);
  if (r.status !== 0 || /\[FAIL\]|Compilation FAILED/.test(out)) {
    throw new Error(`${cmd} ${argv.join(" ")}\n${out.slice(-4000)}`);
  }
  return out;
}

function step(id, fn) {
  if (skip.has(id)) {
    status[id] = { available: false, reason: "skipped in this build" };
    log(`-- ${id}: skipped`);
    return;
  }
  const t = Date.now();
  try {
    fn();
    log(`ok ${id} (${((Date.now() - t) / 1000).toFixed(1)} s)`);
  } catch (e) {
    const reason = String(e.message || e).split("\n")[0];
    status[id] = { available: false, reason };
    log(`!! ${id}: ${e.message || e}`);
    if (strict) process.exit(1);
  }
}

async function stepAsync(id, fn) {
  if (skip.has(id)) {
    status[id] = { available: false, reason: "skipped in this build" };
    log(`-- ${id}: skipped`);
    return;
  }
  const t = Date.now();
  try {
    await fn();
    log(`ok ${id} (${((Date.now() - t) / 1000).toFixed(1)} s)`);
  } catch (e) {
    const reason = String(e.message || e).split("\n")[0];
    status[id] = { available: false, reason };
    log(`!! ${id}: ${e.message || e}`);
    if (strict) process.exit(1);
  }
}

fs.rmSync(DIST, { recursive: true, force: true });
fs.mkdirSync(path.join(DIST, "wasm"), { recursive: true });
fs.mkdirSync(path.join(DIST, "workers"), { recursive: true });
fs.mkdirSync(path.join(DIST, "evg"), { recursive: true });

// ---- CEr as WebAssembly ----------------------------------------------------

step("cer-wasm", () => {
  const crate = path.join(HERE, "cer-wasm");
  run("cargo", ["build", "--release", "--quiet", "--target", "wasm32-wasip1", "--manifest-path", path.join(crate, "Cargo.toml")]);
  fs.copyFileSync(path.join(crate, "target/wasm32-wasip1/release/cer_wasm.wasm"), path.join(DIST, "wasm/cer.wasm"));
});

// ---- CEr as JavaScript, through Ranger -------------------------------------
// rgrc reads cer/src/lib.rs as a strict Rust module and writes JavaScript.
// Needs ranger-compiler 4.0.1 or later (the Rust-syntax fixes CEr uses).

step("cer-js", () => {
  fs.mkdirSync(path.join(REPO, "cer/bin"), { recursive: true });
  fs.rmSync(path.join(REPO, "cer/bin/Cer.cjs"), { force: true });
  run(process.execPath, ["--stack-size=8000", rgrc(), "-es6", "-nodemodule", "cer/src/lib.rs", "-d=cer/bin", "-o=Cer.cjs"], { cwd: REPO });
  if (!fs.existsSync(path.join(REPO, "cer/bin/Cer.cjs"))) throw new Error("rgrc wrote no cer/bin/Cer.cjs");
});

// ---- the CErXes + EVG demo: CErXes as WebAssembly, EVG as JavaScript --------

const EVG_SRC = path.join(SRC, "evg");
const EVG_DIST = path.join(DIST, "evg");

step("cerxes-wasm", () => {
  const crate = path.join(HERE, "cerxes-wasm");
  run("cargo", ["build", "--release", "--quiet", "--target", "wasm32-wasip1", "--manifest-path", path.join(crate, "Cargo.toml")]);
  fs.copyFileSync(path.join(crate, "target/wasm32-wasip1/release/cerxes_wasm.wasm"), path.join(EVG_DIST, "cerxes.wasm"));
  fs.copyFileSync(path.join(crate, "target/wasm32-wasip1/release/cerxes_wasm.wasm"), path.join(DIST, "wasm/cerxes.wasm"));
});

// The same crate built for size, in a target directory of its own.
step("cerxes-small", () => {
  const crate = path.join(HERE, "cerxes-wasm");
  const target = path.join(crate, "target-small");
  run("cargo", ["build", "--release", "--quiet", "--target", "wasm32-wasip1", "--manifest-path", path.join(crate, "Cargo.toml"), "--target-dir", target], {
    env: { ...process.env, CARGO_PROFILE_RELEASE_OPT_LEVEL: "s" },
  });
  fs.copyFileSync(path.join(target, "wasm32-wasip1/release/cerxes_wasm.wasm"), path.join(DIST, "wasm/cerxes-small.wasm"));
});

// With the baseline JIT (cerxes::wjit): the compiled modules call back into
// the engine through its function table, which has to be exported and
// growable (see cerxes/bench/wjit.mjs, which builds the same into target-jit).
step("cerxes-jit", () => {
  const crate = path.join(HERE, "cerxes-wasm");
  const target = path.join(crate, "target-jit");
  run("cargo", ["build", "--release", "--quiet", "--target", "wasm32-wasip1", "--features", "wjit", "--manifest-path", path.join(crate, "Cargo.toml"), "--target-dir", target], {
    env: { ...process.env, RUSTFLAGS: "-Awarnings -C link-arg=--export-table -C link-arg=--growable-table" },
  });
  fs.copyFileSync(path.join(target, "wasm32-wasip1/release/cerxes_wasm.wasm"), path.join(DIST, "wasm/cerxes-jit.wasm"));
});

step("evg-host", () => {
  // EVG (terotests/evg, storm/) comes through `rgrc install`, pinned in
  // playground/evg/ranger.json; the painter and the measurer are its files.
  const dir = path.join(HERE, "evg");
  const log = run(process.execPath, [rgrc(), "install"], { cwd: dir });
  const lock = JSON.parse(fs.readFileSync(path.join(dir, "ranger.lock"), "utf8"));
  const hit = /^evg\s+\S+\s+->\s+(\S+)/m.exec(log);
  const pkg = hit ? hit[1].trim() : path.join(os.homedir(), ".cache/ranger/packages", lock.packages.evg.sha256);
  if (!fs.existsSync(path.join(pkg, "EVGElement.rgr"))) throw new Error("EVG package not found at " + pkg);
  const stage = fs.mkdtempSync(path.join(os.tmpdir(), "evg-host-"));
  run(process.execPath, ["--stack-size=8000", rgrc(), "-es6", "EvgGameHost.rgr", "-d=" + stage, "-o=evg_game_host.js", "-nodecli"], { cwd: dir });
  const bundle = fs.readFileSync(path.join(stage, "evg_game_host.js"), "utf8").replace(/^#![^\n]*\n/, "");
  fs.rmSync(stage, { recursive: true, force: true });
  // Loaded here with `require` hidden, as the browser will load it.
  const previous = globalThis.require;
  globalThis.require = undefined;
  const found = (0, eval)("(function(){" + bundle + ";return typeof EvgGameHost + '|' + typeof EVGHostTextMeasurer})()");
  globalThis.require = previous;
  if (found !== "function|function") throw new Error("evg_game_host.js is missing its exports (" + found + ")");
  fs.writeFileSync(
    path.join(EVG_DIST, "evg_game_host.js"),
    "// GENERATED from playground/evg/EvgGameHost.rgr (EVG, MIT) by rgrc; do not edit.\n(function () {\n" +
      bundle +
      "\n;globalThis.EvgGameHost = EvgGameHost;" +
      "\n;globalThis.EvgGameModule = { EVGHostTextMeasurer: EVGHostTextMeasurer, EVGDefaultMeasurer: EVGDefaultMeasurer };" +
      "\n})();\n"
  );
  const vendor = path.join(EVG_SRC, "vendor");
  fs.mkdirSync(vendor, { recursive: true });
  fs.copyFileSync(path.join(pkg, "html/evg-html.js"), path.join(vendor, "evg-html.js"));
  fs.copyFileSync(path.join(pkg, "gl/evg-measure.js"), path.join(vendor, "evg-measure.js"));
});

// ---- Hermes as WebAssembly -------------------------------------------------
// playground/hermes/build.sh makes it (emscripten, about half an hour; CI
// caches it). Without it the page lists Hermes as not in this build.

const HERMES_DIST = path.join(HERE, "hermes/dist");
if (skip.has("hermes")) {
  status.hermes = { available: false, reason: "skipped in this build" };
} else if (!fs.existsSync(path.join(HERMES_DIST, "hermes.wasm"))) {
  status.hermes = { available: false, reason: "not built (playground/hermes/build.sh)" };
  log("-- hermes: not built (playground/hermes/build.sh)");
} else {
  step("hermes", () => {
    for (const f of ["hermes.mjs", "hermes.wasm"]) fs.copyFileSync(path.join(HERMES_DIST, f), path.join(DIST, "wasm", f));
  });
}

// ---- SpiderMonkey as WebAssembly -------------------------------------------
// playground/spidermonkey/build.sh makes it (the Bytecode Alliance's WASI
// library and wasi-sdk, downloaded; CI caches it).

const SM_DIST = path.join(HERE, "spidermonkey/dist");
if (skip.has("spidermonkey")) {
  status.spidermonkey = { available: false, reason: "skipped in this build" };
} else if (!fs.existsSync(path.join(SM_DIST, "spidermonkey.wasm"))) {
  status.spidermonkey = { available: false, reason: "not built (playground/spidermonkey/build.sh)" };
  log("-- spidermonkey: not built (playground/spidermonkey/build.sh)");
} else {
  step("spidermonkey", () => {
    fs.copyFileSync(path.join(SM_DIST, "spidermonkey.wasm"), path.join(DIST, "wasm", "spidermonkey.wasm"));
  });
}

// ---- QuickJS-NG for WASI ----------------------------------------------------
// The quickjs-wasi npm package ships its wasm32-wasi binary; the adapter
// fetches it next to the others.

step("quickjs-wasi", () => {
  const pkg = path.dirname(createRequire(import.meta.url).resolve("quickjs-wasi/package.json"));
  fs.copyFileSync(path.join(pkg, "quickjs.wasm"), path.join(DIST, "wasm", "quickjs-wasi.wasm"));
});

// ---- the page and one worker per engine -----------------------------------

const esbuild = await import("esbuild");
const stub = path.join(SRC, "stubs/node.js");
fs.mkdirSync(path.dirname(stub), { recursive: true });
fs.writeFileSync(stub, "// The Node modules the JS builds mention; nothing calls them in a page.\nexport default {};\n");

// Porffor's compiler imports its parser by a computed name (acorn, or one
// picked by an option, from esm.sh on a page); a worker bundle takes acorn.
const porfforParser = {
  name: "porffor-parser",
  setup(b) {
    b.onLoad({ filter: /porffor[\\/]compiler[\\/]parse\.js$/ }, (args) => {
      const text = fs.readFileSync(args.path, "utf8");
      const call = "(await import((globalThis.document ? 'https://esm.sh/' : '') + parser))";
      if (!text.includes(call)) throw new Error("porffor parse.js: parser import not found");
      return { contents: text.replace(call, '(await import("acorn"))'), loader: "js" };
    });
  },
};

for (const id of ENGINES) {
  if (STEP[id] && status[STEP[id]]) status[id] = status[STEP[id]];
  if (status[id] && !status[id].available) continue;
  await stepAsync("bundle " + id, async () => {
    const r = await esbuild.build({
      stdin: {
        contents: `import engine from "./engines/${id}.js";\nimport { serve } from "./worker.js";\nserve(engine);\n`,
        resolveDir: SRC,
        sourcefile: `worker-${id}.js`,
      },
      bundle: true,
      format: "esm",
      platform: "browser",
      target: "es2022",
      minifyWhitespace: true,
      minifySyntax: true,
      // Porffor's precompiled builtins are strings it evals, naming the
      // module's own bindings: those names have to stay
      minifyIdentifiers: id !== "porffor",
      legalComments: "eof",
      alias: { fs: stub, path: stub, child_process: stub, os: stub, crypto: stub, "node:fs": stub, "node:child_process": stub },
      plugins: [porfforParser],
      outfile: path.join(DIST, "workers", id + ".js"),
      logLevel: "silent",
    });
    if (r.errors.length) throw new Error(r.errors.map((e) => e.text).join("\n"));
  });
  if (status["bundle " + id]) status[id] = status["bundle " + id];
}

esbuild.buildSync({
  entryPoints: [path.join(SRC, "main.js")],
  bundle: true,
  format: "esm",
  target: "es2022",
  minify: true,
  outfile: path.join(DIST, "main.js"),
  logLevel: "silent",
});
for (const f of ["index.html", "style.css"]) fs.copyFileSync(path.join(SRC, f), path.join(DIST, f));

// The EVG demo's page, its worker and its example game (read as text).
if (!status["cerxes-wasm"] && !status["evg-host"]) {
  step("bundle evg", () => {
    for (const [entry, out] of [["main.js", "main.js"], ["worker.js", "worker.js"]]) {
      const r = esbuild.buildSync({
        entryPoints: [path.join(EVG_SRC, entry)],
        bundle: true,
        format: "esm",
        platform: "browser",
        target: "es2022",
        minify: true,
        legalComments: "eof",
        loader: { ".tsx": "text", ".css": "text" },
        outfile: path.join(EVG_DIST, out),
        logLevel: "silent",
      });
      if (r.errors.length) throw new Error(r.errors.map((e) => e.text).join("\n"));
    }
    for (const f of ["index.html", "evg.css"]) fs.copyFileSync(path.join(EVG_SRC, f), path.join(EVG_DIST, f));
  });
} else {
  log("-- evg demo: not built (" + (status["cerxes-wasm"] || status["evg-host"]).reason + ")");
}

// The sandbox demo (sandbox/): four CErXes engines in time slices on the page,
// in Web Workers or in iframes; it loads wasm/cerxes.wasm.
if (!status["cerxes-wasm"]) {
  step("bundle sandbox", () => {
    const SBX_SRC = path.join(SRC, "sandbox");
    const SBX_DIST = path.join(DIST, "sandbox");
    fs.mkdirSync(SBX_DIST, { recursive: true });
    for (const entry of ["main.js", "worker.js", "frame.js"]) {
      const r = esbuild.buildSync({
        entryPoints: [path.join(SBX_SRC, entry)],
        bundle: true,
        format: "esm",
        platform: "browser",
        target: "es2022",
        minify: true,
        legalComments: "eof",
        outfile: path.join(SBX_DIST, entry),
        logLevel: "silent",
      });
      if (r.errors.length) throw new Error(r.errors.map((e) => e.text).join("\n"));
    }
    for (const f of ["index.html", "frame.html", "sandbox.css"]) fs.copyFileSync(path.join(SBX_SRC, f), path.join(SBX_DIST, f));
  });
} else {
  log("-- sandbox demo: not built (" + status["cerxes-wasm"].reason + ")");
}

// The travelling-engine demo (travel/): hosts in Web Workers passing CErXes
// engines, or only their data, between them as text; it loads wasm/cerxes.wasm.
if (!status["cerxes-wasm"]) {
  step("bundle travel", () => {
    const TR_SRC = path.join(SRC, "travel");
    const TR_DIST = path.join(DIST, "travel");
    fs.mkdirSync(TR_DIST, { recursive: true });
    for (const entry of ["main.js", "host.js"]) {
      const r = esbuild.buildSync({
        entryPoints: [path.join(TR_SRC, entry)],
        bundle: true,
        format: "esm",
        platform: "browser",
        target: "es2022",
        minify: true,
        legalComments: "eof",
        outfile: path.join(TR_DIST, entry),
        logLevel: "silent",
      });
      if (r.errors.length) throw new Error(r.errors.map((e) => e.text).join("\n"));
    }
    for (const f of ["index.html", "travel.css"]) fs.copyFileSync(path.join(TR_SRC, f), path.join(TR_DIST, f));
  });
} else {
  log("-- travel demo: not built (" + status["cerxes-wasm"].reason + ")");
}

// The zoo ranking's material (zoo/update.mjs refreshes it): Octane suites,
// conformance tests, zoo.js.org's published results.
fs.cpSync(path.join(HERE, "zoo"), path.join(DIST, "zoo"), { recursive: true, filter: (f) => !f.endsWith(".mjs") });

// JetStream 3's JavaScript benchmarks for the "JetStream 3" tab: fetched at
// a pinned revision (a sparse checkout in jetstream/JetStream, git ignored)
// and written to dist/jetstream by jetstream/update.mjs.
step("jetstream", () => {
  log(run(process.execPath, [path.join(HERE, "jetstream/update.mjs"), "--out=" + path.join(DIST, "jetstream")]).trim());
});

// ---- the manifest ---------------------------------------------------------

// name and about, read from each adapter's source (importing QuickJS's
// browser build under Node is not worth it for two strings).
const about = {};
for (const id of ENGINES) {
  const text = fs.readFileSync(path.join(SRC, "engines", id + ".js"), "utf8");
  const field = (k) => (new RegExp(k + ':\\s*"([^"]*)"').exec(text) || [])[1] || "";
  about[id] = { name: field("name") || id, about: field("about"), optional: /optional:\s*true/.test(text) };
}
const sizeOf = (id) => {
  let n = 0;
  for (const f of [`workers/${id}.js`, WASM[id] ? "wasm/" + WASM[id] : ""]) {
    if (f && fs.existsSync(path.join(DIST, f))) n += fs.statSync(path.join(DIST, f)).size;
  }
  return n;
};
const rev = spawnSync("git", ["rev-parse", "--short", "HEAD"], { cwd: REPO, encoding: "utf8" }).stdout.trim();
const manifest = {
  rev,
  built: new Date().toISOString(),
  engines: ENGINES.map((id) => ({
    id,
    ...(about[id] || { name: id, about: "" }),
    available: !status[id] || status[id].available !== false,
    reason: status[id] ? status[id].reason : undefined,
    size: sizeOf(id),
  })),
};
fs.writeFileSync(path.join(DIST, "engines.json"), JSON.stringify(manifest, null, 2) + "\n");
for (const e of manifest.engines) log(`${e.available ? "  " : "- "}${e.id.padEnd(15)} ${e.available ? (e.size / 1048576).toFixed(2) + " MB" : e.reason}`);

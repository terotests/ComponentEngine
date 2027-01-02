// SPDX-License-Identifier: AGPL-3.0-or-later
//! CEr: the JavaScript evaluator of ComponentEngine
//! (../engine) written again as a strict Rust module (Ranger's
//! docs/plans/PLAN_RUST_SYNTAX.md), beside it.
//!
//! Built in the manner of lib/evgr: one source, compiled by cargo into
//! native code and by `rgrc` into every Ranger target, measured against the
//! Ranger engine on the same scripts (bench/).
//!
//! The pipeline: `lexer` → `parser` (a tree in an arena) → `compiler`
//! (scopes, closures captured into scope objects, bytecode for a stack
//! machine) → `vm` (objects in an arena, reference counted, with a
//! mark-and-sweep collector for cycles,
//! inline caches for property reads and writes). `builtins` / `builtins2`
//! hold the standard library, `regex` a backtracking regular expression
//! engine.

use ranger::prelude::*;

pub mod ast;
pub mod bigint;
pub mod builtins;
pub mod builtins2;
pub mod compiler;
pub mod coroutine;
pub mod dom;
pub mod dynamic;
pub mod esm;
pub mod intl;
pub mod intl_data;
pub mod jsstr;
pub mod lexer;
pub mod normalize;
pub mod num;
pub mod ops;
pub mod parser;
pub mod pcomp;
pub mod prelude;
pub mod proxy;
pub mod regex;
pub mod regs;
pub mod rvm;
pub mod snapshot;
pub mod typed;
pub mod temporal;
pub mod intl_js;
pub mod tz;
#[cfg_attr(not(feature = "tzdata"), path = "tzdata_none.rs")]
pub mod tzdata;
pub mod uninorm;
pub mod uniprops;
pub mod unit;
pub mod value;
pub mod vm;
pub mod wasm;
/// WebAssembly's decoder, compiler and interpreter (wasmx.rs) and its
/// numeric instructions (wasm_num.rs): Rust and C++
#[ranger::target(rust, cpp)]
pub mod wasm_num {
    include!("wasm_num.rs");
}
#[ranger::target(rust, cpp)]
pub mod wasmx {
    include!("wasmx.rs");
}
/// a HashMap with a cheaper hash for the Map / Set index (fxmap.rs):
/// Rust only, the other targets keep their maps
#[ranger::target(rust)]
pub mod fxmap {
    include!("fxmap.rs");
}
/// an object's elements with an O(1) shift (evec.rs): Rust only, the other
/// targets keep their arrays
#[ranger::target(rust)]
pub mod evec {
    include!("evec.rs");
}
/// an object's property values past slot 1 as a thin vector (svec.rs):
/// Rust only, the other targets keep their arrays
#[ranger::target(rust)]
pub mod svec {
    include!("svec.rs");
}

/// the shortest digits of a double (Ryu: d2s.rs) for Number::toString:
/// Rust only, the other targets keep their printers
#[ranger::target(rust)]
pub mod d2s {
    include!("d2s.rs");
}

/// the baseline JIT (wjit.rs): Rust only
#[ranger::target(rust)]
pub mod wjit {
    include!("wjit.rs");
}

/// the native JIT of the C++ build (njit.rs, x86-64 / AArch64 machine
/// code; its C++ runtime is written into the generated file)
#[cfg(any())]
pub mod njit;

use value::*;
use vm::*;

pub struct Engine {
    pub vm: Vm,
    /// the last script's error, empty when it ran to the end
    pub error: String,
    /// `eval` runs each script from its unit's text (unit.rs), as a host
    /// with a code cache does: the tests check the text loses nothing
    pub through_text: bool,
    /// `eval` compiles a big script's functions at their first call
    /// (Vm.lazy_toks, Vm.lazy_src; a syntax error inside one is then
    /// thrown at that call). For scripts that run once and call few of
    /// their functions, as a page's do; off for code that is kept (a
    /// snapshot, a unit).
    pub lazy_scripts: bool,
}

impl Engine {
    /// An engine; its scripts compile with pcomp.rs (`new_with`).
    pub fn new() -> Engine {
        Engine::new_with(true)
    }

    /// An engine whose scripts, its prelude too, compile with pcomp.rs
    /// (`pcomp`) or with the parser and the tree compiler.
    pub fn new_with(pcomp: bool) -> Engine {
        let mut vm = Vm::new();
        vm.pcomp = pcomp;
        vm.setup();
        let mut e = Engine { vm: vm, error: String::new(), through_text: false, lazy_scripts: false };
        // the built-ins written in JavaScript
        e.eval(prelude::PRELUDE);
        if !e.error.is_empty() {
            e.vm.out.push(format!("prelude: {}", e.error));
        } else {
            e.vm.out.clear();
        }
        e.vm.prelude_protos = e.vm.protos.len() as int;
        e.error = String::new();
        e
    }

    /// The engine's whole state as text (snapshot.rs), for `from_snapshot`;
    /// "" while a script runs.
    pub fn snapshot(&self) -> String {
        snapshot::snapshot(&self.vm)
    }

    /// An engine in the state a snapshot's text holds, as if the scripts
    /// run before it was taken had run in it; when the text is not a
    /// snapshot, a new engine with `error` set.
    pub fn from_snapshot(text: &str) -> Engine {
        let mut vm = Vm::new();
        if !snapshot::restore(&mut vm, text) {
            let mut e = Engine::new();
            e.error = String::from("not a snapshot");
            return e;
        }
        Engine { vm: vm, error: String::new(), through_text: false, lazy_scripts: false }
    }

    /// Echo `print` / `console.log` lines to stdout as they come.
    pub fn set_echo(&mut self, on: bool) {
        self.vm.echo = on;
    }

    /// Date's local time zone, an IANA name ("Europe/Helsinki"): UTC until
    /// set. False, and the zone kept, for a name the database does not have
    /// (without the `tzdata` feature only UTC is known).
    pub fn set_time_zone(&mut self, name: &str) -> bool {
        self.vm.set_time_zone(name)
    }

    /// the local time zone's name
    pub fn time_zone(&self) -> String {
        self.vm.time_zone()
    }

    /// Runs a script; answers the value of its last expression statement
    /// as a string, or the uncaught exception (`Uncaught TypeError: …`).
    pub fn eval(&mut self, src: &str) -> String {
        let entry = self.program_of(src);
        if entry < 0 {
            return self.error.clone();
        }
        self.run_entry(entry)
    }

    /// `src` compiled into this engine: its program's proto, or -1 and
    /// `error`.
    fn program_of(&mut self, src: &str) -> int {
        if self.vm.pcomp && !self.through_text {
            // straight into the engine: no unit to link
            self.error = String::new();
            let lt = if self.lazy_scripts { self.vm.lazy_toks_for(src) } else { 0 };
            let (entry, error) = self.vm.pcomp_program(src, false, false, lt);
            self.error = error;
            return entry;
        }
        let u = self.unit_of(src);
        if !self.error.is_empty() {
            return -1;
        }
        if u.entry < 0 {
            self.error = String::from("SyntaxError");
            return -1;
        }
        unit::link(&mut self.vm, u)
    }

    /// `compile`, and with `through_text` the unit as a host would keep
    /// and read it.
    fn unit_of(&mut self, src: &str) -> unit::Unit {
        let lt = if self.lazy_scripts { self.vm.lazy_toks_for(src) } else { 0 };
        let u = self.compile_with(src, lt);
        if !self.error.is_empty() || !self.through_text {
            return u;
        }
        let t = unit::encode(&u, src);
        if t.is_empty() {
            return u;
        }
        let back = unit::decode(t.as_str(), src);
        if back.entry < 0 {
            self.error = String::from("internal: a unit's text did not read back");
        }
        back
    }

    /// A script parsed and compiled, not run: a unit (unit.rs) the host may
    /// keep as text (unit::encode) and run later (`run`), in this engine
    /// or another. Sets `error` when the script is not one.
    pub fn compile(&mut self, src: &str) -> unit::Unit {
        self.compile_with(src, 0)
    }

    /// `compile`; functions of `lazy_toks` tokens or more at their first
    /// call (0: none).
    fn compile_with(&mut self, src: &str, lazy_toks: int) -> unit::Unit {
        self.error = String::new();
        if self.vm.pcomp {
            let u = pcomp::compile_unit_lazy(src, lazy_toks);
            if !u.error.is_empty() {
                self.error = u.error.clone();
            }
            return u;
        }
        let mut p = parser::Parser::new(src);
        let root = p.parse_program();
        if !p.error.is_empty() {
            self.error = p.error.clone();
            return unit::Unit::new();
        }
        let u = unit::compile(p.ast, root);
        if !u.error.is_empty() {
            self.error = u.error.clone();
        }
        u
    }

    /// Runs a compiled script, as `eval` runs one.
    pub fn run(&mut self, u: unit::Unit) -> String {
        self.error = String::new();
        if u.entry < 0 {
            self.error = String::from("SyntaxError");
            return self.error.clone();
        }
        let entry = unit::link(&mut self.vm, u);
        self.run_entry(entry)
    }

    fn run_entry(&mut self, entry: int) -> String {
        let began = self.vm.begin_call(false);
        let r = self.run_val(entry);
        if self.vm.throwing {
            self.vm.end_call(began);
            return self.uncaught();
        }
        // the completion value lives through the jobs: a reclaim there
        // must not free it
        self.vm.temp_roots.push(r);
        self.vm.run_jobs();
        self.vm.temp_roots.pop();
        self.vm.end_call(began);
        if self.vm.terminated && !self.vm.throwing {
            self.vm.terminate();
        }
        if self.vm.throwing {
            return self.uncaught();
        }
        self.vm.display(&r)
    }

    /// The longest one call into the engine (`run`, `eval`, `call`) may
    /// run, in ms; 0: no limit (the default). Past it the script stops
    /// wherever it is: `Uncaught Error: script time limit exceeded`, no
    /// catch or finally runs (Vm::set_time_limit).
    pub fn set_time_limit(&mut self, ms: double) {
        self.vm.set_time_limit(ms);
    }

    /// The last call was stopped by the time limit (or the heap limit:
    /// heap_exceeded).
    pub fn timed_out(&self) -> bool {
        self.vm.terminated
    }

    /// The most memory this engine may hold, in bytes; 0: no limit (the
    /// default). Measured with the host's probe (builtins::set_mem_probe,
    /// a counting allocator): what the probe grew by during this engine's
    /// calls. Past it the script stops as at the time limit: `Uncaught
    /// Error: script heap limit exceeded`, no catch or finally runs. Without
    /// a probe nothing is measured.
    pub fn set_heap_limit(&mut self, bytes: double) {
        self.vm.set_heap_limit(bytes);
    }

    /// The last call was stopped by the heap limit.
    pub fn heap_exceeded(&self) -> bool {
        self.vm.terminated && self.vm.heap_over
    }

    /// The memory this engine's calls took and kept, by the probe.
    pub fn heap_used(&self) -> double {
        self.vm.heap_used()
    }

    fn run_val(&mut self, entry: int) -> Val {
        let fp = self.vm.function_proto;
        let f = self.vm.alloc(C_FUNCTION, fp);
        self.vm.objs[f as usize].func = entry as i32;
        let g = Val::Obj(self.vm.global);
        self.vm.run_program(Val::Obj(f), g)
    }

    /// Runs a script and answers its completion value with its type, as
    /// the conformance harness compares it: `n:<number>`, `s:<string>`,
    /// `b:true`, `u` (undefined), `l` (null), `o:<class>`, or
    /// `t:<exception>` when it threw.
    pub fn eval_typed(&mut self, src: &str) -> String {
        let entry = self.program_of(src);
        if entry < 0 {
            return format!("t:{}", self.error);
        }
        let began = self.vm.begin_call(false);
        let r = self.run_val(entry);
        if self.vm.throwing {
            self.vm.end_call(began);
            let u = self.uncaught();
            return format!("t:{}", u);
        }
        self.vm.temp_roots.push(r);
        self.vm.run_jobs();
        self.vm.temp_roots.pop();
        self.vm.end_call(began);
        match (&r).kind() {
            VK::Undef => String::from("u"),
            VK::Null => String::from("l"),
            VK::Bool(b) => format!("b:{}", b),
            VK::Num(n) => {
                if n == 0.0 && 1.0 / n < 0.0 {
                    String::from("n:-0")
                } else {
                    format!("n:{}", num::number_to_string(n))
                }
            }
            VK::Str(s) => format!("s:{}", self.vm.sref(s)),
            VK::Obj(o) => format!("o:{}", self.vm.objs[o as usize].class),
            VK::Big(_) => format!("o:{}", C_BIGINT),
        }
    }

    fn uncaught(&mut self) -> String {
        let e = self.vm.exc.clone();
        self.vm.throwing = false;
        self.vm.exc = Val::Undef();
        self.vm.stack.clear();
        self.vm.frames.clear();
        self.vm.handlers.clear();
        self.vm.native_depth = 0;
        let s = self.vm.display(&e);
        self.error = format!("Uncaught {}", s);
        self.error.clone()
    }

    /// Global `name` set to the string `value`, as `name = "..."` would,
    /// with no source text to lex: a host's long text (a page's 4 MB style
    /// sheet took the lexer 2 s as a string literal).
    pub fn set_string(&mut self, name: &str, value: &str) {
        let a = self.vm.intern(name);
        let g = self.vm.global;
        let v = self.vm.str_val(value);
        self.vm.set_obj(g, a, v);
    }

    /// Calls a global function by name with no arguments; its result as a
    /// string.
    pub fn call(&mut self, name: &str) -> String {
        let a = self.vm.intern(name);
        let g = self.vm.global;
        let f = self.vm.get_obj(g, a, &Val::Obj(g));
        let began = self.vm.begin_call(false);
        let r = self.vm.call_top(f, Val::Undef(), Vec::new());
        if self.vm.throwing {
            self.vm.end_call(began);
            return self.uncaught();
        }
        // the jobs' frames are safe points: the result is held through them
        self.vm.temp_roots.push(r.clone());
        self.vm.run_jobs();
        self.vm.temp_roots.pop();
        self.vm.end_call(began);
        if self.vm.terminated {
            if !self.vm.throwing {
                self.vm.terminate();
            }
            return self.uncaught();
        }
        self.vm.display(&r)
    }

    pub fn output_count(&self) -> int {
        self.vm.out.len() as int
    }

    pub fn output_at(&self, i: int) -> String {
        self.vm.out[i as usize].clone()
    }

    pub fn clear_output(&mut self) {
        self.vm.out = Vec::new();
    }

    /// The collected lines joined with newlines.
    pub fn output(&self) -> String {
        self.vm.out.join("\n")
    }

    pub fn gc_runs(&self) -> int {
        self.vm.gc_runs
    }

    pub fn heap_size(&self) -> int {
        (self.vm.objs.len() - self.vm.free_list.len()) as int
    }
}

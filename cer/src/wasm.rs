// SPDX-License-Identifier: AGPL-3.0-or-later
//! WebAssembly for the scripts: the store the `WebAssembly` namespace
//! works on (modules, instances, memories, tables, globals, functions),
//! held by the Vm. The decoder, the compiler to the interpreter's code and
//! the interpreter are in wasmx.rs, built for Rust and C++ only; the other
//! Ranger targets answer that WebAssembly is not there (`wasm_call`).
//!
//! Every object of the store is an index. A JS object of the namespace
//! (WebAssembly.Module, Instance, Memory, Table, Global) is made by the
//! prelude and keeps its index; an exported function is a native function
//! (NF_WASM_FN) whose `pos` is its index in `funcs`. Nothing is freed
//! while the Vm lives (a Worker or a page's realm ends with its Vm).

use ranger::prelude::*;

use crate::value::*;
use crate::vm::*;
use std::collections::HashMap;

/// `__wasm(op, …)`: the prelude's one native for the namespace
pub const NF_WASM: int = 1980;
/// an exported function (pos: its index in WStore.funcs)
pub const NF_WASM_FN: int = 1981;

/// A function type: params and results as value type codes (0x7F i32,
/// 0x7E i64, 0x7D f32, 0x7C f64, 0x70 funcref, 0x6F externref).
#[derive(Clone)]
pub struct WType {
    pub params: Vec<int>,
    pub results: Vec<int>,
}

#[derive(Clone)]
pub struct WImport {
    pub module: String,
    pub name: String,
    /// 0 func, 1 table, 2 memory, 3 global
    pub kind: int,
    /// func: type index; table: element type; global: value type
    pub idx: int,
    pub min: int,
    /// -1 none
    pub max: int,
    /// global: mutable
    pub mutable: bool,
}

#[derive(Clone)]
pub struct WExport {
    pub name: String,
    pub kind: int,
    pub idx: int,
}

/// An element segment: mode 0 active, 1 passive, 2 declarative; its
/// items as function indexes (-1 a null) or, with `exprs`, the byte
/// positions of their constant expressions.
#[derive(Clone)]
pub struct WElem {
    pub mode: int,
    pub table: int,
    /// active: where its offset expression starts
    pub offset: int,
    pub funcs: Vec<int>,
    pub exprs: Vec<int>,
    pub reftype: int,
}

#[derive(Clone)]
pub struct WData {
    /// 0 active, 1 passive
    pub mode: int,
    pub offset: int,
    pub start: int,
    pub len: int,
}

/// A decoded module: its bytes and where its parts are in them.
pub struct WModule {
    pub bytes: Vec<u8>,
    pub types: Vec<WType>,
    /// WStore.sigs index of each type
    pub sigs: Vec<int>,
    pub imports: Vec<WImport>,
    /// every function's type index, the imported ones first
    pub ftypes: Vec<int>,
    pub nfimp: int,
    /// the defined functions' bodies: where each starts and ends
    pub body_at: Vec<int>,
    pub body_end: Vec<int>,
    /// tables: element type, min, max (-1 none); the imported ones first
    pub ttypes: Vec<int>,
    pub tmin: Vec<int>,
    pub tmax: Vec<int>,
    pub ntimp: int,
    /// memory: -1 none, 0 defined, 1 imported
    pub mem_kind: int,
    pub mem_min: int,
    pub mem_max: int,
    /// globals: value type, mutable, init expression position (imported first)
    pub gtypes: Vec<int>,
    pub gmut: Vec<bool>,
    pub ginit: Vec<int>,
    pub ngimp: int,
    pub exports: Vec<WExport>,
    pub start: int,
    pub elems: Vec<WElem>,
    pub datas: Vec<WData>,
    /// custom sections: name, start, length
    pub cnames: Vec<String>,
    pub cat: Vec<int>,
    pub clen: Vec<int>,
    /// the functions ref.func names outside function bodies (declared)
    pub declared: Vec<bool>,
}

/// An instance: how its module's indexes map to the store, and its
/// compiled code.
pub struct WInst {
    pub module: int,
    /// function index to WStore.funcs
    pub fmap: Vec<int>,
    /// global index to WStore.gvals
    pub gmap: Vec<int>,
    /// table index to WStore.tables
    pub tmap: Vec<int>,
    /// WStore.mems index, -1 none
    pub mem: int,
    /// the interpreter's code of the functions compiled so far
    pub code: Vec<int>,
    pub kpool: Vec<double>,
    /// defined function index to its entry in `code`, -1 not compiled
    pub fentry: Vec<int>,
    pub data_dropped: Vec<bool>,
    /// element segments as WStore.funcs indexes (-1 null); dropped: empty
    pub elems: Vec<Vec<int>>,
    /// exported functions made so far, by function index (WStore.funcs)
    pub exports_obj: int,
}

/// A function in the store: a defined one of an instance, or a host
/// (script) function an instance imported.
#[derive(Clone)]
pub struct WFunc {
    /// the instance, -1 a host function
    pub inst: int,
    /// the function index in the instance's module
    pub idx: int,
    pub sig: int,
    /// a host function: its slot in the keep array
    pub host: int,
    /// the JS function made for it, -1 none yet (its slot in the keep array)
    pub obj: int,
}

pub struct WTable {
    /// WStore.funcs indexes + 1 (0 null) for funcref; keep slots + 1 for externref
    pub elems: Vec<int>,
    pub max: int,
    pub reftype: int,
}

pub struct WMem {
    /// the ArrayBuffer holding the bytes (keep slot of it)
    pub buf_slot: int,
    pub max: int,
    pub shared: bool,
}

pub struct WStore {
    pub modules: Vec<WModule>,
    pub insts: Vec<WInst>,
    pub funcs: Vec<WFunc>,
    pub tables: Vec<WTable>,
    pub mems: Vec<WMem>,
    /// every global's value (bits in a double), and its type and mutability
    pub gvals: Vec<double>,
    pub gtypes: Vec<int>,
    pub gmuts: Vec<bool>,
    /// function types by their text ("7f7f:7f"), and each one's params / results
    pub sig_ids: HashMap<String, int>,
    pub sig_params: Vec<Vec<int>>,
    pub sig_results: Vec<Vec<int>>,
    /// an array (in Vm.roots) holding the store's script values
    pub keep: int,
    pub nkeep: int,
    /// error prototypes: CompileError, LinkError, RuntimeError
    pub compile_error: int,
    pub link_error: int,
    pub runtime_error: int,
    /// the interpreter's value stack and call frames, shared by nested runs
    pub stack: Vec<double>,
    pub frames: Vec<int>,
    /// frames deep in nested runs (host calls into wasm again)
    pub depth: int,
    /// a trap's message, "" none
    pub trap: String,
}

impl WStore {
    pub fn new() -> WStore {
        WStore {
            modules: Vec::new(),
            insts: Vec::new(),
            funcs: Vec::new(),
            tables: Vec::new(),
            mems: Vec::new(),
            gvals: Vec::new(),
            gtypes: Vec::new(),
            gmuts: Vec::new(),
            sig_ids: HashMap::new(),
            sig_params: Vec::new(),
            sig_results: Vec::new(),
            keep: -1,
            nkeep: 0,
            compile_error: -1,
            link_error: -1,
            runtime_error: -1,
            stack: Vec::new(),
            frames: Vec::new(),
            depth: 0,
            trap: String::new(),
        }
    }
}

impl Vm {
    /// `__wasm(op, …)` and an exported function's call (NF_WASM_FN).
    pub fn call_native_wasm(&mut self, id: int, fobj: int, args: &Vec<Val>) -> Val {
        wasm_call(self, id, fobj, args)
    }

    /// Registers `__wasm` on the global object (the prelude takes it).
    pub fn setup_wasm(&mut self) {
        let g = self.global;
        self.method(g, "__wasm", NF_WASM, 6);
    }
}

#[ranger::target(rust, cpp)]
fn wasm_call(vm: &mut Vm, id: int, fobj: int, args: &Vec<Val>) -> Val {
    crate::wasmx::native(vm, id, fobj, args)
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn wasm_call(vm: &mut Vm, id: int, _fobj: int, args: &Vec<Val>) -> Val {
    // op 99: is WebAssembly there
    if id == NF_WASM && !args.is_empty() {
        if let Some(n) = args[0].as_num() {
            if n == 99.0 {
                return Val::Bool(false);
            }
        }
    }
    vm.throw_type("WebAssembly is not supported in this build");
    Val::Undef()
}

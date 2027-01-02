// SPDX-License-Identifier: AGPL-3.0-or-later
//! A heap snapshot: an idle engine's whole state (objects, compiled code,
//! atoms, symbols, pending promise jobs) as text, and an engine made from
//! it. A host that sets up the same realm again and again (the built-ins,
//! a library, a page's document and style sheets) keeps the realm once and
//! starts each later one from it instead of running the setup again.
//!
//! Not kept, as they are caches the engine fills again when asked: the
//! decoded Unicode and Intl tables, the string unit caches. Compiled
//! regular expressions are compiled again from their source and flags.
//!
//! The text is unit.rs's: numbers as 5-bit digits, strings once each in a
//! table that values name by index.

use ranger::prelude::*;
use std::collections::HashMap;
use std::rc::Rc;

use crate::jsstr;
use crate::num::*;
use crate::unit::*;
use crate::value::*;
use crate::vm::*;

/// Bumped when the text or what it holds changes.
pub const SNAPSHOT_FORMAT: int = 4;

struct Strings {
    /// by handle: a text many values share (a program's source, which
    /// every function of it holds) is hashed once
    by_handle: HashMap<int, int>,
    index: HashMap<String, int>,
    list: Vec<String>,
}

impl Strings {
    fn id_of(&mut self, vm: &Vm, h: int) -> int {
        match self.by_handle.get(&h) {
            Some(i) => *i,
            None => {
                let i = self.id(vm.sref(h));
                self.by_handle.insert(h, i);
                i
            }
        }
    }

    fn id(&mut self, s: &str) -> int {
        match self.index.get(s) {
            Some(i) => *i,
            None => {
                let i = self.list.len() as int;
                self.list.push(String::from(s));
                self.index.insert(String::from(s), i);
                i
            }
        }
    }
}

fn put_val(out: &mut String, st: &mut Strings, vm: &Vm, v: &Val) {
    match v.kind() {
        VK::Undef => put_num(out, 0),
        VK::Null => put_num(out, 1),
        VK::Bool(b) => put_num(out, if b { 3 } else { 2 }),
        VK::Num(x) => put_number(out, x),
        VK::Str(s) => {
            put_num(out, 5);
            put_num(out, st.id_of(vm, s));
        }
        VK::Obj(o) => {
            put_num(out, 6);
            put_num(out, o);
        }
        VK::Big(n) => {
            put_num(out, 8);
            put_num(out, n as int);
        }
    }
}

/// A number: 7 and the integer for a small whole one (one `int` holds on
/// every target: Ranger's C++ has 32 bits), else 4 and its text.
fn put_number(out: &mut String, x: double) {
    if x == x && x >= -2147483647.0 && x <= 2147483647.0 && x == x.floor() && !(x == 0.0 && 1.0 / x < 0.0) {
        put_num(out, 7);
        put_num(out, x as int);
    } else {
        put_num(out, 4);
        put_double(out, x);
    }
}

fn get_val(r: &mut Reader, strs: &Vec<Val>) -> Val {
    let t = r.num();
    if t == 0 {
        Val::Undef()
    } else if t == 1 {
        Val::Null()
    } else if t == 2 {
        Val::Bool(false)
    } else if t == 3 {
        Val::Bool(true)
    } else if t == 4 {
        Val::Num(string_to_number(r.string().as_str()))
    } else if t == 5 {
        let i = r.num();
        if i < 0 || i >= strs.len() as int {
            r.bad = true;
            return Val::Undef();
        }
        strs[i as usize].clone()
    } else if t == 6 {
        // whether the object exists is checked once every object is back
        // (in_objs); a number that is no index at all is refused here
        let o = r.num();
        if o < 0 || o > 0xFFFF_FFFF {
            r.bad = true;
            return Val::Undef();
        }
        Val::Obj(o)
    } else if t == 7 {
        Val::Num(r.num() as double)
    } else if t == 8 {
        Val::Big((r.num() as double) + 0.0)
    } else {
        r.bad = true;
        Val::Undef()
    }
}

/// A map's keys in the order of their values (object or symbol handles:
/// BigInts, the symbol registry), so that the same state gives the same
/// text whatever order the hash map keeps.
fn keys_by_value_str(m: &HashMap<String, int>) -> Vec<String> {
    let mut by_v: HashMap<int, String> = HashMap::new();
    let mut vs: Vec<int> = Vec::new();
    for (k, v) in m.iter() {
        by_v.insert(*v, k.clone());
        vs.push(*v);
    }
    let mut out: Vec<String> = Vec::new();
    if by_v.len() != m.len() {
        // two keys with one value: keep the hash map's order
        for (k, _v) in m.iter() {
            out.push(k.clone());
        }
        return out;
    }
    vs.sort();
    for v in vs.iter() {
        match by_v.get(v) {
            Some(k) => out.push(k.clone()),
            None => {}
        }
    }
    out
}

fn put_ints(out: &mut String, v: &Vec<int>) {
    put_num(out, v.len() as int);
    for x in v.iter() {
        put_num(out, *x);
    }
}

fn get_ints(r: &mut Reader) -> Vec<int> {
    let n = r.num();
    let mut v: Vec<int> = Vec::new();
    let mut i: int = 0;
    while i < n && !r.bad {
        v.push(r.num());
        i += 1;
    }
    v
}

fn put_vals(out: &mut String, st: &mut Strings, vm: &Vm, v: &Vec<Val>) {
    put_num(out, v.len() as int);
    for x in v.iter() {
        put_val(out, st, vm, x);
    }
}

fn get_vals(r: &mut Reader, strs: &Vec<Val>) -> Vec<Val> {
    let n = r.num();
    let mut v: Vec<Val> = Vec::new();
    let mut i: int = 0;
    while i < n && !r.bad {
        v.push(get_val(r, strs));
        i += 1;
    }
    v
}

fn get_str(r: &mut Reader, texts: &Vec<Rc<String>>) -> String {
    let k = r.num();
    if k < 0 || k >= texts.len() as int {
        r.bad = true;
        return String::new();
    }
    texts[k as usize].as_str().to_string()
}

fn in_objs(v: &Val, no: int) -> bool {
    if let Some(o) = v.as_obj() { o >= 0 && o < no } else { true }
}

/// The engine's state as text; "" when it is not idle (a script running,
/// an exception pending), which a snapshot cannot hold.
pub fn snapshot(vm: &Vm) -> String {
    // idle, or stopped where a slice ran out (Engine::set_slice): then the
    // frames, the stack and the handlers are written too
    let idle = vm.stack.is_empty() && vm.frames.is_empty() && vm.handlers.is_empty();
    // WebAssembly modules and instances are not written: refuse once there are any
    if !(idle || vm.suspended) || vm.throwing || vm.native_depth != 0 || !vm.temp_roots.is_empty() || !vm.wasm.modules.is_empty() {
        return String::new();
    }
    let mut st = Strings { by_handle: HashMap::new(), index: HashMap::new(), list: Vec::new() };
    let mut b = String::new();
    put_num(&mut b, vm.atom_names.len() as int);
    for a in vm.atom_names.iter() {
        put_num(&mut b, st.id(a.as_str()));
    }
    // by atom, so that the same state gives the same text
    put_num(&mut b, vm.symbol_atoms.len() as int);
    let mut a: int = 0;
    let na = vm.atom_names.len() as int;
    while a < na {
        match vm.symbol_atoms.get(&a) {
            Some(v) => {
                put_num(&mut b, a);
                put_num(&mut b, *v);
            }
            None => {}
        }
        a += 1;
    }
    // the compiled code
    put_num(&mut b, vm.protos.len() as int);
    for p in vm.protos.iter() {
        put_num(&mut b, st.id(p.name.as_str()));
        put_num(&mut b, p.length);
        put_num(&mut b, p.nparams);
        put_num(&mut b, p.nslots);
        put_num(&mut b, p.env_size);
        put_num(&mut b, p.rest);
        let mut flags: int = 0;
        let fl = vec![p.uses_args, p.arrow, p.strict, p.class_ctor, p.derived, p.method, p.getter_setter, p.generator, p.is_async, p.lexical_ctor, p.lazy != 0];
        let mut bit: int = 1;
        for f in fl.iter() {
            if *f {
                flags += bit;
            }
            bit = bit * 2;
        }
        put_num(&mut b, flags);
        put_val(&mut b, &mut st, vm, &p.src);
        put_num(&mut b, p.src_start);
        put_num(&mut b, p.src_end);
        if p.lazy != 0 {
            put_num(&mut b, p.lazy);
            put_num(&mut b, p.lazy_at);
            put_num(&mut b, st.id(p.lazy_desc.as_str()));
        }
        put_vals(&mut b, &mut st, vm, &p.consts);
        let ops = proto_ops(p);
        put_num(&mut b, ops.len() as int);
        for op in ops.iter() {
            put_num(&mut b, (op.code as int));
            put_num(&mut b, (op.a as int));
            put_num(&mut b, (op.b as int));
        }
    }
    // the objects
    put_num(&mut b, vm.objs.len() as int);
    for o in vm.objs.iter() {
        if o.free {
            put_num(&mut b, -1);
            continue;
        }
        put_num(&mut b, o.class as int);
        put_num(&mut b, o.proto as int);
        // a dictionary's tombstones (Vm::remove_own) are left out
        let mut keys = vm.shape_keys(o.shape as int);
        let mut vals = o.slots();
        let mut attrs = vm.shape_attrs(o.shape as int);
        if vm.shapes[o.shape as usize].ndead > 0 {
            let tomb = vm.atom_lookup(TOMB_NAME);
            let mut k2: Vec<int> = Vec::new();
            let mut v2: Vec<Val> = Vec::new();
            let mut a2: Vec<int> = Vec::new();
            let mut j: usize = 0;
            while j < keys.len() {
                if keys[j] != tomb {
                    k2.push(keys[j]);
                    v2.push(vals[j].clone());
                    a2.push(attrs[j]);
                }
                j += 1;
            }
            keys = k2;
            vals = v2;
            attrs = a2;
        }
        put_ints(&mut b, &keys);
        put_vals(&mut b, &mut st, vm, &vals);
        put_ints(&mut b, &attrs);
        put_vals(&mut b, &mut st, vm, &vm.evecs[o.elems as usize].v);
        let cold = &vm.colds[o.cold as usize];
        put_vals(&mut b, &mut st, vm, &cold.elems2);
        if o.class == C_ARRAYBUFFER && (cold.home < 0 || cold.home == crate::typed::TK_BYTES) {
            // a buffer's bytes, each a number as an element would be
            put_num(&mut b, cold.bytes.len() as int);
            for x in cold.bytes.iter() {
                put_number(&mut b, *x as double);
            }
        } else {
            put_num(&mut b, cold.nums.len() as int);
            for x in cold.nums.iter() {
                put_number(&mut b, *x);
            }
        }
        put_num(&mut b, o.func as int);
        put_num(&mut b, o.env as int);
        put_val(&mut b, &mut st, vm, &cold.prim);
        put_num(&mut b, cold.home);
        put_num(&mut b, o.pos as int);
        if o.class == C_ITER && (o.pos & 3) == 3 {
            // a for-in walking a shape (Vm::for_in_iter): shapes are made
            // again on restore, so the keys it has left go in the text
            put_ints(&mut b, &for_in_rest(vm, o.env as int, o.func as int, (o.pos >> 2) as int));
        }
        put_num(&mut b, if o.extensible { 1 } else { 0 });
        // a Map's or Set's index (by map_key) is kept; an object's is
        // made again from its keys
        if o.class == C_MAP || o.class == C_SET {
            // in key order: a hash map's order changes from map to map,
            // and the same state must give the same text
            // by entry: each key has its own (value.rs Cold::index)
            let mut ents: Vec<int> = Vec::new();
            let mut by_ent: HashMap<int, int> = HashMap::new();
            for (k, v) in cold.index.iter() {
                ents.push(*v);
                by_ent.insert(*v, *k);
            }
            put_num(&mut b, ents.len() as int);
            if by_ent.len() != ents.len() {
                // two keys on one entry: the hash map's order
                for (k, v) in cold.index.iter() {
                    put_num(&mut b, *k);
                    put_num(&mut b, *v);
                }
            } else {
                ents.sort();
                for v in ents.iter() {
                    put_num(&mut b, *by_ent.get(v).unwrap_or(&0));
                    put_num(&mut b, *v);
                }
            }
            put_ints(&mut b, &cold.marks);
        }
        if o.class == C_SARGS {
            // a sloppy function's arguments mapped to its parameters
            // (map_arg / slow_args): which element reads which env slot.
            // Left out, a restored `arguments[1]` no longer followed
            // `b = …` (JSC parameter-scoping.js under the snapshot oracle)
            put_ints(&mut b, &cold.marks);
        }
    }
    put_ints(&mut b, &vm.free_list);
    let ints = vec![
        vm.global,
        vm.object_proto,
        vm.function_proto,
        vm.array_proto,
        vm.string_proto,
        vm.number_proto,
        vm.boolean_proto,
        vm.symbol_proto,
        vm.error_proto,
        vm.type_error_proto,
        vm.range_error_proto,
        vm.reference_error_proto,
        vm.syntax_error_proto,
        vm.regexp_proto,
        vm.date_proto,
        vm.map_proto,
        vm.set_proto,
        vm.iter_proto,
        vm.promise_proto,
        vm.iterator_proto,
        vm.map_iter_proto,
        vm.set_iter_proto,
        vm.string_iter_proto,
        vm.generator_proto,
        vm.generator_function_proto,
        vm.async_function_proto,
        vm.async_generator_proto,
        vm.async_generator_function_proto,
        vm.async_from_sync,
        vm.proxy_hooks,
        vm.thrower,
        vm.tdz_obj,
        vm.bigint_proto,
        vm.array_values_fn,
        vm.alloc_count,
        vm.gc_threshold,
        vm.prelude_protos,
        vm.rng,
        vm.gc_runs,
        if vm.echo { 1 } else { 0 },
        if vm.any_setter { 1 } else { 0 },
        vm.array_generic,
        if vm.idx_protos { 1 } else { 0 },
        if vm.pcomp { 1 } else { 0 },
        vm.priv_seq,
        vm.glex_rec,
        vm.wasm.keep,
        vm.wasm.nkeep,
        vm.wasm.compile_error,
        vm.wasm.link_error,
        vm.wasm.runtime_error,
        vm.wasm_ab_proto,
    ];
    put_ints(&mut b, &ints);
    // the table of large BigInts (objects) by their text
    // (by handle, not in the hash map's order)
    let big = keys_by_value_str(&vm.bigints);
    put_num(&mut b, big.len() as int);
    for k in big.iter() {
        put_num(&mut b, st.id(k.as_str()));
        put_num(&mut b, *vm.bigints.get(k).unwrap_or(&-1));
    }
    put_ints(&mut b, &vm.roots);
    put_num(&mut b, vm.out.len() as int);
    for l in vm.out.iter() {
        put_num(&mut b, st.id(l.as_str()));
    }
    put_ints(&mut b, &vm.symbols);
    let reg = keys_by_value_str(&vm.symbol_registry);
    put_num(&mut b, reg.len() as int);
    for k in reg.iter() {
        put_num(&mut b, st.id(k.as_str()));
        put_num(&mut b, *vm.symbol_registry.get(k).unwrap_or(&-1));
    }
    put_vals(&mut b, &mut st, vm, &vm.pending_jobs());
    put_num(&mut b, vm.del_count);
    // the regular expressions by their cache key ("source/flags"), in order
    let mut keys: Vec<String> = Vec::new();
    let mut i: usize = 0;
    while i < vm.regexes.len() {
        keys.push(String::new());
        i += 1;
    }
    for (k, v) in vm.regex_cache.iter() {
        if *v >= 0 && (*v as usize) < keys.len() {
            keys[*v as usize] = k.clone();
        }
    }
    put_num(&mut b, keys.len() as int);
    for k in keys.iter() {
        if k.is_empty() {
            return String::new();
        }
        put_num(&mut b, st.id(k.as_str()));
    }
    // a suspended script: its stack, frames and handlers
    put_num(&mut b, if vm.suspended { 1 } else { 0 });
    put_vals(&mut b, &mut st, vm, &vm.stack);
    put_num(&mut b, vm.frames.len() as int);
    for f in vm.frames.iter() {
        put_ints(&mut b, &vec![f.proto, f.fobj, f.pc, f.bp, f.env, f.args_obj, if f.construct { 1 } else { 0 }, f.gen, f.ret, f.mv_from, f.mv_to]);
        put_val(&mut b, &mut st, vm, &f.this_val);
        put_val(&mut b, &mut st, vm, &f.new_target);
    }
    put_num(&mut b, vm.handlers.len() as int);
    for h in vm.handlers.iter() {
        put_ints(&mut b, &vec![h.frame, h.catch_pc, h.sp, h.env]);
    }
    put_dom(&mut b, &mut st, vm);
    let mut out = String::new();
    put_num(&mut out, SNAPSHOT_FORMAT);
    put_num(&mut out, st.list.len() as int);
    for s in st.list.iter() {
        put_str(&mut out, s.as_str());
    }
    out.push_str(b.as_str());
    out
}

/// An engine's state from a snapshot's text, into `vm` (a new Vm); false
/// when the text is not one, and `vm` is then not to be used.
pub fn restore(vm: &mut Vm, text: &str) -> bool {
    restore_as(vm, text, true, false)
}

/// restore of a text the engine itself carries (the prelude's): its code
/// is not checked again (unit::code_ok).
pub fn restore_built_in(vm: &mut Vm, text: &str) -> bool {
    restore_as(vm, text, false, false)
}

/// `restore` with `keep_tables`: `vm.objs` and `vm.colds` are emptied and
/// filled again in the room they have, tables a host kept from a dropped
/// engine (Engine::from_snapshot_with).
pub fn restore_with(vm: &mut Vm, text: &str, keep_tables: bool) -> bool {
    restore_as(vm, text, true, keep_tables)
}

/// A table's room for `n` items (a count read from the text). Each item
/// takes at least one character of the text, so a damaged count past what
/// is left does not ask for more memory than the text can fill.
fn room(n: int, r: &Reader) -> usize {
    let left = r.len - r.pos;
    if n <= 0 || left <= 0 {
        return 0;
    }
    if n > left {
        left as usize
    } else {
        n as usize
    }
}

/// restore; `check`: every function's code passes unit::code_ok. The
/// tables are made to their size at once (the counts come first), so a
/// restore does not grow them step by step.
fn restore_as(vm: &mut Vm, text: &str, check: bool, keep_tables: bool) -> bool {
    let mut r = Reader::new(text);
    if r.num() != SNAPSHOT_FORMAT {
        return false;
    }
    let ns = r.num();
    // the snapshot's strings stay (pinned): constants and names mostly
    vm.reset_strs();
    vm.type_vals = Vec::new();
    let mut strs: Vec<Val> = Vec::with_capacity(room(ns, &r));
    let mut texts: Vec<Rc<String>> = Vec::with_capacity(room(ns, &r));
    let mut i: int = 0;
    while i < ns && !r.bad {
        let t = Rc::new(r.string());
        texts.push(t.clone());
        let v = vm.pin_rc(t);
        strs.push(v);
        i += 1;
    }
    vm.tab = Vec::new();
    vm.idx_pending = Vec::new();
    vm.fa_tab = Vec::new();
    vm.atom_hash = Vec::new();
    vm.fa_seen = 0;
    vm.fa_count = 0;
    vm.atom_cache = Vec::new();
    vm.idx_keys = Vec::new();
    vm.idx_vals = Vec::new();
    vm.idx_count = 0;
    vm.idx_seen = 0;
    vm.atom_vals = Vec::new();
    vm.char_vals = Vec::new();
    let na = r.num();
    vm.atom_names = Vec::with_capacity(room(na, &r));
    i = 0;
    while i < na && !r.bad {
        let a = get_str(&mut r, &texts);
        vm.idx_pending.push(i);
        vm.atom_names.push(a);
        i += 1;
    }
    vm.symbol_atoms = HashMap::new();
    vm.atom_kinds = Vec::new();
    vm.tostr_vals = Vec::new();
    vm.a_tostringtag = -1;
    let nsym = r.num();
    i = 0;
    while i < nsym && !r.bad {
        let k = r.num();
        let v = r.num();
        vm.symbol_atoms.insert(k, v);
        i += 1;
    }
    vm.rcode = Vec::new();
    vm.ctab = Vec::new();
    vm.own_tab = Vec::new();
    vm.kvals = Vec::new();
    vm.rtab = Vec::new();
    vm.rpic = Vec::new();
    vm.ic2 = Vec::new();
    vm.mcache = Vec::new();
    vm.pic = Vec::new();
    vm.pic_mega = -1;
    vm.shape_epoch += 1;
    vm.chain_epoch += 1;
    let np = r.num();
    vm.protos = Vec::with_capacity(room(np, &r));
    i = 0;
    while i < np && !r.bad {
        let name = get_str(&mut r, &texts);
        let mut p = Proto::new(name.as_str());
        p.length = r.num();
        p.nparams = r.num();
        p.nslots = r.num();
        p.env_size = r.num();
        p.rest = r.num();
        let flags = r.num();
        p.uses_args = flags % 2 == 1;
        p.arrow = (flags / 2) % 2 == 1;
        p.strict = (flags / 4) % 2 == 1;
        p.class_ctor = (flags / 8) % 2 == 1;
        p.derived = (flags / 16) % 2 == 1;
        p.method = (flags / 32) % 2 == 1;
        p.getter_setter = (flags / 64) % 2 == 1;
        p.generator = (flags / 128) % 2 == 1;
        p.is_async = (flags / 256) % 2 == 1;
        p.lexical_ctor = (flags / 512) % 2 == 1;
        p.src = get_val(&mut r, &strs);
        p.src_start = r.num();
        p.src_end = r.num();
        if (flags / 1024) % 2 == 1 {
            p.lazy = r.num();
            p.lazy_at = r.num();
            p.lazy_desc = get_str(&mut r, &texts);
        }
        p.consts = get_vals(&mut r, &strs);
        let nc = r.num();
        let mut k: int = 0;
        while k < nc && !r.bad {
            let code = r.num();
            let a = r.num();
            let b = r.num();
            p.code.push(Op { code: (code as i32), a: (a as i32), b: (b as i32), c: -1 });
            k += 1;
        }
        if check && !r.bad && !crate::unit::code_ok(&p, na, np) {
            r.bad = true;
        }
        pack_code(&mut p);
        vm.protos.push(p);
        i += 1;
    }
    if keep_tables {
        vm.objs.clear();
        vm.colds.clear();
    } else {
        vm.colds = Vec::new();
    }
    vm.colds.push(Cold::new());
    vm.free_colds = Vec::new();
    vm.evecs = Vec::new();
    vm.evecs.push(elems_of(Vec::new()));
    vm.efree = Vec::new();
    vm.zct = Vec::new();
    vm.freed = Vec::new();
    vm.shapes = Vec::new();
    vm.shapes.push(Shape::new());
    vm.free_shapes = Vec::new();
    vm.t_far = TFar::new();
    let no = r.num();
    if !keep_tables {
        vm.objs = Vec::with_capacity(room(no, &r));
    }
    let mut for_ins: Vec<(int, Vec<int>)> = Vec::new();
    i = 0;
    while i < no && !r.bad {
        let class = r.num();
        if class == -1 {
            let mut o = JsObj::new(C_OBJECT, -1);
            o.free = true;
            vm.objs.push(o);
            i += 1;
            continue;
        }
        let proto = r.num();
        let mut o = JsObj::new(class as i32, proto as i32);
        let keys = get_ints(&mut r);
        let vals = get_vals(&mut r, &strs);
        let attrs = get_ints(&mut r);
        let ev = get_vals(&mut r, &strs);
        if !ev.is_empty() {
            vm.evecs.push(elems_of(ev));
            o.elems = (vm.evecs.len() - 1) as i32;
        }
        let mut cold = Cold::new();
        cold.elems2 = get_vals(&mut r, &strs);
        let mut has_cold = !cold.elems2.is_empty();
        let nn = r.num();
        let mut k: int = 0;
        while k < nn && !r.bad {
            let x = get_val(&mut r, &strs);
            has_cold = true;
            cold.nums.push(if let Some(d) = x.as_num() { d } else { 0.0 });
            k += 1;
        }
        o.func = r.num() as i32;
        o.env = r.num() as i32;
        cold.prim = get_val(&mut r, &strs);
        cold.home = r.num();
        if !cold.prim.is_undef() || cold.home != -1 {
            has_cold = true;
        }
        if class == C_ARRAYBUFFER as int {
            buffer_contents(&mut cold);
        }
        o.pos = r.num() as i32;
        if class == C_ITER as int && (o.pos & 3) == 3 {
            // the keys a shape-walking for-in had left: made a key list
            // below, once every object is back
            let rest = get_ints(&mut r);
            for_ins.push(((vm.objs.len() as int), rest));
        }
        let bits = r.num();
        o.extensible = bits % 2 == 1;
        if class == C_MAP as int || class == C_SET as int {
            let ni = r.num();
            let mut j: int = 0;
            while j < ni && !r.bad {
                let k = r.num();
                let v = r.num();
                cold.index.insert(k, v);
                j += 1;
            }
            cold.marks = get_ints(&mut r);
            has_cold = true;
        }
        if class == C_SARGS as int {
            cold.marks = get_ints(&mut r);
            if !cold.marks.is_empty() {
                has_cold = true;
            }
        }
        if has_cold {
            o.cold = (vm.colds.len() as int) as i32;
            vm.colds.push(cold);
        }
        if keys.len() != vals.len() || keys.len() != attrs.len() {
            r.bad = true;
        }
        vm.objs.push(o);
        if !r.bad {
            // the shape again, from the keys in order
            let oi = (vm.objs.len() as int) - 1;
            let mut j: usize = 0;
            while j < keys.len() {
                // the value straight in: the objects it names may come
                // later, and recount() counts them at the end
                let slot = vm.add_own(oi, keys[j], Val::Undef(), attrs[j]);
                vm.objs[oi as usize].set_slot(slot as usize, vals[j].clone());
                j += 1;
            }
        }
        i += 1;
    }
    // the free list is checked with the rest of the state: until then the
    // key lists below are made at the end of the objects, never in a slot
    // the text names
    let free_list = get_ints(&mut r);
    vm.free_list = Vec::new();
    // each shape-walking for-in iterator becomes one over a key list (as
    // OP_ITER_KEYS makes for any object): env the list, home the object,
    // every key checked against the object, since it may have changed
    let na = vm.atom_names.len() as int;
    for (it, rest) in for_ins.iter() {
        if r.bad {
            break;
        }
        let src = vm.objs[*it as usize].env as int;
        let mut keys: Vec<Val> = Vec::new();
        for a in rest.iter() {
            if *a < 0 || *a >= na {
                r.bad = true;
                break;
            }
            keys.push(vm.atom_val(*a));
        }
        let arr = vm.new_array(keys);
        let ob = &mut vm.objs[*it as usize];
        ob.env = arr as i32;
        ob.func = 0;
        ob.pos = 0;
        let c = vm.cold_id(*it) as usize;
        vm.colds[c].home = if src >= 0 { src } else { -1 };
        vm.colds[c].prim = Val::Undef();
        if src < 0 {
            vm.objs[*it as usize].env = -1;
        }
    }
    vm.free_list = free_list;
    let ints = get_ints(&mut r);
    if ints.len() != 52 {
        return false;
    }
    vm.global = ints[0];
    vm.object_proto = ints[1];
    vm.function_proto = ints[2];
    vm.array_proto = ints[3];
    vm.string_proto = ints[4];
    vm.number_proto = ints[5];
    vm.boolean_proto = ints[6];
    vm.symbol_proto = ints[7];
    vm.error_proto = ints[8];
    vm.type_error_proto = ints[9];
    vm.range_error_proto = ints[10];
    vm.reference_error_proto = ints[11];
    vm.syntax_error_proto = ints[12];
    vm.regexp_proto = ints[13];
    vm.date_proto = ints[14];
    vm.map_proto = ints[15];
    vm.set_proto = ints[16];
    vm.iter_proto = ints[17];
    vm.promise_proto = ints[18];
    vm.iterator_proto = ints[19];
    vm.map_iter_proto = ints[20];
    vm.set_iter_proto = ints[21];
    vm.string_iter_proto = ints[22];
    vm.generator_proto = ints[23];
    vm.generator_function_proto = ints[24];
    vm.async_function_proto = ints[25];
    vm.async_generator_proto = ints[26];
    vm.async_generator_function_proto = ints[27];
    vm.async_from_sync = ints[28];
    vm.proxy_hooks = ints[29];
    vm.thrower = ints[30];
    vm.callee_pair = -1;
    vm.args_shapes = vec![-1, -1];
    vm.regex_shape = -1;
    vm.rx_exec_shape = -1;
    vm.tdz_obj = ints[31];
    vm.bigint_proto = ints[32];
    vm.array_values_fn = ints[33];
    vm.alloc_count = ints[34];
    vm.gc_threshold = ints[35];
    vm.gc_recheck();
    vm.prelude_protos = ints[36];
    vm.rng = ints[37];
    vm.gc_runs = ints[38];
    vm.echo = ints[39] == 1;
    vm.any_setter = ints[40] == 1;
    vm.array_generic = ints[41];
    vm.idx_protos = ints[42] == 1;
    vm.pcomp = ints[43] == 1;
    vm.priv_seq = ints[44];
    vm.glex_rec = ints[45];
    // WebAssembly: only the namespace's setup is kept (modules and instances are not)
    vm.wasm = crate::wasm::WStore::new();
    vm.wasm.keep = ints[46];
    vm.wasm.nkeep = ints[47];
    vm.wasm.compile_error = ints[48];
    vm.wasm.link_error = ints[49];
    vm.wasm.runtime_error = ints[50];
    vm.wasm_ab_proto = ints[51];
    vm.bigints = HashMap::new();
    let nb = r.num();
    i = 0;
    while i < nb && !r.bad {
        let k = get_str(&mut r, &texts);
        let v = r.num();
        vm.bigints.insert(k, v);
        i += 1;
    }
    vm.roots = get_ints(&mut r);
    vm.out = Vec::new();
    let nout = r.num();
    i = 0;
    while i < nout && !r.bad {
        let l = get_str(&mut r, &texts);
        vm.out.push(l);
        i += 1;
    }
    vm.symbols = get_ints(&mut r);
    vm.symbol_registry = HashMap::new();
    let nr = r.num();
    i = 0;
    while i < nr && !r.bad {
        let k = get_str(&mut r, &texts);
        let v = r.num();
        vm.symbol_registry.insert(k, v);
        i += 1;
    }
    vm.jobs = get_vals(&mut r, &strs);
    vm.job_head = 0;
    vm.del_count = r.num();
    vm.regexes = Vec::new();
    vm.regex_cache = HashMap::new();
    vm.regex_shown = Vec::new();
    let nx = r.num();
    i = 0;
    while i < nx && !r.bad {
        let key = get_str(&mut r, &texts);
        // "source/flags": the flags are the letters after the last '/'
        let cs: Vec<char> = key.chars().collect();
        let mut cut = cs.len();
        while cut > 0 && cs[cut - 1] != '/' {
            cut -= 1;
        }
        if cut == 0 {
            r.bad = true;
            break;
        }
        let mut source = String::new();
        let mut flags = String::new();
        let mut j: usize = 0;
        while j < cs.len() {
            if j + 1 < cut {
                source.push(cs[j]);
            } else if j >= cut {
                flags.push(cs[j]);
            }
            j += 1;
        }
        let re = crate::regex::compile(source.as_str(), flags.as_str());
        vm.regexes.push(re);
        vm.regex_cache.insert(key, i);
        i += 1;
    }
    vm.suspended = r.num() == 1;
    vm.stack = get_vals(&mut r, &strs);
    vm.frames = Vec::new();
    let nf = r.num();
    i = 0;
    while i < nf && !r.bad {
        let x = get_ints(&mut r);
        if x.len() != 11 {
            r.bad = true;
            break;
        }
        let this_val = get_val(&mut r, &strs);
        let new_target = get_val(&mut r, &strs);
        vm.frames.push(Frame { proto: x[0], fobj: x[1], pc: x[2], bp: x[3], env: x[4], this_val: this_val, new_target: new_target, args_obj: x[5], construct: x[6] == 1, gen: x[7], ret: x[8], mv_from: x[9], mv_to: x[10] });
        i += 1;
    }
    vm.handlers = Vec::new();
    let nh = r.num();
    i = 0;
    while i < nh && !r.bad {
        let x = get_ints(&mut r);
        if x.len() != 4 {
            r.bad = true;
            break;
        }
        vm.handlers.push(Handler { frame: x[0], catch_pc: x[1], sp: x[2], env: x[3] });
        i += 1;
    }
    get_dom(&mut r, &strs, vm);
    if r.bad || r.pos != r.len || !valid_heap(vm) || !valid_frames(vm) || !valid_dom(vm) {
        return false;
    }
    // the running functions' code unpacked, as a frame push leaves it
    for f in vm.frames.iter() {
        unpack_code(&mut vm.protos[f.proto as usize]);
    }
    vm.find_setters();
    // a Map's or Set's string keys are found by text, made again here
    let mut o: usize = 0;
    while o < vm.objs.len() {
        let class = vm.objs[o].class;
        if class == C_MAP || class == C_SET {
            let c = vm.objs[o].cold as usize;
            let e = vm.objs[o].elems as usize;
            let mut j: usize = 0;
            while j < vm.evecs[e].v.len() && j < vm.colds[c].marks.len() {
                if vm.colds[c].marks[j] == 0 {
                    if let Some(h) = (&vm.evecs[e].v[j]).as_str() {
                        let hash = jsstr::str_hash(vm.sref(h));
                        vm.stab_add(o as int, j as int, hash);
                    }
                }
                j += 1;
            }
        }
        o += 1;
    }
    // a buffer that held a kind's elements which this target keeps as
    // bytes (a snapshot of another target or an older engine): bytes
    let mut ob: usize = 0;
    while ob < vm.objs.len() {
        if !vm.objs[ob].free && vm.objs[ob].class == C_ARRAYBUFFER && vm.objs[ob].cold > 0 {
            let home = vm.colds[vm.objs[ob].cold as usize].home;
            if home >= 0 && home != crate::typed::TK_BYTES && !crate::typed::elem_kind(home) {
                vm.buf_to_bytes(ob as int);
            }
        }
        ob += 1;
    }
    // the counts are not in the text: made again from the heap
    vm.recount();
    true
}

/// An ArrayBuffer's contents as read (in `nums`) moved where `home` says
/// they live: bytes (-1, TK_BYTES; a one-byte kind's elements or bytes four
/// to a number from an older engine made bytes too).
fn buffer_contents(cold: &mut Cold) {
    let home = cold.home;
    if home == crate::typed::TK_OLD_WORDS {
        let mut bs: Vec<u8> = vec![0u8; cold.nums.len() * 4];
        let mut i: usize = 0;
        while i < cold.nums.len() {
            let mut w = cold.nums[i];
            let mut k: usize = 0;
            while k < 4 {
                let q = (w / 256.0).floor();
                bs[i * 4 + k] = (w - q * 256.0) as u8;
                w = q;
                k += 1;
            }
            i += 1;
        }
        cold.bytes = bs;
        cold.nums = Vec::new();
        cold.home = crate::typed::TK_BYTES;
        return;
    }
    if home < 0 || home == crate::typed::TK_BYTES || home <= crate::typed::TK_UINT8C {
        let mut bs: Vec<u8> = vec![0u8; cold.nums.len()];
        let mut i: usize = 0;
        while i < cold.nums.len() {
            // an Int8's -1 is byte 255
            let x = cold.nums[i];
            bs[i] = (if x < 0.0 { x + 256.0 } else { x }) as u8;
            i += 1;
        }
        cold.bytes = bs;
        cold.nums = Vec::new();
        if home >= 0 {
            cold.home = crate::typed::TK_BYTES;
        }
    }
}

/// The keys a shape-walking for-in (Vm::for_in_next) has left from index
/// `i` of shape `sh`: hidden keys, symbols and private names skipped.
fn for_in_rest(vm: &Vm, src: int, i: int, sh: int) -> Vec<int> {
    let mut out: Vec<int> = Vec::new();
    if src < 0 || sh <= 0 || sh >= vm.shapes.len() as int {
        return out;
    }
    let nk = vm.shapes[sh as usize].nkeys;
    let hk = vm.holder(sh);
    let mut k = i;
    while k < nk {
        let a = vm.shapes[hk].keys[k as usize];
        let attr = vm.shapes[hk].attrs[k as usize];
        k += 1;
        if (attr & P_HIDDEN) != 0 || vm.atom_names[a as usize].starts_with('\u{1}') || vm.symbol_atoms.contains_key(&a) {
            continue;
        }
        out.push(a);
    }
    out
}

/// A suspended script's frames name protos, objects and stack places that
/// exist.
fn valid_frames(vm: &Vm) -> bool {
    let np = vm.protos.len() as int;
    let no = vm.objs.len() as int;
    let ns = vm.stack.len() as int;
    if !vm.frames.is_empty() && !vm.suspended {
        return false;
    }
    let mut lens: Vec<int> = Vec::new();
    for f in vm.frames.iter() {
        if f.proto < 0 || f.proto >= np || f.fobj < -1 || f.fobj >= no || f.env < -1 || f.env >= no || f.args_obj < -1 || f.args_obj >= no || f.gen < -1 || f.gen >= no || f.bp < 2 || f.bp > ns || f.pc < 0 {
            return false;
        }
        // the pc on an op of the function, its locals on the stack
        let p = &vm.protos[f.proto as usize];
        let n = proto_ops(p).len() as int;
        if f.pc >= n || f.bp + p.nslots > ns || f.ret < -1 || f.ret >= ns || f.mv_from < -1 || f.mv_from >= ns || f.mv_to < -1 || f.mv_to >= ns {
            return false;
        }
        if !in_objs(&f.this_val, no) || !in_objs(&f.new_target, no) {
            return false;
        }
        lens.push(n);
    }
    for h in vm.handlers.iter() {
        if h.frame < 0 || h.frame >= vm.frames.len() as int || h.sp < 0 || h.sp > ns || h.env < -1 || h.env >= no {
            return false;
        }
        if h.catch_pc < 0 || h.catch_pc >= lens[h.frame as usize] || h.sp < vm.frames[h.frame as usize].bp - 2 {
            return false;
        }
    }
    for v in vm.stack.iter() {
        if !in_objs(v, no) {
            return false;
        }
    }
    true
}

/// Every object and proto index in range: a damaged text must not index
/// past the tables.
fn valid_heap(vm: &Vm) -> bool {
    let no = vm.objs.len() as int;
    let np = vm.protos.len() as int;
    let na = vm.atom_names.len() as int;
    for o in vm.objs.iter() {
        if o.free {
            continue;
        }
        if o.proto < -1 || o.proto >= no as i32 || o.env < -1 || o.env >= no as i32 || vm.colds[o.cold as usize].home < -1 || vm.colds[o.cold as usize].home >= no || !in_objs(&vm.colds[o.cold as usize].prim, no) {
            return false;
        }
        if o.class == C_FUNCTION && (o.func < 0 || o.func >= np as i32) {
            return false;
        }
        for k in vm.shape_keys(o.shape as int).iter() {
            if *k < 0 || *k >= na {
                return false;
            }
        }
        for v in o.slots().iter() {
            if !in_objs(v, no) {
                return false;
            }
        }
        for v in vm.evecs[o.elems as usize].v.iter() {
            if !in_objs(v, no) {
                return false;
            }
        }
        for v in vm.colds[o.cold as usize].elems2.iter() {
            if !in_objs(v, no) {
                return false;
            }
        }
    }
    for p in vm.protos.iter() {
        for c in p.consts.iter() {
            if !in_objs(c, no) {
                return false;
            }
        }
    }
    // the free list names free objects; the roots, the built-in objects,
    // the symbols and the pending jobs live ones
    for f in vm.free_list.iter() {
        if *f < 0 || *f >= no || !vm.objs[*f as usize].free {
            return false;
        }
    }
    let builtins = vec![
        vm.object_proto, vm.function_proto, vm.array_proto, vm.string_proto, vm.number_proto, vm.boolean_proto, vm.symbol_proto,
        vm.error_proto, vm.type_error_proto, vm.range_error_proto, vm.reference_error_proto, vm.syntax_error_proto, vm.regexp_proto,
        vm.date_proto, vm.map_proto, vm.set_proto, vm.iter_proto, vm.promise_proto, vm.iterator_proto, vm.map_iter_proto,
        vm.set_iter_proto, vm.string_iter_proto, vm.generator_proto, vm.generator_function_proto, vm.async_function_proto,
        vm.async_generator_proto, vm.async_generator_function_proto, vm.async_from_sync, vm.proxy_hooks, vm.thrower, vm.tdz_obj,
        vm.bigint_proto, vm.array_values_fn, vm.array_generic,
    ];
    for b in builtins.iter() {
        if *b != -1 && !live_obj(vm, *b) {
            return false;
        }
    }
    if vm.prelude_protos < 0 || vm.prelude_protos > np {
        return false;
    }
    for x in vm.roots.iter() {
        if !live_obj(vm, *x) {
            return false;
        }
    }
    for x in vm.symbols.iter() {
        if !live_obj(vm, *x) {
            return false;
        }
    }
    for (_, x) in vm.symbol_atoms.iter() {
        if !live_obj(vm, *x) {
            return false;
        }
    }
    for (_, x) in vm.symbol_registry.iter() {
        if !live_obj(vm, *x) {
            return false;
        }
    }
    for (_, x) in vm.bigints.iter() {
        if !live_obj(vm, *x) {
            return false;
        }
    }
    for v in vm.jobs.iter() {
        if !in_objs(v, no) {
            return false;
        }
    }
    live_obj(vm, vm.global)
}

/// `o` names an object that is not free.
fn live_obj(vm: &Vm, o: int) -> bool {
    o >= 0 && o < vm.objs.len() as int && !vm.objs[o as usize].free
}

/// The DOM's table (dom.rs): 0 when no DOM uses it.
fn put_dom(b: &mut String, st: &mut Strings, vm: &Vm) {
    let d = &vm.dom;
    if d.maker < 0 {
        put_num(b, 0);
        return;
    }
    put_num(b, 1);
    put_ints(b, &vec![d.maker, d.item, d.none, d.html, d.svg, d.a_style, d.a_disabled, d.a_id, d.slots.len() as int]);
    put_ints(b, &d.odd);
    put_num(b, d.tags.len() as int);
    for t in d.tags.iter() {
        put_ints(b, &vec![t.q, t.l, t.p, t.up, t.ns, t.bits]);
    }
    put_num(b, d.nodes.len() as int);
    for n in d.nodes.iter() {
        put_num(b, n.kind as int);
        if n.kind == 0 {
            continue;
        }
        put_ints(
            b,
            &vec![
                n.obj as int, n.up as int, n.first as int, n.last as int, n.prev as int, n.next as int, n.doc as int, n.host as int, n.shadow as int,
                n.inner as int, n.n as int, n.ver as int, n.kids as int, n.id as int, n.tag as int, n.told as int, if n.manual { 1 } else { 0 },
            ],
        );
        put_val(b, st, vm, &n.data);
        put_num(b, n.an.len() as int);
        let mut i: usize = 0;
        while i < n.an.len() {
            put_num(b, n.an[i] as int);
            put_val(b, st, vm, &n.av[i]);
            i += 1;
        }
    }
}

fn get_dom(r: &mut Reader, strs: &Vec<Val>, vm: &mut Vm) {
    vm.dom = crate::dom::Dom::new();
    if r.num() != 1 {
        return;
    }
    let h = get_ints(r);
    if h.len() != 9 || h[8] < 1 || h[8] > r.len as int {
        r.bad = true;
        return;
    }
    vm.dom.maker = h[0];
    vm.dom.item = h[1];
    vm.dom.none = h[2];
    vm.dom.html = h[3];
    vm.dom.svg = h[4];
    vm.dom.a_style = h[5];
    vm.dom.a_disabled = h[6];
    vm.dom.a_id = h[7];
    let mut i: int = 0;
    while i < h[8] {
        vm.dom.slots.push(-1);
        i += 1;
    }
    vm.dom.odd = get_ints(r);
    let nt = r.num();
    i = 0;
    while i < nt && !r.bad {
        let x = get_ints(r);
        if x.len() != 6 {
            r.bad = true;
            return;
        }
        let key = format!("{} {}", x[4], x[0]);
        vm.dom.tags.push(crate::dom::DomTag { q: x[0], l: x[1], p: x[2], up: x[3], ns: x[4], bits: x[5] });
        vm.dom.tag_of.insert(key, i);
        i += 1;
    }
    let nn = r.num();
    i = 0;
    while i < nn && !r.bad {
        let kind = r.num();
        let mut n = crate::dom::DomNode::new(kind as i32, 0);
        if kind == 0 {
            vm.dom.nodes.push(n);
            vm.dom.free.push(i as i32);
            i += 1;
            continue;
        }
        let x = get_ints(r);
        if x.len() != 17 || x[13] < 1 || x[13] >= h[8] {
            r.bad = true;
            return;
        }
        n.obj = x[0] as i32;
        n.up = x[1] as i32;
        n.first = x[2] as i32;
        n.last = x[3] as i32;
        n.prev = x[4] as i32;
        n.next = x[5] as i32;
        n.doc = x[6] as i32;
        n.host = x[7] as i32;
        n.shadow = x[8] as i32;
        n.inner = x[9] as i32;
        n.n = x[10] as i32;
        n.ver = x[11] as i32;
        n.kids = x[12] as i32;
        n.id = x[13] as i32;
        n.tag = x[14] as i32;
        n.told = x[15] as i32;
        n.manual = x[16] == 1;
        n.data = get_val(r, strs);
        let na = r.num();
        let mut k: int = 0;
        while k < na && !r.bad {
            let a = r.num();
            let v = get_val(r, strs);
            n.an.push(a as i32);
            n.av.push(v);
            k += 1;
        }
        vm.dom.slots[x[13] as usize] = i as i32;
        vm.dom.nodes.push(n);
        i += 1;
    }
}

/// The DOM's links name nodes that are there and agree with each other (no
/// walk of them goes in a circle), its objects are nodes' objects.
fn valid_dom(vm: &Vm) -> bool {
    let d = &vm.dom;
    let n = d.nodes.len() as int;
    let na = vm.atom_names.len() as int;
    let nt = d.tags.len() as int;
    for o in vm.objs.iter() {
        if !o.free && o.class == C_OBJECT && o.pos >= crate::dom::NODE_POS {
            let s = (o.pos - crate::dom::NODE_POS) as int;
            if s >= n || d.nodes[s as usize].kind == 0 {
                return false;
            }
        }
    }
    if d.maker < 0 {
        return true;
    }
    if !live_obj(vm, d.maker) || !live_obj(vm, d.none) || (d.item >= 0 && !live_obj(vm, d.item)) {
        return false;
    }
    for a in vec![d.html, d.svg, d.a_style, d.a_disabled, d.a_id].iter() {
        if *a < 0 || *a >= na {
            return false;
        }
    }
    for a in d.odd.iter() {
        if *a < 0 || *a >= na {
            return false;
        }
    }
    for t in d.tags.iter() {
        if t.q < 0 || t.q >= na || t.l < 0 || t.l >= na || t.up < 0 || t.up >= na || t.p < -1 || t.p >= na || t.ns < -1 || t.ns >= na {
            return false;
        }
    }
    let mut i: int = 0;
    while i < n {
        let x = &d.nodes[i as usize];
        if x.kind == 0 {
            i += 1;
            continue;
        }
        for l in vec![x.up, x.first, x.last, x.prev, x.next, x.doc, x.host, x.shadow, x.inner].iter() {
            if *l < -1 || *l as int >= n || (*l >= 0 && d.nodes[*l as usize].kind == 0) {
                return false;
            }
        }
        if x.kind == 1 && (x.tag < 0 || x.tag as int >= nt) || x.tag as int >= nt {
            return false;
        }
        if x.obj != -1 && (!live_obj(vm, x.obj as int) || vm.objs[x.obj as usize].pos as int != i + crate::dom::NODE_POS as int) {
            return false;
        }
        if x.kids != -1 && (!live_obj(vm, x.kids as int) || vm.objs[x.kids as usize].class != C_ARRAY) {
            return false;
        }
        let me = i as i32;
        if x.first >= 0 && (d.nodes[x.first as usize].up != me || d.nodes[x.first as usize].prev != -1) {
            return false;
        }
        if x.next >= 0 && (d.nodes[x.next as usize].prev != me || d.nodes[x.next as usize].up != x.up) {
            return false;
        }
        for a in x.an.iter() {
            if *a < 0 || *a as int >= na {
                return false;
            }
        }
        // (up to a node with no parent, in no more steps than nodes)
        let mut u = x.up;
        let mut steps: int = 0;
        while u >= 0 {
            u = d.nodes[u as usize].up;
            steps += 1;
            if steps > n || (u >= 0 && d.nodes[u as usize].kind == 0) {
                return false;
            }
        }
        i += 1;
    }
    true
}

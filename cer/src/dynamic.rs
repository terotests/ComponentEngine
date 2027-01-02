// SPDX-License-Identifier: AGPL-3.0-or-later
//! Code made at run time: `eval` (always as global code: the evaluator
//! keeps no scope a direct eval could see) and the Function,
//! GeneratorFunction and AsyncFunction constructors, which compile their
//! source as a script in the global scope.

use ranger::prelude::*;

use std::rc::Rc;
use crate::compiler;
use crate::parser;
use crate::value::*;
use crate::vm::*;

pub const NF_EVAL: int = 940;
pub const NF_GENERATOR_FUNCTION: int = 941;
pub const NF_ASYNC_FUNCTION: int = 942;
pub const NF_ASYNC_GENERATOR_FUNCTION: int = 943;
pub const NF_SYMP_VALUEOF: int = 944;
pub const NF_PROTO_GET: int = 945;
pub const NF_PROTO_SET: int = 946;
pub const NF_RE_COMPILE: int = 947;
/// %ThrowTypeError%, also Function.prototype's caller / arguments accessor
pub const NF_THROWER: int = 948;
/// Function.prototype[Symbol.hasInstance]
pub const NF_FN_HASINSTANCE: int = 949;
/// __cerxesESMCompile(source, path, async): a module's entries and script
/// as JSON (esm.rs), for the module loader in prelude.rs
pub const NF_ESM_COMPILE: int = 955;
/// ShadowRealm (prelude.rs): a new realm's index; a script run in one;
/// a wrapped function's [[Call]]; a module's namespace read in one; a
/// value from one wrapped for the running realm
pub const NF_REALM_NEW: int = 1960;
pub const NF_REALM_EVAL: int = 1961;
pub const NF_WRAPPED: int = 1962;
pub const NF_REALM_IMPORT: int = 1963;
pub const NF_REALM_WRAP: int = 1964;
/// realm_record's index of Function.prototype
pub const RR_FUNCTION_PROTO: usize = 3;

impl Vm {
    pub fn setup_dynamic(&mut self) {
        let g = self.global;
        self.method(g, "eval", NF_EVAL, 1);
        self.method(g, "__cerxesESMCompile", NF_ESM_COMPILE, 3);
        let symp = self.symbol_proto;
        self.method(symp, "valueOf", NF_SYMP_VALUEOF, 0);
        let a_tp = crate::vm::A_TOPRIMITIVE;
        let tpf = self.native_fn("[Symbol.toPrimitive]", NF_SYMP_VALUEOF, 1);
        self.add_prop(symp, a_tp, Val::Obj(tpf), P_HIDDEN | P_READONLY);
        let op = self.object_proto;
        let pg = self.native_fn("get __proto__", NF_PROTO_GET, 0);
        let ps = self.native_fn("set __proto__", NF_PROTO_SET, 1);
        self.define_accessor(op, crate::vm::A_PROTO, Val::Obj(pg), 0, true);
        self.define_accessor(op, crate::vm::A_PROTO, Val::Obj(ps), 1, true);
        let rp = self.regexp_proto;
        self.method(rp, "compile", NF_RE_COMPILE, 2);
        self.method(g, "__cerxesRealmNew", NF_REALM_NEW, 0);
        self.method(g, "__cerxesRealmEval", NF_REALM_EVAL, 2);
        self.method(g, "__cerxesRealmImport", NF_REALM_IMPORT, 2);
        self.method(g, "__cerxesRealmWrap", NF_REALM_WRAP, 2);
        let th = self.native_fn("", NF_THROWER, 0);
        self.roots.push(th);
        self.thrower = th;
        self.freeze_obj(th);
        // the temporal dead zone's marker: one for every realm
        if self.tdz_obj < 0 {
            let tz = self.alloc(C_OBJECT, -1);
            self.roots.push(tz);
            self.tdz_obj = tz;
        }
        let fp = self.function_proto;
        let cg = th;
        let hif = self.native_fn("[Symbol.hasInstance]", NF_FN_HASINSTANCE, 1);
        self.add_prop(fp, crate::vm::A_HASINSTANCE, Val::Obj(hif), P_HIDDEN | P_READONLY | P_FIXED);
        let a_caller = self.intern("caller");
        let a_arguments = self.intern("arguments");
        self.define_accessor(fp, a_caller, Val::Obj(cg), 0, true);
        self.define_accessor(fp, a_caller, Val::Obj(th), 1, true);
        self.define_accessor(fp, a_arguments, Val::Obj(cg), 0, true);
        self.define_accessor(fp, a_arguments, Val::Obj(th), 1, true);
        // the constructors of generator and async functions are reached
        // through their prototypes only
        let gfp = self.generator_function_proto;
        let gf = self.native_fn("GeneratorFunction", NF_GENERATOR_FUNCTION, 1);
        self.add_prop(gf, A_PROTOTYPE, Val::Obj(gfp), P_HIDDEN | P_READONLY | P_FIXED);
        self.add_prop(gfp, A_CONSTRUCTOR, Val::Obj(gf), P_HIDDEN | P_READONLY);
        let fc = self.get_obj(self.global, self.atom_lookup("Function"), &Val::Obj(self.global));
        if let Some(f) = fc.as_obj() {
            self.put_proto(gf, f);
        }
        let agfp = self.async_generator_function_proto;
        let agf = self.native_fn("AsyncGeneratorFunction", NF_ASYNC_GENERATOR_FUNCTION, 1);
        self.add_prop(agf, A_PROTOTYPE, Val::Obj(agfp), P_HIDDEN | P_READONLY | P_FIXED);
        self.add_prop(agfp, A_CONSTRUCTOR, Val::Obj(agf), P_HIDDEN | P_READONLY);
        if let Some(f) = fc.as_obj() {
            self.put_proto(agf, f);
        }
        let afp = self.async_function_proto;
        let af = self.native_fn("AsyncFunction", NF_ASYNC_FUNCTION, 1);
        self.add_prop(af, A_PROTOTYPE, Val::Obj(afp), P_HIDDEN | P_READONLY | P_FIXED);
        self.add_prop(afp, A_CONSTRUCTOR, Val::Obj(af), P_HIDDEN | P_READONLY);
        if let Some(f) = fc.as_obj() {
            self.put_proto(af, f);
        }
    }

    /// The running realm's intrinsics (and what the prelude registered),
    /// in the order realm_put reads them.
    pub fn realm_record(&self) -> Vec<int> {
        vec![
            self.global,
            self.glex_rec,
            self.object_proto,
            self.function_proto,
            self.array_proto,
            self.string_proto,
            self.number_proto,
            self.boolean_proto,
            self.symbol_proto,
            self.error_proto,
            self.type_error_proto,
            self.range_error_proto,
            self.reference_error_proto,
            self.syntax_error_proto,
            self.regexp_proto,
            self.date_proto,
            self.map_proto,
            self.set_proto,
            self.iter_proto,
            self.promise_proto,
            self.iterator_proto,
            self.map_iter_proto,
            self.set_iter_proto,
            self.string_iter_proto,
            self.generator_proto,
            self.generator_function_proto,
            self.async_function_proto,
            self.async_generator_proto,
            self.async_generator_function_proto,
            self.async_from_sync,
            self.array_generic,
            self.proxy_hooks,
            self.thrower,
            self.callee_pair,
            self.bigint_proto,
            self.array_values_fn,
        ]
    }

    /// Makes `r` (a realm_record) the running realm's intrinsics; the
    /// caches that remember intrinsics' shapes start over.
    pub fn realm_put(&mut self, r: &Vec<int>) {
        self.global = r[0];
        self.glex_rec = r[1];
        self.object_proto = r[2];
        self.function_proto = r[3];
        self.array_proto = r[4];
        self.string_proto = r[5];
        self.number_proto = r[6];
        self.boolean_proto = r[7];
        self.symbol_proto = r[8];
        self.error_proto = r[9];
        self.type_error_proto = r[10];
        self.range_error_proto = r[11];
        self.reference_error_proto = r[12];
        self.syntax_error_proto = r[13];
        self.regexp_proto = r[14];
        self.date_proto = r[15];
        self.map_proto = r[16];
        self.set_proto = r[17];
        self.iter_proto = r[18];
        self.promise_proto = r[19];
        self.iterator_proto = r[20];
        self.map_iter_proto = r[21];
        self.set_iter_proto = r[22];
        self.string_iter_proto = r[23];
        self.generator_proto = r[24];
        self.generator_function_proto = r[25];
        self.async_function_proto = r[26];
        self.async_generator_proto = r[27];
        self.async_generator_function_proto = r[28];
        self.async_from_sync = r[29];
        self.array_generic = r[30];
        self.proxy_hooks = r[31];
        self.thrower = r[32];
        self.callee_pair = r[33];
        self.bigint_proto = r[34];
        self.array_values_fn = r[35];
        self.shape_epoch += 1;
        self.chain_epoch += 1;
        self.hi_epoch = -1;
        self.rx_exec_epoch = -1;
        self.io_shape = -1;
        self.js_pshape = -1;
    }

    /// Runs realm `to` from here on; answers the realm that ran before.
    pub fn realm_switch(&mut self, to: int) -> int {
        let from = self.cur_realm;
        if to == from || to < 0 || (to as usize) >= self.realms.len() {
            return from;
        }
        let rec = self.realm_record();
        self.realms[from as usize] = rec;
        let r = self.realms[to as usize].clone();
        self.realm_put(&r);
        self.cur_realm = to;
        from
    }

    /// A new realm (its own global object and intrinsics, the prelude run
    /// in it), in this heap; its index, or -1 with the error thrown in the
    /// running realm.
    pub fn realm_new(&mut self) -> int {
        if self.realms.is_empty() {
            let rec = self.realm_record();
            self.realms.push(rec);
        }
        let from = self.cur_realm;
        let rec = self.realm_record();
        self.realms[from as usize] = rec;
        let idx = self.realms.len() as int;
        let blank = self.realm_record();
        self.realms.push(blank);
        self.cur_realm = idx;
        self.glex_rec = -1;
        self.async_from_sync = -1;
        self.array_generic = -1;
        self.proxy_hooks = -1;
        self.callee_pair = -1;
        self.setup();
        let _ = self.eval_source(crate::prelude::PRELUDE, false, false);
        let failed = self.throwing;
        if failed {
            self.throwing = false;
            self.exc = Val::Undef();
        }
        self.realm_switch(from);
        if failed {
            self.throw_type("ShadowRealm: the new realm did not start");
            return -1;
        }
        idx
    }

    /// Function.prototype of realm `r`
    fn realm_function_proto(&self, r: int) -> int {
        if r == self.cur_realm {
            return self.function_proto;
        }
        self.realms[r as usize][RR_FUNCTION_PROTO]
    }

    /// GetWrappedValue: `v` of realm `from` for realm `to` (primitives as
    /// they are, a callable wrapped); a TypeError thrown in the running
    /// realm for any other object.
    pub fn realm_wrap(&mut self, v: Val, from: int, to: int) -> Val {
        let t = if v.is_null() { 0 } else { self.type_index(&v) };
        if t == 1 {
            self.throw_type("ShadowRealm: an object cannot cross a realm's boundary");
            return Val::Undef();
        }
        if t != 5 {
            return v;
        }
        let target = obj_of(&v);
        let fp = self.realm_function_proto(to);
        let w = self.alloc(C_NATIVE, fp);
        self.objs[w as usize].func = NF_WRAPPED as i32;
        self.put_env(w, target);
        self.put_prim(w, Val::Num((from * 65536 + to) as double));
        // CopyNameAndLength; any abrupt step a TypeError
        let mut len = 0.0;
        let k_len = self.str_val("length");
        let has_len = if self.objs[target as usize].class == C_PROXY {
            let k = k_len.clone();
            let r = self.call_native(crate::builtins::NF_OP_HASOWN, -1, Val::Obj(target), &vec![k], false, Val::Undef());
            self.truthy_v(&r)
        } else {
            self.has_own(target, &k_len)
        };
        if !self.throwing && has_len {
            let l = self.get_obj(target, A_LENGTH, &Val::Obj(target));
            if !self.throwing {
                if let Some(n) = l.as_num() {
                    if n == crate::num::infinity() {
                        len = n;
                    } else if n == -crate::num::infinity() || n != n {
                        len = 0.0;
                    } else {
                        let i = n.trunc();
                        len = if i < 0.0 { 0.0 } else { i };
                    }
                }
            }
        }
        let mut name = self.str_val("");
        if !self.throwing {
            let n = self.get_obj(target, A_NAME, &Val::Obj(target));
            if !self.throwing && n.is_str() {
                name = n;
            }
        }
        if self.throwing {
            self.throwing = false;
            self.exc = Val::Undef();
            self.throw_type("ShadowRealm: the wrapped function's length or name could not be read");
            return Val::Undef();
        }
        self.add_prop(w, A_LENGTH, Val::Num(len), P_HIDDEN | P_READONLY);
        self.add_prop(w, A_NAME, name, P_HIDDEN | P_READONLY);
        Val::Obj(w)
    }

    /// The ShadowRealm natives (NF_REALM_NEW …).
    pub fn call_native_realm(&mut self, id: int, fobj: int, this: Val, args: &Vec<Val>) -> Val {
        let a0 = if args.is_empty() { Val::Undef() } else { args[0].clone() };
        let a1 = if args.len() < 2 { Val::Undef() } else { args[1].clone() };
        if id == NF_REALM_NEW {
            let r = self.realm_new();
            if r < 0 {
                return Val::Undef();
            }
            return Val::Num(r as double);
        }
        if id == NF_REALM_WRAP {
            // (value, its realm) for the running realm
            let from = self.to_number(&a1) as int;
            let to = self.cur_realm;
            return self.realm_wrap(a0, from, to);
        }
        if id == NF_REALM_EVAL {
            // (realm, source): PerformShadowRealmEval
            let r = self.to_number(&a0) as int;
            let src = match (&a1).as_str() {
                Some(s) => self.sget(s.clone()).as_ref().clone(),
                None => String::new(),
            };
            let caller = self.cur_realm;
            self.realm_switch(r);
            let mut v = Val::Undef();
            let mut syntax = String::new();
            if self.pcomp {
                let lt = self.lazy_toks_for(src.as_str());
                let (entry, error) = self.pcomp_program(src.as_str(), false, true, lt);
                if entry >= 0 {
                    let fp = self.function_proto;
                    let f = self.alloc(C_FUNCTION, fp);
                    self.objs[f as usize].func = entry as i32;
                    let g = Val::Obj(self.global);
                    v = self.call_value(Val::Obj(f), g, Vec::new());
                } else {
                    syntax = error;
                }
            } else {
                v = self.eval_source(src.as_str(), false, true);
            }
            let failed = self.throwing;
            if failed {
                self.throwing = false;
                self.exc = Val::Undef();
            }
            self.realm_switch(caller);
            if !syntax.is_empty() {
                let m = syntax.replace("SyntaxError: ", "");
                self.throw_syntax(m.as_str());
                return Val::Undef();
            }
            if failed {
                self.throw_type("ShadowRealm.prototype.evaluate: the evaluation threw");
                return Val::Undef();
            }
            return self.realm_wrap(v, r, caller);
        }
        if id == NF_REALM_IMPORT {
            // (realm, specifier): the module loaded, linked and run in the
            // realm; its namespace (for the prelude's importValue), or the
            // error thrown in the running realm as a TypeError
            let r = self.to_number(&a0) as int;
            let caller = self.cur_realm;
            let a_ref = self.intern("__cerxesRef");
            let g0 = self.global;
            let referrer = self.get_obj(g0, a_ref, &Val::Obj(g0));
            let a_esm0 = self.intern("__cerxesESM");
            let esm0 = self.get_obj(g0, a_esm0, &Val::Obj(g0));
            let mut outer = Val::Undef();
            if let Some(e0) = esm0.as_obj() {
                let a_st = self.intern("sourceText");
                outer = self.get_obj(e0, a_st, &esm0);
            }
            if self.throwing {
                return Val::Undef();
            }
            self.realm_switch(r);
            let g = self.global;
            let a_esm = self.intern("__cerxesESM");
            let esm = self.get_obj(g, a_esm, &Val::Obj(g));
            let mut ns = Val::Undef();
            if let Some(e) = esm.as_obj() {
                let a_now = self.intern("importNow");
                let f = self.get_obj(e, a_now, &esm);
                if !self.throwing {
                    ns = self.call_value(f, esm.clone(), vec![a1, referrer, outer]);
                }
            }
            let failed = self.throwing;
            if failed {
                self.throwing = false;
                self.exc = Val::Undef();
            }
            self.realm_switch(caller);
            if failed {
                self.throw_type("ShadowRealm.prototype.importValue: the module could not be loaded");
                return Val::Undef();
            }
            return ns;
        }
        // NF_WRAPPED: a wrapped function's [[Call]]
        let target = self.objs[fobj as usize].env as int;
        let code = match (&self.colds[self.objs[fobj as usize].cold as usize].prim).as_num() {
            Some(n) => n as int,
            None => 0,
        };
        let target_realm = code / 65536;
        let caller = self.cur_realm;
        let mut wargs: Vec<Val> = Vec::new();
        for a in args.iter() {
            let w = self.realm_wrap(a.clone(), caller, target_realm);
            if self.throwing {
                return Val::Undef();
            }
            wargs.push(w);
        }
        let wthis = self.realm_wrap(this, caller, target_realm);
        if self.throwing {
            return Val::Undef();
        }
        self.realm_switch(target_realm);
        let v = self.call_value(Val::Obj(target), wthis, wargs);
        let failed = self.throwing;
        if failed {
            self.throwing = false;
            self.exc = Val::Undef();
        }
        self.realm_switch(caller);
        if failed {
            self.throw_type("a wrapped function threw");
            return Val::Undef();
        }
        self.realm_wrap(v, target_realm, caller)
    }

    /// Compiles `src` as a script and runs it in the global scope; its
    /// completion value, or a thrown SyntaxError.
    pub fn eval_source(&mut self, src: &str, strict: bool, is_eval: bool) -> Val {
        // the tokens take ~15 bytes a source byte: a 178 MB source is a
        // RangeError, not 2.6 GB asked of the allocator (JSC
        // unlinked-metadata-table-finalize-overflow)
        if self.alloc_refused((src.as_bytes().len() as double) * 16.0) {
            return Val::Undef();
        }
        let code = if strict { format!("'use strict';\n{}", src) } else { String::from(src) };
        // a module's text (cerxes module.rs) goes to the parser, which
        // wraps it
        let module = code.starts_with("/*@cerxesModule ");
        let mut pcomp_error = String::new();
        if self.pcomp && module {
            let ms = parser::module_source(code.as_str());
            if !ms.path.is_empty() {
                let entry = self.pcomp_module(&ms);
                if entry >= 0 {
                    let fp = self.function_proto;
                    let f = self.alloc(C_FUNCTION, fp);
                    self.objs[f as usize].func = entry as i32;
                    let g = Val::Obj(self.global);
                    return self.call_value(Val::Obj(f), g, Vec::new());
                }
                // the parser reads it, and names its file in an error
            }
        }
        if self.pcomp && !module {
            let lt = self.lazy_toks_for(code.as_str());
            let (entry, error) = self.pcomp_program(code.as_str(), strict, is_eval, lt);
            if entry >= 0 {
                let fp = self.function_proto;
                let f = self.alloc(C_FUNCTION, fp);
                self.objs[f as usize].func = entry as i32;
                let g = Val::Obj(self.global);
                return self.call_value(Val::Obj(f), g, Vec::new());
            }
            pcomp_error = error;
        }
        if self.pcomp && parser::WRITES_JS {
            // TypeScript, JSX or a module: as JavaScript, for pcomp
            let (js, err) = parser::eval_js(code.as_str(), pcomp_error.as_str());
            if !err.is_empty() {
                let msg = err.replace("SyntaxError: ", "");
                self.throw_syntax(msg.as_str());
                return Val::Undef();
            }
            let lt = self.lazy_toks_for(js.as_str());
            let (entry, error) = self.pcomp_program(js.as_str(), strict, is_eval, lt);
            if entry < 0 {
                let msg = error.replace("SyntaxError: ", "");
                self.throw_syntax(msg.as_str());
                return Val::Undef();
            }
            let fp = self.function_proto;
            let f = self.alloc(C_FUNCTION, fp);
            self.objs[f as usize].func = entry as i32;
            let g = Val::Obj(self.global);
            return self.call_value(Val::Obj(f), g, Vec::new());
        }
        let mut p = parser::Parser::new(code.as_str());
        let root = p.parse_program();
        if p.error.is_empty() && !pcomp_error.is_empty() && !p.beyond_js {
            // plain JavaScript pcomp rejected: its early errors stand
            p.error = pcomp_error;
        }
        if !p.error.is_empty() {
            let msg = p.error.replace("SyntaxError: ", "");
            self.throw_syntax(msg.as_str());
            return Val::Undef();
        }
        let tab = self.tab_take();
        let base = self.protos.len() as int;
        // strict eval code (the caller's or its own "use strict") keeps its
        // declarations to itself
        let own_strict = (p.ast.nodes[root as usize].flags & crate::ast::F_STRICT) != 0;
        let mut c = compiler::Compiler::new(p.ast, tab, base);
        c.local_program = strict || (own_strict && is_eval);
        let entry = c.compile_program(root);
        self.tab_give(c.tab);
        if !c.error.is_empty() || entry < 0 {
            let msg = if c.error.is_empty() { String::from("invalid code") } else { c.error.replace("SyntaxError: ", "") };
            self.throw_syntax(msg.as_str());
            return Val::Undef();
        }
        for pr in c.protos {
            let mut p2 = pr;
            self.link_strs(&mut p2);
            pack_code(&mut p2);
            self.protos.push(p2);
        }
        self.link_done();
        let fp = self.function_proto;
        let f = self.alloc(C_FUNCTION, fp);
        self.objs[f as usize].func = entry as i32;
        let g = Val::Obj(self.global);
        self.call_value(Val::Obj(f), g, Vec::new())
    }

    /// eval_source's code compiled with pcomp.rs and linked: the program's
    /// proto, or -1 (nothing changed) and the error when pcomp cannot
    /// compile it. Functions of `lazy_toks` tokens or more compile at
    /// their first call (0: none).
    pub fn pcomp_program(&mut self, code: &str, strict: bool, is_eval: bool, lazy_toks: int) -> (int, String) {
        let tab = self.tab_take();
        let base = self.protos.len() as int;
        let small = code.as_bytes().len() < 4096 && !self.spare_tk.is_empty();
        let mut c = if small {
            let tk = self.spare_tk.pop().unwrap();
            crate::pcomp::PComp::new_reusing(code, tk, tab, base)
        } else {
            crate::pcomp::PComp::new(code, tab, base)
        };
        c.local_program = strict;
        c.local_if_strict = is_eval;
        c.eval_cpl = is_eval;
        c.lazy_toks = lazy_toks;
        // its classes' private keys: ids of the engine (as unit::link's)
        c.priv_next = self.priv_seq + 1;
        let entry = c.compile_program();
        self.tab_give(c.tab);
        self.priv_seq = c.priv_next;
        if !c.error.is_empty() || entry < 0 {
            let e = if c.error.is_empty() { String::from("SyntaxError") } else { c.error.clone() };
            return (-1, e);
        }
        let rows = self.keep_lazy(c.tk, &c.lazy_rows);
        for pr in c.protos {
            let mut p2 = pr;
            if p2.lazy_tk > 0 {
                p2.lazy_tk = if rows >= 0 { p2.lazy_tk + rows } else { 0 };
            }
            self.link_strs(&mut p2);
            pack_code(&mut p2);
            self.protos.push(p2);
        }
        self.link_done();
        (entry, String::new())
    }

    /// A direct eval of `src` from the running frame: its code sees the
    /// caller's bindings (`desc`, pcomp `x_eval_desc`), `this`, and
    /// strictness.
    pub fn direct_eval(&mut self, src: &str, desc: &str) -> Val {
        if self.alloc_refused((src.as_bytes().len() as double) * 16.0) {
            return Val::Undef();
        }
        let strict = self.caller_strict();
        if !self.pcomp || src.starts_with("/*@cerxesModule ") {
            return self.eval_source(src, strict, true);
        }
        let tab = self.tab_take();
        let base = self.protos.len() as int;
        let mut c = crate::pcomp::PComp::new(src, tab, base);
        c.force_strict = strict;
        c.local_if_strict = true;
        c.eval_cpl = true;
        c.outer_desc = String::from(desc);
        c.lazy_toks = self.lazy_toks_for(src);
        c.priv_next = self.priv_seq + 1;
        let entry = c.compile_program();
        self.tab_give(c.tab);
        self.priv_seq = c.priv_next;
        if !c.error.is_empty() || entry < 0 {
            let e = if c.error.is_empty() { String::from("invalid code") } else { c.error.replace("SyntaxError: ", "") };
            self.throw_syntax(e.as_str());
            return Val::Undef();
        }
        let rows = self.keep_lazy(c.tk, &c.lazy_rows);
        for pr in c.protos {
            let mut p2 = pr;
            if p2.lazy_tk > 0 {
                p2.lazy_tk = if rows >= 0 { p2.lazy_tk + rows } else { 0 };
            }
            self.link_strs(&mut p2);
            pack_code(&mut p2);
            self.protos.push(p2);
        }
        self.link_done();
        // an arrow over the caller's environment: its `this` and new.target
        self.protos[entry as usize].arrow = true;
        self.protos[entry as usize].lexical_ctor = true;
        let f = self.closure(entry);
        self.call_value(Val::Obj(f), Val::Undef(), Vec::new())
    }

    /// PComp.lazy_toks for the script `src` (Vm.lazy_src).
    pub fn lazy_toks_for(&self, src: &str) -> int {
        if self.lazy_toks > 0 && (src.as_bytes().len() as int) >= self.lazy_src {
            self.lazy_toks
        } else {
            0
        }
    }

    /// keep_toks for one script's.
    /// Without lazy functions they are the next short program's.
    fn keep_lazy(&mut self, tk: crate::pcomp::TokTab, rows: &Vec<int>) -> int {
        let mut toks: Vec<crate::pcomp::TokTab> = Vec::new();
        if !rows.is_empty() {
            toks.push(tk);
        } else if self.spare_tk.is_empty() && tk.spare() {
            self.spare_tk.push(tk);
        }
        self.keep_toks(toks, rows)
    }

    /// Keeps a script's tokens (`toks`, none or one) for its lazy functions
    /// (`rows`: PComp.lazy_rows); what their lazy_tk grow by, -1 when the
    /// tokens are not kept.
    pub fn keep_toks(&mut self, toks: Vec<crate::pcomp::TokTab>, rows: &Vec<int>) -> int {
        let mut out: int = -1;
        for t in toks {
            let n = t.main_toks;
            if self.toks_kept + n > TOKS_KEPT {
                break;
            }
            self.toks_kept += n;
            let at = self.tok_tabs.len() as int;
            self.tok_tabs.push(t);
            out = self.add_lazy_rows(at, rows);
        }
        out
    }

    /// Lazy functions of tok_tabs' `at`: what their lazy_tk grow by.
    fn add_lazy_rows(&mut self, at: int, rows: &Vec<int>) -> int {
        let base = (self.lazy_rows.len() as int) / 4;
        let mut i: usize = 0;
        while i + 2 < rows.len() {
            self.lazy_rows.push(at);
            self.lazy_rows.push(rows[i]);
            self.lazy_rows.push(rows[i + 1]);
            self.lazy_rows.push(rows[i + 2]);
            i += 3;
        }
        base
    }

    /// A lazy function's first call (pcomp lazy_stub): its text compiled
    /// as direct eval code is, over the environments around it
    /// (Proto.lazy_desc), and the function that makes put in the stub's
    /// place, where its closures find it; false (a SyntaxError thrown) when
    /// the text is not a function.
    pub fn lazy_compile(&mut self, pi: usize) -> bool {
        let lazy = self.protos[pi].lazy;
        if lazy == 0 {
            return true;
        }
        if self.protos[pi].lazy_tk > 0 {
            return self.lazy_compile_toks(pi);
        }
        let h = match (&self.protos[pi].src).as_str() {
            Some(h) => h,
            None => -1,
        };
        if h < 0 {
            self.throw_syntax("a lazy function without its text");
            return false;
        }
        let at = self.protos[pi].lazy_at;
        let end = self.protos[pi].src_end;
        let body = self.src_text(h, at, end);
        // the text compiled: the function alone, in parentheses (a method
        // in an object literal); `body` starts at its name or `(`
        let asy = if self.protos[pi].is_async { "async " } else { "" };
        let gen = if self.protos[pi].generator { "*" } else { "" };
        let mut head = String::new();
        let mut tail = String::from(")");
        if (lazy & 128) != 0 {
            head.push_str("(");
            head.push_str(asy);
        } else if (lazy & 16) != 0 {
            head.push_str("({ ");
            if (lazy & 32) != 0 {
                head.push_str("get m");
            } else if (lazy & 64) != 0 {
                head.push_str("set m");
            } else {
                head.push_str(asy);
                head.push_str(gen);
                head.push_str("m");
            }
            tail = String::from(" })");
        } else {
            head.push_str("(");
            head.push_str(asy);
            head.push_str("function");
            head.push_str(gen);
            head.push_str(" ");
        }
        let prefix: int = head.as_bytes().len() as int;
        let text = format!("{}{}{}", head, body, tail);
        let desc = self.protos[pi].lazy_desc.clone();
        let tab = self.tab_take();
        let base = self.protos.len() as int;
        let mut c = crate::pcomp::PComp::new(text.as_str(), tab, base);
        c.force_strict = (lazy & 4) != 0;
        c.lazy_proto_strict = (lazy & 8) != 0;
        c.local_if_strict = true;
        c.outer_desc = desc;
        c.lazy_body = true;
        c.lazy_toks = self.lazy_toks;
        c.priv_next = self.priv_seq + 1;
        let entry = c.compile_program();
        self.tab_give(c.tab);
        self.priv_seq = c.priv_next;
        if !c.error.is_empty() || entry < 0 || c.first_fn < 0 {
            let e = if c.error.is_empty() { String::from("invalid code") } else { c.error.replace("SyntaxError: ", "") };
            self.throw_syntax(e.as_str());
            return false;
        }
        let inner = c.first_fn as usize;
        // the functions' texts lie in the script's (`text` is not kept, and
        // their lazy ones read the script's text, as the stub did)
        let delta = at - prefix;
        self.lazy_link(c.protos, pi, inner, delta, -1);
        true
    }

    /// lazy_compile from the script's tokens: nothing is read again.
    fn lazy_compile_toks(&mut self, pi: usize) -> bool {
        let lazy = self.protos[pi].lazy;
        let row = ((self.protos[pi].lazy_tk - 1) * 4) as usize;
        let at = self.lazy_rows[row];
        // (taken from the end of the list, so moved and not copied)
        let last = self.tok_tabs.len() - 1;
        self.tok_tabs.swap(at as usize, last);
        let tk = self.tok_tabs.pop().unwrap();
        let tab = self.tab_take();
        let base = self.protos.len() as int;
        let mut c = crate::pcomp::PComp::over(tk, tab, base, false, "", "");
        c.lazy_po = self.lazy_rows[row + 1];
        c.lazy_first = self.lazy_rows[row + 2];
        c.lazy_flags = self.lazy_rows[row + 3];
        c.force_strict = (lazy & 4) != 0;
        c.lazy_proto_strict = (lazy & 8) != 0;
        c.local_if_strict = true;
        c.outer_desc = self.protos[pi].lazy_desc.clone();
        c.lazy_body = true;
        c.lazy_toks = self.lazy_toks;
        c.priv_next = self.priv_seq + 1;
        let entry = c.compile_program();
        self.tab_give(c.tab);
        c.tk.trim();
        self.tok_tabs.push(c.tk);
        self.tok_tabs.swap(at as usize, last);
        self.priv_seq = c.priv_next;
        if !c.error.is_empty() || entry < 0 || c.first_fn < 0 {
            let e = if c.error.is_empty() { String::from("invalid code") } else { c.error.replace("SyntaxError: ", "") };
            self.throw_syntax(e.as_str());
            return false;
        }
        let rows = self.add_lazy_rows(at, &c.lazy_rows);
        self.lazy_link(c.protos, pi, c.first_fn as usize, 0, rows);
        true
    }

    /// A lazy function's compiled protos in the engine, `inner` in the
    /// place of its stub `pi`; their texts start `delta` chars later in the
    /// script, and their own lazy ones' tokens are in rows from `rows` (-1:
    /// they have none).
    fn lazy_link(&mut self, protos: Vec<Proto>, pi: usize, inner: usize, delta: int, rows: int) {
        let src_val = self.protos[pi].src.clone();
        for pr in protos {
            let mut p2 = pr;
            if p2.lazy_tk > 0 {
                p2.lazy_tk = if rows >= 0 { p2.lazy_tk + rows } else { 0 };
            }
            let own = match (&p2.src).as_str() {
                Some(k) => k,
                None => -1,
            };
            if own >= 0 && (own as usize) < p2.cstrs.len() {
                p2.cstrs[own as usize] = Rc::new(String::new());
            }
            self.link_strs(&mut p2);
            pack_code(&mut p2);
            if own >= 0 {
                p2.src = src_val.clone();
                p2.src_start += delta;
                p2.src_end += delta;
                if p2.lazy != 0 {
                    p2.lazy_at += delta;
                }
            }
            self.protos.push(p2);
        }
        self.link_done();
        // the stub, with the name and text closures of it show, goes where
        // the compiled function was (only the program made it there)
        self.protos.swap(pi, inner);
        let name = self.protos[inner].name.clone();
        let src = self.protos[inner].src.clone();
        let (s0, s1) = (self.protos[inner].src_start, self.protos[inner].src_end);
        let p = &mut self.protos[pi];
        p.name = name;
        p.src = src;
        p.src_start = s0;
        p.src_end = s1;
    }

    /// A module's function (`parser::module_source`) compiled with pcomp
    /// and linked: its proto, or -1 (nothing changed).
    fn pcomp_module(&mut self, ms: &parser::ModuleSource) -> int {
        let tab = self.tab_take();
        let base = self.protos.len() as int;
        let mut c = crate::pcomp::PComp::new_syntax(ms.body.as_str(), tab, base, ms.jsx, ms.jsx_factory.as_str(), ms.jsx_fragment.as_str());
        c.ts = ms.typescript;
        c.module_path = ms.path.clone();
        let entry = c.compile_program();
        self.tab_give(c.tab);
        if !c.error.is_empty() || entry < 0 {
            return -1;
        }
        for pr in c.protos {
            let mut p2 = pr;
            self.link_strs(&mut p2);
            pack_code(&mut p2);
            self.protos.push(p2);
        }
        self.link_done();
        entry
    }

    fn caller_strict(&self) -> bool {
        if self.frames.is_empty() {
            return false;
        }
        let f = &self.frames[self.frames.len() - 1];
        self.protos[f.proto as usize].strict
    }

    /// thisSymbolValue: a symbol, or the one a Symbol object holds.
    pub fn this_symbol(&mut self, v: &Val) -> Val {
        if self.class_of(v) == C_SYMBOL {
            return v.clone();
        }
        let o = obj_of(v);
        if o >= 0 && self.objs[o as usize].class == C_OBJECT && self.class_of(&self.colds[self.objs[o as usize].cold as usize].prim.clone()) == C_SYMBOL {
            return self.colds[self.objs[o as usize].cold as usize].prim.clone();
        }
        self.throw_type("Symbol.prototype method called on incompatible receiver");
        Val::Undef()
    }

    pub fn call_native_dynamic_this(&mut self, id: int, this: Val, args: &Vec<Val>) -> Val {
        let a0 = if args.is_empty() { Val::Undef() } else { args[0].clone() };
        if id == NF_SYMP_VALUEOF {
            return self.this_symbol(&this);
        }
        if id == NF_FN_HASINSTANCE {
            let r = self.ordinary_has_instance(&this, &a0);
            return Val::Bool(r);
        }
        if id == NF_THROWER {
            // %ThrowTypeError%, also Function.prototype's caller / arguments
            // accessor: a plain sloppy function reads null there (as the web
            // expects); anything else throws
            let f = obj_of(&this);
            if f >= 0 && self.objs[f as usize].class == C_FUNCTION {
                let pi = self.objs[f as usize].func as usize;
                let p = &self.protos[pi];
                if !(p.strict || p.arrow || p.method || p.class_ctor || p.generator || p.is_async) {
                    return Val::Null();
                }
            }
            self.throw_type("'caller', 'callee', and 'arguments' properties may not be accessed on strict mode functions or the arguments objects for calls to them");
            return Val::Undef();
        }
        if id == NF_PROTO_GET {
            let o = self.to_object(&this);
            if self.throwing {
                return Val::Undef();
            }
            let p = self.proto_of(o);
            return if p >= 0 { Val::Obj(p) } else { Val::Null() };
        }
        if id == NF_PROTO_SET {
            if this.is_undef() || this.is_null() {
                self.throw_type("Object.prototype.__proto__ called on null or undefined");
                return Val::Undef();
            }
            let o = obj_of(&this);
            if o < 0 || !(is_obj(&a0) || a0.is_null()) {
                return Val::Undef();
            }
            let p = obj_of(&a0);
            let cls = self.objs[o as usize].class;
            if cls == C_SYMBOL || cls == C_BIGINT {
                return Val::Undef();
            }
            if !self.set_proto_checked(o, p) {
                if o == self.object_proto {
                    self.throw_type("Immutable prototype object '#<Object>' cannot have their prototype set");
                } else if !self.objs[o as usize].extensible {
                    self.throw_type("#<Object> is not extensible");
                } else {
                    self.throw_type("Cyclic __proto__ value");
                }
            }
            return Val::Undef();
        }
        if id == NF_RE_COMPILE {
            // Annex B: the regexp takes a new pattern and flags
            let o = obj_of(&this);
            if o < 0 || self.objs[o as usize].class != C_REGEXP {
                self.throw_type("RegExp.prototype.compile called on incompatible receiver");
                return Val::Undef();
            }
            let a1 = if args.len() < 2 { Val::Undef() } else { args[1].clone() };
            let (src, fl) = if self.class_of(&a0) == C_REGEXP {
                let s = self.get(&a0, self.atom_lookup("source"));
                let f = self.get(&a0, self.atom_lookup("flags"));
                (s, f)
            } else {
                (if a0.is_undef() { self.str_val("") } else { a0.clone() }, a1)
            };
            let fresh = self.new_regexp(&src, &fl);
            if self.throwing {
                return Val::Undef();
            }
            let n = obj_of(&fresh);
            let func = self.objs[n as usize].func as int;
            let prim = self.colds[self.objs[n as usize].cold as usize].prim.clone();
            let pos = self.objs[n as usize].pos as int;
            self.compact_dict(n);
            let keys = self.keys_of(n);
            let vals = self.objs[n as usize].slots();
            self.objs[o as usize].func = func as i32;
            self.put_prim(o, prim);
            self.objs[o as usize].pos = pos as i32;
            let mut i: usize = 0;
            while i < keys.len() {
                let slot = self.find(o, keys[i]);
                if slot >= 0 {
                    self.put_slot(o, slot, vals[i].clone());
                } else {
                    let attr = self.attr_at(n, i as int);
                    self.add_prop(o, keys[i], vals[i].clone(), attr);
                }
                i += 1;
            }
            let li = self.find(o, crate::vm::A_LASTINDEX);
            if li >= 0 {
                self.put_slot(o, li, Val::Num(0.0));
            }
            return this;
        }
        Val::Undef()
    }

    pub fn call_native_esm(&mut self, args: &Vec<Val>) -> Val {
        let a0 = if args.is_empty() { Val::Undef() } else { args[0].clone() };
        let a1 = if args.len() < 2 { Val::Undef() } else { args[1].clone() };
        let src = self.to_str(&a0);
        let path = self.to_str(&a1);
        let is_async = args.len() > 2 && self.truthy_v(&args[2]);
        let m = crate::esm::esm_compile(src.as_str(), path.as_str(), is_async);
        if !m.error.is_empty() {
            let msg = m.error.clone();
            let t = if msg.starts_with("SyntaxError: ") { String::from(&msg[13..]) } else { msg };
            self.throw_syntax(t.as_str());
            return Val::Undef();
        }
        self.str_val(m.json.as_str())
    }

    pub fn call_native_dynamic(&mut self, id: int, args: &Vec<Val>, new_target: Val) -> Val {
        if id == NF_EVAL {
            if args.is_empty() {
                return Val::Undef();
            }
            if let Some(s) = (&args[0]).as_str() {
                let s = self.sget(s.clone());
                let src = s.as_ref().clone();
                // an indirect eval is sloppy global code (pcomp calls a
                // direct one with OP_CALL_EVAL); the AST compiler's are
                // taken as direct
                let strict = if self.pcomp { false } else { self.caller_strict() };
                return self.eval_source(src.as_str(), strict, true);
            }
            return args[0].clone();
        }
        // new Function(p1, …, pn, body)
        let n = args.len();
        let mut params = String::new();
        let mut i: usize = 0;
        while i + 1 < n {
            if i > 0 {
                params.push(',');
            }
            let s = self.to_string(&args[i]);
            params.push_str(s.as_str());
            // 16 parameters of 256 MB each: RangeError, not 4 GB asked of
            // the allocator (Hermes long-string-function, JSC
            // dont-reserve-huge-capacity-lexer)
            if self.throwing || self.str_too_long(params.as_bytes().len() as double) {
                return Val::Undef();
            }
            i += 1;
        }
        let body = if n > 0 { self.to_string(&args[n - 1]) } else { String::new() };
        if self.throwing || self.str_too_long((params.as_bytes().len() + body.as_bytes().len()) as double) || self.alloc_refused(((params.as_bytes().len() + body.as_bytes().len()) as double) * 16.0) {
            return Val::Undef();
        }
        let head = if id == NF_GENERATOR_FUNCTION {
            "function*"
        } else if id == NF_ASYNC_FUNCTION {
            "async function"
        } else if id == NF_ASYNC_GENERATOR_FUNCTION {
            "async function*"
        } else {
            "function"
        };
        // the parameters and the body each parse on their own (the spec's
        // separate parses): `new Function("/*", "*/){")` or a body of
        // "}); (function(){" is a SyntaxError, not code outside the function
        if !dyn_part_ok(params.as_str()) || !dyn_part_ok(body.as_str()) {
            self.throw_syntax("Arg string terminates parameters early");
            return Val::Undef();
        }
        let src = format!("({} anonymous({}\n) {{\n{}\n}})", head, params, body);
        // compiled whole: its early errors are the constructor's
        let lt = self.lazy_toks;
        self.lazy_toks = 0;
        let f = self.eval_source(src.as_str(), false, false);
        self.lazy_toks = lt;
        if self.throwing {
            return Val::Undef();
        }
        // a subclass's instance
        let fo = obj_of(&f);
        if fo >= 0 && is_obj(&new_target) {
            let dflt = self.objs[fo as usize].proto as int;
            let p = self.proto_from(&new_target, dflt);
            self.put_proto(fo, p);
        }
        f
    }
}

/// Whether a Function constructor's parameter or body text stands alone:
/// it lexes to its end (no comment or string left open) and its brackets
/// balance without closing one it did not open.
fn dyn_part_ok(src: &str) -> bool {
    let mut lx = crate::lexer::Lexer::new(src);
    let toks = lx.tokenize();
    if !lx.error.is_empty() {
        return false;
    }
    let mut depth: int = 0;
    for t in toks.iter() {
        if t.kind == crate::lexer::T_PUNCT {
            let s = t.text.as_str();
            if s == "(" || s == "[" || s == "{" {
                depth += 1;
            } else if s == ")" || s == "]" || s == "}" {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
        }
    }
    depth == 0
}


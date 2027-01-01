// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generators and async functions: coroutines over the one interpreter.
//!
//! A coroutine is a C_GENERATOR object. While suspended it holds its frame:
//! `elems` is the frame's stack from the function value up, `elems2` the
//! rest (see the G_ slots), and the frame's try handlers after them, three
//! values each. Resuming pushes all of it back on top of the current stack
//! and runs the interpreter until the frame yields (OP_YIELD saves it again)
//! or returns. A generator's `next` / `return` / `throw` resume it; an async
//! function's call starts its coroutine at once and each `await` resumes it
//! from a promise reaction.

use ranger::prelude::*;

use crate::builtins::*;
use crate::value::*;
use crate::vm::*;

// coroutine states (JsObj.pos)
pub const GS_START: int = 0;
pub const GS_YIELD: int = 1;
pub const GS_RUNNING: int = 2;
pub const GS_DONE: int = 3;

// resume modes
pub const GM_NEXT: int = 0;
pub const GM_RETURN: int = 1;
pub const GM_THROW: int = 2;

// the slots of elems2
const G_PC: usize = 0;
const G_THIS: usize = 1;
const G_NEW_TARGET: usize = 2;
const G_FOBJ: usize = 3;
const G_ENV: usize = 4;
const G_ARGS: usize = 5;
/// an async call's promise; an async generator's queue of requests
const G_PROMISE: usize = 6;
/// an async generator waiting on an `await` (true), not on a request
const G_AWAIT: usize = 7;
const G_HANDLERS: usize = 8;

pub const NF_GEN_NEXT: int = 900;
pub const NF_GEN_RETURN: int = 901;
pub const NF_GEN_THROW: int = 902;
pub const NF_ASYNC_OK: int = 903;
pub const NF_ASYNC_ERR: int = 904;
pub const NF_AGEN_NEXT: int = 905;
pub const NF_AGEN_RETURN: int = 906;
pub const NF_AGEN_THROW: int = 907;
pub const NF_AGEN_AWAIT_OK: int = 908;
pub const NF_AGEN_AWAIT_ERR: int = 909;
pub const NF_ASYNC_FROM_SYNC: int = 910;

fn obj_val(o: int) -> Val {
    if o >= 0 {
        Val::Obj(o)
    } else {
        Val::Undef()
    }
}

fn num_of(v: &Val) -> int {
    if let Some(n) = v.as_num() { n as int } else { -1 }
}

impl Vm {
    /// The generator prototypes and the async function prototype.
    pub fn setup_coroutines(&mut self) {
        let op = self.object_proto;
        let fp = self.function_proto;
        let a_tag = self.intern("@@toStringTag");
        // %IteratorPrototype%
        let itp = self.alloc(C_OBJECT, op);
        self.roots.push(itp);
        self.sym_method(itp, A_ITERATOR, "[Symbol.iterator]", NF_ITER_SELF, 0);
        self.iterator_proto = itp;
        let ip = self.iter_proto;
        self.put_proto(ip, itp);
        let sv16 = self.str_val("Array Iterator");
        self.add_prop(ip, a_tag, sv16, P_HIDDEN | P_READONLY);
        // the other built-in iterators: the same machinery, own prototypes
        let mut made: Vec<int> = Vec::new();
        for tagname in vec!["Map Iterator", "Set Iterator", "String Iterator"] {
            let p = self.alloc(C_OBJECT, itp);
            self.roots.push(p);
            self.method(p, "next", NF_ITER_NEXT, 0);
            let sv15 = self.str_val(tagname);
            self.add_prop(p, a_tag, sv15, P_HIDDEN | P_READONLY);
            made.push(p);
        }
        self.map_iter_proto = made[0];
        self.set_iter_proto = made[1];
        self.string_iter_proto = made[2];
        // %GeneratorPrototype%
        let gp = self.alloc(C_OBJECT, itp);
        self.roots.push(gp);
        self.method(gp, "next", NF_GEN_NEXT, 1);
        self.method(gp, "return", NF_GEN_RETURN, 1);
        self.method(gp, "throw", NF_GEN_THROW, 1);
        let sv14 = self.str_val("Generator");
        self.add_prop(gp, a_tag, sv14, P_HIDDEN | P_READONLY);
        self.generator_proto = gp;
        // %GeneratorFunction.prototype%
        // %AsyncIteratorPrototype%, %AsyncGeneratorPrototype% and the
        // async generator functions' prototype
        let a_async_iter = self.intern("@@asyncIterator");
        let aip = self.alloc(C_OBJECT, op);
        self.roots.push(aip);
        self.sym_method(aip, a_async_iter, "[Symbol.asyncIterator]", NF_ITER_SELF, 0);
        let agp = self.alloc(C_OBJECT, aip);
        self.roots.push(agp);
        self.method(agp, "next", NF_AGEN_NEXT, 1);
        self.method(agp, "return", NF_AGEN_RETURN, 1);
        self.method(agp, "throw", NF_AGEN_THROW, 1);
        let sv13 = self.str_val("AsyncGenerator");
        self.add_prop(agp, a_tag, sv13, P_HIDDEN | P_READONLY);
        self.async_generator_proto = agp;
        let agfp = self.alloc(C_OBJECT, fp);
        self.roots.push(agfp);
        self.add_prop(agfp, A_PROTOTYPE, Val::Obj(agp), P_HIDDEN | P_READONLY);
        self.add_prop(agp, A_CONSTRUCTOR, Val::Obj(agfp), P_HIDDEN | P_READONLY);
        let sv12 = self.str_val("AsyncGeneratorFunction");
        self.add_prop(agfp, a_tag, sv12, P_HIDDEN | P_READONLY);
        self.async_generator_function_proto = agfp;
        let gfp = self.alloc(C_OBJECT, fp);
        self.roots.push(gfp);
        self.add_prop(gfp, A_PROTOTYPE, Val::Obj(gp), P_HIDDEN | P_READONLY);
        self.add_prop(gp, A_CONSTRUCTOR, Val::Obj(gfp), P_HIDDEN | P_READONLY);
        let sv11 = self.str_val("GeneratorFunction");
        self.add_prop(gfp, a_tag, sv11, P_HIDDEN | P_READONLY);
        self.generator_function_proto = gfp;
        // %AsyncFunction.prototype%
        let afp = self.alloc(C_OBJECT, fp);
        self.roots.push(afp);
        let sv10 = self.str_val("AsyncFunction");
        self.add_prop(afp, a_tag, sv10, P_HIDDEN | P_READONLY);
        self.async_function_proto = afp;
        let g = self.global;
        self.method(g, "__setAsyncFromSync", NF_ASYNC_FROM_SYNC, 1);
    }

    /// The prototype a closure of `pi` gets.
    pub fn closure_proto(&self, pi: int) -> int {
        let p = &self.protos[pi as usize];
        if p.generator && p.is_async {
            self.async_generator_function_proto
        } else if p.generator {
            self.generator_function_proto
        } else if p.is_async {
            self.async_function_proto
        } else {
            self.function_proto
        }
    }

    /// OP_GEN_START: the top frame (`fi`, stopped at `pc`) becomes a
    /// suspended coroutine; the call answers the generator, or for an async
    /// function, its promise after running to the first `await`.
    pub fn gen_start(&mut self, fi: usize, pc: int) {
        let fo = self.frames[fi].fobj;
        let pi = self.frames[fi].proto;
        let is_async = self.protos[pi as usize].is_async && !self.protos[pi as usize].generator;
        let async_gen = self.protos[pi as usize].is_async && self.protos[pi as usize].generator;
        let mut proto = if async_gen { self.async_generator_proto } else { self.generator_proto };
        if !is_async {
            let p = self.get_obj(fo, A_PROTOTYPE, &Val::Obj(fo));
            if let Some(po) = p.as_obj() {
                proto = po;
            }
        }
        let g = self.alloc(C_GENERATOR, if is_async { -1 } else { proto });
        self.objs[g as usize].func = pi as i32;
        self.frames[fi].gen = g;
        self.frames[fi].pc = pc;
        self.gen_save(g);
        self.objs[g as usize].pos = GS_START as i32;
        if async_gen {
            let q = self.new_array(Vec::new());
            self.put_elem2(g, (G_PROMISE) as int, Val::Obj(q));
        }
        if !is_async {
            self.stack.push(Val::Obj(g));
            return;
        }
        let p = self.new_promise();
        self.put_elem2(g, (G_PROMISE) as int, Val::Obj(p));
        self.temp_roots.push(Val::Obj(g));
        // from the interpreter: the body runs to its first await with the
        // collector free to run, as the caller's frame could
        let safe = self.native_depth == self.gc_free_depth;
        self.async_step_s(g, GM_NEXT, Val::Undef(), safe);
        self.temp_roots.pop();
        self.stack.push(Val::Obj(p));
    }

    /// Moves the top frame, its stack and its handlers into `g` and pops
    /// them.
    pub fn gen_save(&mut self, g: int) {
        let fi = self.frames.len() - 1;
        let bp = self.frames[fi].bp;
        let start = (bp - 2) as usize;
        // the frame's stack into the generator's elements, in place: the
        // buffer still holds (counted) what the last save put there, mostly
        // the same values, so only a changed one is counted
        let e = self.elems_id(g);
        let n_old = self.evecs[e].v.len();
        let n_new = self.stack.len() - start;
        let mut j: usize = 0;
        while j < n_new {
            let x = self.stack[start + j];
            if j < n_old {
                let old = self.evecs[e].v[j];
                if !same_ref(&old, &x) {
                    self.inc(&x);
                    elem_put(&mut self.evecs[e], j as usize, x);
                    self.dec(&old);
                } else {
                    elem_put(&mut self.evecs[e], j as usize, x);
                }
            } else {
                self.inc(&x);
                self.evecs[e].v.push(x);
            }
            j += 1;
        }
        if n_old > n_new {
            while j < n_old {
                let x = self.evecs[e].v[j];
                self.dec(&x);
                j += 1;
            }
            self.evecs[e].v.truncate(n_new);
        }
        self.stack.truncate(start);
        let (pc, this_val, new_target, fobj, env, args_obj) = {
            let f = &self.frames[fi];
            (f.pc, f.this_val.clone(), f.new_target.clone(), f.fobj, f.env, f.args_obj)
        };
        if self.colds[self.objs[g as usize].cold as usize].elems2.len() < G_HANDLERS {
            // first save: the slots made, the promise and the await flag
            // kept where an async function set them
            let promise = if self.colds[self.objs[g as usize].cold as usize].elems2.len() > G_PROMISE { self.colds[self.objs[g as usize].cold as usize].elems2[G_PROMISE].clone() } else { Val::Undef() };
            let awaiting = if self.colds[self.objs[g as usize].cold as usize].elems2.len() > G_AWAIT { self.colds[self.objs[g as usize].cold as usize].elems2[G_AWAIT].clone() } else { Val::Bool(false) };
            let rest: Vec<Val> = vec![Val::Undef(), Val::Undef(), Val::Undef(), Val::Undef(), Val::Undef(), Val::Undef(), promise, awaiting];
            self.put_elems2(g, rest);
        } else if self.colds[self.objs[g as usize].cold as usize].elems2.len() > G_HANDLERS {
            self.cut_elems2(g, G_HANDLERS as int);
        }
        // slots 0..5 (pc, this, new.target, function, env, arguments): the
        // same objects as last time, mostly, so only a changed one is counted
        let c = self.objs[g as usize].cold as usize;
        self.colds[c].elems2[G_PC] = Val::Num(pc as double);
        self.gen_slot(c, G_THIS, this_val);
        self.gen_slot(c, G_NEW_TARGET, new_target);
        self.gen_slot(c, G_FOBJ, obj_val(fobj));
        self.gen_slot(c, G_ENV, obj_val(env));
        self.gen_slot(c, G_ARGS, obj_val(args_obj));
        // the frame's handlers, innermost last
        let depth = fi as int;
        let mut first = self.handlers.len();
        while first > 0 && self.handlers[first - 1].frame >= depth {
            first -= 1;
        }
        let mut h = first;
        while h < self.handlers.len() {
            let cpc = self.handlers[h].catch_pc;
            let sp = self.handlers[h].sp - (start as int);
            let henv = self.handlers[h].env;
            self.push_elem2(g, Val::Num(cpc as double));
            self.push_elem2(g, Val::Num(sp as double));
            self.push_elem2(g, obj_val(henv));
            h += 1;
        }
        self.handlers.truncate(first);
        self.frames.pop();
    }

    /// Slot `k` of the generator's cold `c` becomes `nv`, counted only when
    /// it changed.
    #[inline(always)]
    fn gen_slot(&mut self, c: usize, k: usize, nv: Val) {
        let old = self.colds[c].elems2[k];
        if !same_ref(&old, &nv) {
            self.inc(&nv);
            self.colds[c].elems2[k] = nv;
            self.dec(&old);
        } else {
            self.colds[c].elems2[k] = nv;
        }
    }

    /// Runs `g` from where it stopped with `v` as the value of its `yield`
    /// (mode next), or as an exception (throw) or a return there. Answers
    /// the yielded or returned value; `gen_done` tells which. An exception
    /// out of the coroutine is left thrown.
    pub fn gen_resume(&mut self, g: int, mode: int, v: Val) -> Val {
        self.gen_resume_s(g, mode, v, false)
    }

    /// gen_resume; `safe`: the caller holds nothing unrooted, nor does
    /// anything under it, so the collector may run in the generator's
    /// body (Vm::gc_open)
    pub fn gen_resume_s(&mut self, g: int, mode: int, v: Val, safe: bool) -> Val {
        let state = self.objs[g as usize].pos as int;
        self.gen_done = true;
        self.gen_raw = false;
        if state == GS_RUNNING {
            self.throw_type("Generator is already running");
            return Val::Undef();
        }
        if state == GS_DONE || (state == GS_START && mode != GM_NEXT) {
            self.gen_finish(g);
            if mode == GM_THROW {
                self.throw_val(v);
                return Val::Undef();
            }
            return if mode == GM_RETURN { v } else { Val::Undef() };
        }
        let base = self.frames.len() as int;
        let start = self.stack.len() as int;
        // the saved stack back onto the stack; the buffer keeps its counts
        // until the next save or the end
        let e = self.elems_id(g);
        let ns = self.evecs[e].v.len();
        let mut j: usize = 0;
        while j < ns {
            let x = self.evecs[e].v[j];
            self.stack.push(x);
            j += 1;
        }
        let gc = self.objs[g as usize].cold as usize;
        let r_args = self.colds[gc].elems2[G_ARGS];
        let r_fobj = self.colds[gc].elems2[G_FOBJ];
        let r_pc = self.colds[gc].elems2[G_PC];
        let r_env = self.colds[gc].elems2[G_ENV];
        let r_this = self.colds[gc].elems2[G_THIS];
        let r_nt = self.colds[gc].elems2[G_NEW_TARGET];
        let nrest = self.colds[gc].elems2.len();
        let args_obj = obj_of(&r_args);
        let gp = self.objs[g as usize].func as int;
        unpack_code(&mut self.protos[gp as usize]);
        self.frames.push(Frame {
            proto: self.objs[g as usize].func as int,
            fobj: obj_of(&r_fobj),
            pc: num_of(&r_pc),
            bp: start + 2,
            env: obj_of(&r_env),
            this_val: r_this,
            new_target: r_nt,
            args_obj: args_obj,
            construct: false,
            gen: g,
            ret: -1,
            mv_from: -1,
            mv_to: -1,
        });
        let mut i = G_HANDLERS;
        while i + 2 < nrest {
            let c = self.objs[g as usize].cold as usize;
            let hpc = num_of(&self.colds[c].elems2[i]);
            let hsp = num_of(&self.colds[c].elems2[i + 1]);
            let henv = obj_of(&self.colds[c].elems2[i + 2]);
            self.handlers.push(Handler {
                frame: base,
                catch_pc: hpc,
                sp: start + hsp,
                env: henv,
            });
            i += 3;
        }
        self.objs[g as usize].pos = GS_RUNNING as i32;
        if state == GS_YIELD {
            self.stack.push(v);
            self.stack.push(Val::Num(mode as double));
        }
        self.gen_yielded = false;
        if safe {
            self.temp_roots.push(Val::Obj(g));
        }
        let gd = self.gc_open(safe);
        self.native_depth += 1;
        self.run(base);
        self.native_depth -= 1;
        self.gc_close(gd);
        if safe {
            self.temp_roots.pop();
        }
        if self.suspended {
            // its slice ran out (a promise job's async step at the top,
            // run_jobs): the frame stays, gen_after ends the resume later
            return Val::Undef();
        }
        self.gen_after(g)
    }

    /// The end of gen_resume_s once the coroutine's frame has stopped: its
    /// state from how it stopped (yield, return, throw); the value it gave.
    pub fn gen_after(&mut self, g: int) -> Val {
        let yielded = self.gen_yielded;
        self.gen_yielded = false;
        if self.throwing {
            self.gen_finish(g);
            self.gen_done = true;
            return Val::Undef();
        }
        let r = self.stack.pop().unwrap();
        if yielded {
            self.objs[g as usize].pos = GS_YIELD as i32;
            self.gen_done = false;
        } else {
            self.gen_finish(g);
            self.gen_done = true;
            self.gen_raw = false;
        }
        r
    }

    fn gen_finish(&mut self, g: int) {
        self.objs[g as usize].pos = GS_DONE as i32;
        self.put_elems(g, Vec::new());
        let n = self.colds[self.objs[g as usize].cold as usize].elems2.len();
        if n > G_HANDLERS {
            self.cut_elems2(g, (G_HANDLERS) as int);
        }
    }

    /// OP_YIELD in the frame `fi` stopped at `pc`: saves the coroutine and
    /// hands `v` to its resumer.
    pub fn gen_yield(&mut self, fi: usize, pc: int, v: Val, kind: int) {
        let g = self.frames[fi].gen;
        self.frames[fi].pc = pc;
        self.gen_save(g);
        self.stack.push(v);
        self.gen_yielded = true;
        self.gen_raw = kind == 1;
        self.gen_awaiting = kind == 2;
    }

    pub fn iter_result(&mut self, v: Val, done: bool) -> Val {
        let r = self.new_object();
        self.add_own(r, A_VALUE, v, 0);
        self.add_own(r, A_DONE, Val::Bool(done), 0);
        Val::Obj(r)
    }

    /// The `yield*` slot on top of the stack as a pair [iter, next]: the
    /// iterator's `next` is read once, when the slot is first used; -1
    /// when reading it threw.
    pub fn star_pair(&mut self) -> int {
        let n = self.stack.len();
        let s = self.stack[n - 1].clone();
        let so = obj_of(&s);
        if so >= 0 && self.objs[so as usize].class == C_ENV {
            return so;
        }
        let a = self.intern("next");
        let m = self.get(&s, a);
        if self.throwing {
            return -1;
        }
        let p = self.alloc(C_ENV, -1);
        self.push_elem(p, s);
        self.push_elem(p, m);
        self.stack[n - 1] = Val::Obj(p);
        p
    }

    /// One `yield*` step: [iter, received, mode]; see OP_YIELD_STAR. Answers
    /// 0 to yield the result now on the stack, 1 when done (the value
    /// replaces the iterator), 2 to return with the value.
    pub fn yield_star_step(&mut self) -> int {
        let mode = num_of(&self.stack.pop().unwrap());
        let received = self.stack.pop().unwrap();
        let pr = self.star_pair();
        if pr < 0 {
            return 0;
        }
        let it = self.evecs[self.objs[pr as usize].elems as usize].v[0].clone();
        let name = if mode == GM_THROW {
            "throw"
        } else if mode == GM_RETURN {
            "return"
        } else {
            "next"
        };
        let mut m = self.evecs[self.objs[pr as usize].elems as usize].v[1].clone();
        if mode != GM_NEXT {
            let a = self.intern(name);
            m = self.get(&it, a);
        }
        if self.throwing {
            return 0;
        }
        if mode == GM_NEXT {
            // a generator with %GeneratorPrototype%.next: resumed here, as
            // that native would (no call, and no result object when it ends)
            let io = obj_of(&it);
            let mo = obj_of(&m);
            if io >= 0 && mo >= 0 && self.objs[mo as usize].class == C_NATIVE && (self.objs[mo as usize].func as int) == NF_GEN_NEXT && self.objs[io as usize].class == C_GENERATOR && !self.protos[self.objs[io as usize].func as usize].is_async {
                if self.stack_exhausted() {
                    self.throw_range("Maximum call stack size exceeded");
                    return 0;
                }
                let v = self.gen_resume_s(io, GM_NEXT, received, false);
                if self.throwing {
                    return 0;
                }
                if self.gen_done {
                    let n = self.stack.len();
                    self.stack[n - 1] = v;
                    return 1;
                }
                // an inner yield* hands on its own inner result as it is
                let r = if self.gen_raw { v } else { self.iter_result(v, false) };
                self.stack.push(r);
                return 0;
            }
        }
        if m.is_undef() || m.is_null() {
            if mode == GM_RETURN {
                self.stack.push(received);
                return 2;
            }
            if mode == GM_THROW {
                // the protocol is broken: close the inner iterator
                self.iter_close(&it);
                if !self.throwing {
                    self.throw_type("The iterator does not provide a 'throw' method");
                }
                return 0;
            }
        }
        let r = self.call_fixed(m, it, 1, received, Val::Undef(), Val::Undef());
        if self.throwing {
            return 0;
        }
        if !is_obj(&r) {
            self.throw_type("Iterator result is not an object");
            return 0;
        }
        let done = self.get(&r, A_DONE);
        if self.throwing {
            return 0;
        }
        if self.truthy_v(&done) {
            let v = self.get(&r, A_VALUE);
            if mode == GM_RETURN {
                self.stack.push(v);
                return 2;
            }
            let n = self.stack.len();
            self.stack[n - 1] = v;
            return 1;
        }
        self.stack.push(r);
        0
    }

    /// OP_ASTAR_CALL: true to its b (a return without a `return` method).
    pub fn astar_call(&mut self) -> bool {
        let mode = num_of(&self.stack.pop().unwrap());
        let received = self.stack.pop().unwrap();
        let pr = self.star_pair();
        if pr < 0 {
            return false;
        }
        let it = self.evecs[self.objs[pr as usize].elems as usize].v[0].clone();
        let name = if mode == GM_THROW {
            "throw"
        } else if mode == GM_RETURN {
            "return"
        } else {
            "next"
        };
        let mut m = self.evecs[self.objs[pr as usize].elems as usize].v[1].clone();
        if mode != GM_NEXT {
            let a = self.intern(name);
            m = self.get(&it, a);
        }
        if self.throwing {
            return false;
        }
        if m.is_undef() || m.is_null() {
            if mode == GM_RETURN {
                self.stack.push(received);
                return true;
            }
            if mode == GM_THROW {
                self.iter_close(&it);
                if !self.throwing {
                    self.throw_type("The iterator does not provide a 'throw' method");
                }
                return false;
            }
        }
        let r = self.call_fixed(m, it, 1, received, Val::Undef(), Val::Undef());
        if self.throwing {
            return false;
        }
        self.stack.push(Val::Num(mode as double));
        self.stack.push(r);
        false
    }

    /// OP_ASTAR_DONE: 1 to its a, 2 to its b, 0 on.
    pub fn astar_done(&mut self) -> int {
        let r = self.stack.pop().unwrap();
        let mode = num_of(&self.stack.pop().unwrap());
        if !is_obj(&r) {
            self.throw_type("Iterator result is not an object");
            return 0;
        }
        let done = self.get(&r, A_DONE);
        if self.throwing {
            return 0;
        }
        let v = self.get(&r, A_VALUE);
        if self.throwing {
            return 0;
        }
        if self.truthy_v(&done) {
            if mode == GM_RETURN {
                self.stack.push(v);
                return 2;
            }
            let n = self.stack.len();
            self.stack[n - 1] = v;
            return 1;
        }
        self.stack.push(v);
        0
    }

    /// Calls `it.return()` when there is one (closing an iterator early).
    pub fn iter_close(&mut self, it: &Val) {
        if !is_obj(it) {
            return;
        }
        let io = obj_of(it);
        if self.objs[io as usize].class == C_ITER {
            // one of the engine's has nothing to close; an iter_open one
            // not spent closes the iterator in it
            let pair = self.objs[io as usize].env as int;
            if self.objs[io as usize].pos == ITER_WRAPPED && pair >= 0 {
                self.put_env(io, -1);
                let inner = self.evecs[self.objs[pair as usize].elems as usize].v[0].clone();
                self.temp_roots.push(inner.clone());
                self.iter_close(&inner);
                self.temp_roots.pop();
            }
            return;
        }
        let a = self.intern("return");
        let m = self.get(it, a);
        if self.throwing || !self.is_callable(&m) {
            return;
        }
        let r = self.call_fixed(m, it.clone(), 0, Val::Undef(), Val::Undef(), Val::Undef());
        if !self.throwing && !is_obj(&r) {
            self.throw_type("Iterator result is not an object");
        }
    }

    /// Resumes an async call's coroutine and wires the next `await`.
    pub fn async_step(&mut self, g: int, mode: int, v: Val) {
        self.async_step_s(g, mode, v, false);
    }

    /// async_step; `safe` as in gen_resume_s (`g` is rooted, and with it
    /// its promise)
    pub fn async_step_s(&mut self, g: int, mode: int, v: Val, safe: bool) {
        let r = self.gen_resume_s(g, mode, v, safe);
        if self.suspended {
            // the slice ran out in the body: async_after goes on (run_jobs)
            return;
        }
        self.async_after(g, r);
    }

    /// The end of async_step_s once the body has stopped with `r`: the
    /// call's promise settled, or the next `await` wired.
    pub fn async_after(&mut self, g: int, r: Val) {
        let p = obj_of(&self.colds[self.objs[g as usize].cold as usize].elems2[G_PROMISE].clone());
        if self.terminated {
            // past the time limit: the exception leaves the call
            return;
        }
        if self.throwing {
            self.throwing = false;
            let e = self.exc.clone();
            self.exc = Val::Undef();
            if p >= 0 {
                self.settle(p, 2, e);
            }
            return;
        }
        if self.gen_done {
            if p >= 0 {
                self.settle(p, 1, r);
            }
            return;
        }
        // await r: resume with its outcome
        let awaited = if self.class_of(&r) == C_PROMISE {
            obj_of(&r)
        } else {
            let q = self.new_promise();
            self.settle(q, 1, r);
            q
        };
        let ok = self.native_fn("", NF_ASYNC_OK, 1);
        self.put_env(ok, g);
        let err = self.native_fn("", NF_ASYNC_ERR, 1);
        self.put_env(err, g);
        self.promise_then(awaited, Val::Obj(ok), Val::Obj(err));
    }

    /// Runs an async generator through its queued requests: each resumes
    /// it, an `await` suspends the run until the awaited promise settles,
    /// a yield or the end answers the first request.
    pub fn agen_run(&mut self, g: int, mode0: int, v0: Val, after_await: bool) {
        let mut mode = mode0;
        let mut v = v0;
        let mut resuming = after_await;
        loop {
            let q = obj_of(&self.colds[self.objs[g as usize].cold as usize].elems2[G_PROMISE].clone());
            if q < 0 {
                return;
            }
            if !resuming {
                if self.evecs[self.objs[q as usize].elems as usize].v.is_empty() {
                    return;
                }
                let req = obj_of(&self.evecs[self.objs[q as usize].elems as usize].v[0].clone());
                mode = num_of(&self.evecs[self.objs[req as usize].elems as usize].v[0].clone());
                v = self.evecs[self.objs[req as usize].elems as usize].v[1].clone();
            }
            resuming = false;
            self.temp_roots.push(Val::Obj(g));
            let r = self.gen_resume(g, mode, v.clone());
            self.temp_roots.pop();
            let q2 = obj_of(&self.colds[self.objs[g as usize].cold as usize].elems2[G_PROMISE].clone());
            if q2 < 0 || self.evecs[self.objs[q2 as usize].elems as usize].v.is_empty() {
                return;
            }
            let req = obj_of(&self.evecs[self.objs[q2 as usize].elems as usize].v[0].clone());
            let p = obj_of(&self.evecs[self.objs[req as usize].elems as usize].v[2].clone());
            if self.terminated {
                return;
            }
            if self.throwing {
                self.throwing = false;
                let e = self.exc.clone();
                self.exc = Val::Undef();
                self.remove_elem(q2, (0) as int);
                self.settle(p, 2, e);
                continue;
            }
            if !self.gen_done && self.gen_awaiting {
                self.gen_awaiting = false;
                self.put_elem2(g, (G_AWAIT) as int, Val::Bool(true));
                let awaited = if self.class_of(&r) == C_PROMISE {
                    obj_of(&r)
                } else {
                    let w = self.new_promise();
                    self.settle(w, 1, r);
                    w
                };
                let ok = self.native_fn("", NF_AGEN_AWAIT_OK, 1);
                self.put_env(ok, g);
                let err = self.native_fn("", NF_AGEN_AWAIT_ERR, 1);
                self.put_env(err, g);
                self.promise_then(awaited, Val::Obj(ok), Val::Obj(err));
                return;
            }
            let done = self.gen_done;
            self.remove_elem(q2, (0) as int);
            let res = self.iter_result(r, done);
            self.settle(p, 1, res);
        }
    }

    pub fn call_native_co(&mut self, id: int, fobj: int, this: Val, args: &Vec<Val>) -> Val {
        let a0 = if args.is_empty() { Val::Undef() } else { args[0].clone() };
        if id == NF_AGEN_AWAIT_OK || id == NF_AGEN_AWAIT_ERR {
            let g = self.objs[fobj as usize].env as int;
            self.put_elem2(g, (G_AWAIT) as int, Val::Bool(false));
            self.agen_run(g, if id == NF_AGEN_AWAIT_OK { GM_NEXT } else { GM_THROW }, a0, true);
            return Val::Undef();
        }
        if id == NF_ASYNC_FROM_SYNC {
            self.async_from_sync = obj_of(&a0);
            if self.async_from_sync >= 0 {
                self.roots.push(self.async_from_sync);
            }
            return Val::Undef();
        }
        if id == NF_AGEN_NEXT || id == NF_AGEN_RETURN || id == NF_AGEN_THROW {
            let p = self.new_promise();
            let g = obj_of(&this);
            let ok = g >= 0 && self.objs[g as usize].class == C_GENERATOR && {
                let pi = self.objs[g as usize].func as usize;
                self.protos[pi].is_async && self.protos[pi].generator
            };
            if !ok {
                let e = self.new_error(self.type_error_proto, "AsyncGenerator method called on incompatible receiver");
                self.settle(p, 2, Val::Obj(e));
                return Val::Obj(p);
            }
            let mode = if id == NF_AGEN_RETURN {
                GM_RETURN
            } else if id == NF_AGEN_THROW {
                GM_THROW
            } else {
                GM_NEXT
            };
            let req = self.new_array(vec![Val::Num(mode as double), a0, Val::Obj(p)]);
            let q = obj_of(&self.colds[self.objs[g as usize].cold as usize].elems2[G_PROMISE].clone());
            self.push_elem(q, Val::Obj(req));
            let idle = self.objs[g as usize].pos != GS_RUNNING as i32 && !self.truthy_v(&self.colds[self.objs[g as usize].cold as usize].elems2[G_AWAIT].clone());
            if idle && self.evecs[self.objs[q as usize].elems as usize].v.len() == 1 {
                self.agen_run(g, GM_NEXT, Val::Undef(), false);
            }
            return Val::Obj(p);
        }
        if id == NF_ASYNC_OK || id == NF_ASYNC_ERR {
            let g = self.objs[fobj as usize].env as int;
            self.async_step(g, if id == NF_ASYNC_OK { GM_NEXT } else { GM_THROW }, a0);
            return Val::Undef();
        }
        let g = obj_of(&this);
        if g < 0 || self.objs[g as usize].class != C_GENERATOR || self.protos[self.objs[g as usize].func as usize].is_async {
            self.throw_type("next method called on incompatible receiver");
            return Val::Undef();
        }
        let mode = if id == NF_GEN_RETURN {
            GM_RETURN
        } else if id == NF_GEN_THROW {
            GM_THROW
        } else {
            GM_NEXT
        };
        let top = self.nat_top;
        let r = self.gen_resume_s(g, mode, a0, top);
        if self.throwing {
            return Val::Undef();
        }
        if self.gen_raw && !self.gen_done {
            return r;
        }
        let done = self.gen_done;
        self.iter_result(r, done)
    }
}

impl Vm {
    /// Closes `it` after an exception, which stays the one thrown.
    pub fn iter_close_on_throw(&mut self, it: &Val) {
        let e = self.exc.clone();
        self.throwing = false;
        self.exc = Val::Undef();
        self.temp_roots.push(e.clone());
        self.iter_close(it);
        self.temp_roots.pop();
        self.throwing = true;
        self.exc = e;
    }

    /// `new Map(iterable)` / `new Set(iterable)` the general way: each
    /// entry through `adder`, the iterator closed when one fails.
    pub fn fill_collection(&mut self, m: int, src: &Val, adder: Val, is_map: bool) {
        let it = self.iter_open(src);
        if self.throwing {
            return;
        }
        self.temp_roots.push(it.clone());
        loop {
            let next = self.iter_next(&it);
            if self.throwing {
                break;
            }
            let v = match next {
                Some(x) => x,
                None => break,
            };
            if is_map {
                if !is_obj(&v) {
                    self.throw_type("Iterator value is not an entry object");
                    self.iter_close_on_throw(&it);
                    break;
                }
                let k = self.get_index(&v, 0);
                let val = if self.throwing { Val::Undef() } else { self.get_index(&v, 1) };
                if !self.throwing {
                    self.call_fixed(adder.clone(), Val::Obj(m), 2, k, val, Val::Undef());
                }
            } else {
                self.call_fixed(adder.clone(), Val::Obj(m), 1, v, Val::Undef(), Val::Undef());
            }
            if self.throwing {
                self.iter_close_on_throw(&it);
                break;
            }
        }
        self.temp_roots.pop();
    }
}

/// Whether two values hold the same counted reference (the same object or
/// string handle), or neither holds one.
fn same_ref(a: &Val, b: &Val) -> bool {
    if let Some(x) = a.as_obj() {
        if let Some(y) = b.as_obj() {
            return x == y;
        }
        return false;
    }
    if let Some(x) = a.as_str() {
        if let Some(y) = b.as_str() {
            return x == y;
        }
        return false;
    }
    !matches!(b.kind(), VK::Obj(_) | VK::Str(_))
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The register machine: runs the register code regs.rs makes, in place of
//! `Vm::run` when `Vm.regs` is set.
//!
//! A frame's slots stay on the stack from `bp` to `bp + fsize` while it
//! runs. An op without a register form runs its stack handler (`step`) on
//! the frame's window: the stack is cut at the window's top first and
//! padded back after. A call cuts the stack after its arguments, so the
//! callee's frame starts there, and its result lands in the slot of f.

use ranger::prelude::*;

use crate::ops::*;
use crate::regs::*;
use crate::value::*;
use crate::vm::*;

/// prototypes a chain cache entry follows, at most (a parser's class
/// hierarchy, such as Babel's, is about ten deep)
pub const PIC_DEPTH: int = 12;
/// ints per prototype-chain cache entry (Vm.pic): the receiver's shape, the
/// chain epoch (Vm.chain_epoch), the depth, the slot (-1: absent, the chain ends there), 1
/// for an accessor, then each prototype and its shape; a site's first
/// entry's last int is whose turn it is to be refilled
pub const PIC_W: int = 5 + 2 * PIC_DEPTH + 1;
/// entries per site, filled in turn
pub const PIC_WAYS: int = 4;
/// entries of the shared chain cache (Vm.pic_mega, a power of two): what a
/// site whose ways all miss (more receiver shapes than PIC_WAYS, such as
/// `node.nodeType` over many kinds of element) finds by receiver shape and
/// property; an entry is a way's ints with the property in its last int
pub const PIC_MEGA: int = 2048;

/// R_GET_METHOD's c at or below this: an mcache entry (MC_BASE - c)
pub const MC_BASE: int = -100000;

/// Entries of Vm.own_tab.
const OWN_N: int = 1024;

/// Ints in a function's row of Vm.ctab.
pub const CT_W: usize = 8;

impl Vm {
    /// Register x of the frame at bp: a slot, or a constant when negative.
    #[inline(always)]
    pub fn rget(&self, bp: int, x: int) -> &Val {
        if x >= 0 {
            let i = (bp + x) as usize;
            // a register operand is below the frame's fsize and rrun keeps
            // the stack at least bp + fsize long (frame head, call_result,
            // r_win, r_call_slow pad it back)
            val_at(&self.stack, i)
        } else {
            let i = (-1 - x) as usize;
            // translate() makes constant operands from kvals indices
            val_at(&self.kvals, i)
        }
    }

    /// Object `o`, unchecked: callers pass ids read from live values.
    #[inline(always)]
    pub fn ob(&self, o: int) -> &JsObj {
        // object ids in values point at slots that stay allocated while
        // referenced (freed slots are only reused once unreferenced)
        obj_at(&self.objs, o as usize)
    }

    /// The scope `depth` levels out from frame fi's (fi is the running
    /// frame): Vm::get_env without looking the frame up again.
    #[inline(always)]
    pub fn env_of(&self, fi: usize, depth: int) -> int {
        let mut e = self.frames[fi].env;
        let mut d = depth;
        // past the outermost scope: -1 (only code no compiler writes, a
        // damaged code cache unit, gets there; env_slot answers undefined)
        while d > 0 && e >= 0 {
            e = self.ob(e).proto as int;
            d -= 1;
        }
        e
    }

    /// Vm::ic_slot for a global read (any data property), its lookups
    /// unchecked: the shape ids and key indexes come from the object and
    /// are checked against the shape's key count.
    #[inline(always)]
    pub fn global_ic(&self, g: int, atom: int, c: int) -> int {
        let sh = self.ob(g).shape as int;
        if c >= 65536 {
            return if (c >> 16) == sh { c & 65535 } else { -1 };
        }
        let sd = shape_at(&self.shapes, sh as usize);
        if c >= 0 && c < sd.nkeys {
            let s = shape_at(&self.shapes, sd.kref as usize);
            if *int_at(&s.keys, c as usize) == atom && (*int_at(&s.attrs, c as usize) & P_ACCESSOR) == 0 {
                return c;
            }
        }
        -1
    }

    /// Slot `k` of scope `e`: the compiler resolved it against the scope
    /// the closure was made in; a scope or slot that is not there (code no
    /// compiler writes) reads as undefined.
    #[inline(always)]
    pub fn env_slot(&self, e: int, k: int) -> Val {
        if e < 0 {
            return Val::Undef();
        }
        let ev = self.ob(e).elems as usize;
        // a scope gets its slots when it is made (renter, PUSH_ENV) and
        // keeps them while a closure or frame refers to it
        let v = &evec_at(&self.evecs, ev).v;
        if (k as usize) >= v.len() {
            return Val::Undef();
        }
        *val_at(v, k as usize)
    }

    /// Slot `k` of scope `e` takes `v` (Vm::put_elem unchecked, as
    /// env_slot): counts change only when a value on either side is on
    /// the heap.
    #[inline(always)]
    pub fn env_put(&mut self, e: int, k: int, v: Val) {
        if e < 0 {
            return;
        }
        let ev = self.ob(e).elems as usize;
        if (k as usize) >= evec_at(&self.evecs, ev).v.len() {
            // as env_slot: not a slot of the scope
            return;
        }
        let old = *val_at(&evec_at(&self.evecs, ev).v, k as usize);
        if is_heap(&v) || is_heap(&old) {
            self.put_elem(e, k, v);
            return;
        }
        elem_put_in(evec_mut(&mut self.evecs, ev), k as usize, v);
    }

    /// Register slot `i` (absolute) takes `v`, unchecked like rget.
    #[inline(always)]
    pub fn rset(&mut self, i: usize, v: Val) {
        // as rget
        val_put(&mut self.stack, i, v);
    }

    /// The arithmetic op at pc of frame fi took its slow path: the JIT
    /// stops speculating that it sees numbers there (wjit.rs Cg.spec).
    #[inline(never)]
    pub fn note_nonnum(&mut self, fi: usize, pc: int) {
        let pi = self.frames[fi].proto as usize;
        let ri = self.protos[pi].rbase + pc;
        jit_note_nonnum(self, pi, ri);
    }

    /// A back edge to pc with the JIT on: once the function is hot its
    /// compiled code (wjit.rs) runs from pc; the pc the interpreter goes on
    /// at, or -1 when the time slice ended there (the frame is stopped).
    pub fn jit_run(&mut self, pi: usize, rb: int, bp: int, fi: usize, pc: int) -> int {
        let ri = (rb + pc) as usize;
        while self.jit_miss.len() <= ri {
            self.jit_miss.push(0);
        }
        if self.jit_miss[ri] > JIT_MISS_MAX {
            return pc;
        }
        while self.jit_hot.len() <= pi {
            self.jit_hot.push(0);
        }
        if self.jit_hot[pi] < self.jit_min {
            self.jit_hot[pi] += 1;
            return pc;
        }
        self.jit_go(pi, bp, fi, pc, true)
    }

    /// R_DEFINE_FIELD on a plain object whose transition the op's c caches:
    /// done, true (the interpreter and compiled code; false: r_define_field)
    pub fn define_field_cached(&mut self, pi: usize, bp: int, pc: int, w0: int, w1: int, w2: int) -> bool {
        if let Some(o) = (self.rget(bp, w1)).as_obj() {
            let c = self.protos[pi].code[pc as usize].c;
            let ob = self.ob(o);
            if c >= 0 && ((c >> 16) as int) == ob.shape as int && ob.class == C_OBJECT && ob.extensible {
                let v = *self.rget(bp, w2);
                self.objs[o as usize].shape = c & 65535;
                let most = self.shapes[self.holder((c & 65535) as int)].keys.len();
                slot_room(&mut self.objs[o as usize], most);
                self.push_val(o, v);
                return true;
            }
        }
        false
    }

    /// A call by the interpreter of function pi (its frame entered at pc):
    /// its compiled code runs from there when it has some, or once called
    /// jit_call_min times (a function without a loop is compiled only for
    /// calls this many; its module costs more than a few interpreted runs)
    pub fn jit_call_run(&mut self, pi: usize, rb: int, bp: int, fi: usize, pc: int) -> int {
        if !jit_compiled(self, pi) {
            while self.jit_hot_call.len() <= pi {
                self.jit_hot_call.push(0);
            }
            if self.jit_hot_call[pi] < self.jit_call_min {
                self.jit_hot_call[pi] += 1;
                return pc;
            }
        }
        self.jit_run(pi, rb, bp, fi, pc)
    }

    /// Runs the compiled code of function pi from pc: the pc to go on at,
    /// -1 the time slice ended (the frame is stopped), -2 an op threw (the
    /// frame's pc is set), -3 frames changed (go on with the top one).
    pub fn jit_go(&mut self, pi: usize, bp: int, fi: usize, pc: int, head: bool) -> int {
        let budget = if self.checking { SLICE_TICKS } else { 1073741824 };
        let r = jit_enter(self, pi, bp, pc, budget, head);
        if r >= 0 || r == -2 || r == -3 {
            return r;
        }
        // the budget ran out: read the clock at this back edge
        let at = -4 - r;
        if self.checking {
            self.ticks = 1;
            if self.brk(fi, at) {
                return -1;
            }
        }
        at
    }

    /// The atom of the property op at pc (its stack op's operand).
    pub fn ratom(&self, pi: usize, pc: int) -> int {
        let op = self.protos[pi].code[pc as usize];
        if (op.code as int) == OP_GET_LOCAL_PROP {
            (op.b as int)
        } else {
            (op.a as int)
        }
    }

    /// Stack ops the register code runs on the window that `step` does
    /// not do (run() does them); true when the frame changed.
    pub fn win_op(&mut self, op: Op, pi: usize, bp: int, fi: usize, pc: &mut int) -> bool {
        match (op.code as int) {
            OP_SET_PROP => {
                let val = self.pop();
                let target = self.pop();
                self.set(&target, (op.a as int), val.clone());
                self.stack.push(val);
            }
            OP_SET_ELEM => {
                let val = self.pop();
                let k = self.pop();
                let target = self.pop();
                self.set_elem(&target, &k, val.clone());
                self.stack.push(val);
            }
            OP_GET_METHOD_ELEM => {
                let k = self.pop();
                let v = self.pop();
                let f = self.get_elem(&v, &k);
                self.stack.push(f);
                self.stack.push(v);
            }
            OP_ADD_ENV_POP => {
                self.add_env_pop(op);
            }
            OP_ADD_PROP_POP => {
                self.add_prop_pop(op);
            }
            OP_DEFINE_FIELD => {
                // a public field defined as Vm::step's case does it, its
                // throws (a fixed property, a non-extensible object) and
                // private fields left to step
                let o = if op.b == 1 || self.stack.len() < 2 { -1 } else { obj_of(&self.stack[self.stack.len() - 2]) };
                if o < 0 {
                    return self.step(op, pi, bp, fi, pc);
                }
                let slot = self.find(o, op.a as int);
                if (slot >= 0 && (self.attr_at(o, slot) & P_FIXED) != 0) || (slot < 0 && !self.objs[o as usize].extensible && self.objs[o as usize].class == C_OBJECT) {
                    return self.step(op, pi, bp, fi, pc);
                }
                let v = self.pop();
                self.define(o, (op.a as int), v, 0);
            }
            _ => {
                return self.step(op, pi, bp, fi, pc);
            }
        }
        false
    }

    /// `x += v` on a closure variable (R_ADD_ENV): w1 the old value, w2
    /// what is added, w3 the env index, the depth in w0's sub byte.
    #[inline(never)]
    pub fn r_add_env(&mut self, bp: int, fi: usize, pc: int, w0: int, w1: int, w2: int, w3: int) {
        let depth = (w0 >> 8) & 255;
        let va_ = *self.rget(bp, w1); let vb_ = *self.rget(bp, w2);
        if va_.is_num() && vb_.is_num() { let x = va_.num(); let y = vb_.num();
            let r = x + y;
            let e = self.get_env(depth);
            self.put_elem(e, w3, Val::NumC(r));
            return;
        }
        self.frames[fi].pc = pc + 1;
        let a = self.rget(bp, w1).clone();
        let b = self.rget(bp, w2).clone();
        self.add_env(depth, w3, a, b);
    }

    /// `o[k]` as a method (R_GET_METHOD_ELEM): f to dst, o to dst + 1.
    #[inline(never)]
    pub fn r_get_method_elem(&mut self, bp: int, fi: usize, pc: int, w1: int, w2: int, w3: int) {
        self.frames[fi].pc = pc + 1;
        let v = self.rget(bp, w2).clone();
        let k = self.rget(bp, w3).clone();
        let mut f = Val::Undef();
        let mut done = false;
        if let Some(o) = (&v).as_obj() { if let Some(n) = (&k).as_num() {
            let ob = &self.objs[o as usize];
            if ob.class == C_ARRAY {
                let i = n as int;
                if i >= 0 && i < (self.evecs[ob.elems as usize].v.len() as int) && (i as double) == n {
                    f = self.evecs[ob.elems as usize].v[i as usize].clone();
                    done = true;
                }
            }
        }}
        if !done {
            f = self.get_elem(&v, &k);
        }
        if !self.throwing {
            self.stack[(bp + w1) as usize] = f;
            self.stack[(bp + w1 + 1) as usize] = v;
        }
    }

    /// R_TONUM / R_INC on a value that is not a number: kind 0 ToNumeric,
    /// 1 minus, 2 + 1, 3 - 1, 4 ToNumber (unary +).
    #[inline(never)]
    pub fn r_unary_slow(&mut self, bp: int, fi: usize, pc: int, kind: int, w1: int, w2: int) {
        self.frames[fi].pc = pc + 1;
        let v = self.rget(bp, w2).clone();
        let r = if kind == 0 || kind == 4 {
            if kind == 4 && self.class_of(&v) == C_BIGINT {
                self.throw_type("Cannot convert a BigInt value to a number");
                return;
            }
            self.to_numeric(v)
        } else if kind == 1 {
            self.neg_val(v)
        } else {
            self.inc_val(v, if kind == 2 { 1.0 } else { -1.0 })
        };
        if !self.throwing {
            self.stack[(bp + w1) as usize] = r;
        }
    }

    /// R_CHECK 3 and 4: the object in slot w1 made its string (OP_TOSTR).
    #[inline(never)]
    pub fn r_tostr(&mut self, bp: int, w1: int, add: bool) {
        let v = self.stack[(bp + w1) as usize];
        let r = self.tostr_op(v, add);
        if !self.throwing {
            self.rset((bp + w1) as usize, r);
        }
    }

    /// R_NEW_ARRAY 1: the n values from slot w1 on joined into one string,
    /// which takes slot w1 (OP_CONCAT).
    #[inline(never)]
    pub fn r_concat(&mut self, bp: int, fi: usize, pc: int, w1: int, n: int) {
        self.frames[fi].pc = pc + 1;
        let r = self.concat_vals(bp + w1, n);
        if !self.throwing {
            self.rset((bp + w1) as usize, r);
        }
    }

    /// R_CHECK's error: a let/const read too early (kind 0, `name` its
    /// constant), destructuring null / undefined (1) or a second super(…)
    /// (2).
    #[inline(never)]
    pub fn r_check_fail(&mut self, pi: usize, kind: int, name: int) {
        if kind == 0 {
            let n = self.protos[pi].consts[name as usize].clone();
            let ns = self.to_string(&n);
            self.throw_ref(format!("Cannot access '{}' before initialization", ns).as_str());
        } else if kind == 1 {
            self.throw_type("Cannot destructure 'undefined' or 'null'");
        } else {
            self.throw_ref("Super constructor may only be called once");
        }
    }

    /// Before suspended frames go on (Engine::resume, maybe in an engine
    /// restored from a snapshot, which keeps no register code): every
    /// running frame's function in register code, as a return goes
    /// straight into its caller's.
    pub fn translate_frames(&mut self) -> bool {
        let mut i = 0;
        while i < self.frames.len() {
            let pi = self.frames[i].proto as usize;
            if self.protos[pi].rstate == 0 {
                if self.protos[pi].lazy != 0 && !self.lazy_compile(pi) {
                    return false;
                }
                if !self.renter_translate(pi) {
                    return false;
                }
            }
            i += 1;
        }
        true
    }

    /// Runs frames until the frame count falls back to `base`.
    pub fn rrun(&mut self, base: int) {
        self.rrun_loop(base);
        if self.terminated && self.throwing {
            // stopped at a branch past the deadline: the frames go
            self.unwind(base);
        }
    }

    fn rrun_loop(&mut self, base: int) {
        self.check_native_stack();
        'frames: loop {
            if self.throwing {
                if !self.unwind(base) {
                    return;
                }
            }
            if (self.frames.len() as int) <= base {
                return;
            }
            if self.checking && self.frame_brk() {
                return;
            }
            let mut fi = self.frames.len() - 1;
            let mut pi = self.frames[fi].proto as usize;
            let mut bp = self.frames[fi].bp;
            let mut pc = self.frames[fi].pc;
            if self.protos[pi].rstate == 0 {
                if self.protos[pi].lazy != 0 && !self.lazy_compile(pi) {
                    continue 'frames;
                }
                if !self.renter_translate(pi) {
                    continue 'frames;
                }
            }
            let mut want = (bp + self.protos[pi].fsize) as usize;
            let mut rb = self.protos[pi].rbase;
            while self.stack.len() < want {
                self.stack.push(Val::Undef());
            }
            if self.frames[fi].mv_to >= 0 {
                let v = self.stack[self.frames[fi].mv_from as usize].clone();
                self.stack[self.frames[fi].mv_to as usize] = v;
                self.frames[fi].mv_to = -1;
            }
            let mut cp = code_at(&self.rcode, rb);
            if pc == 0 && self.jit_on && jit_at_start() {
                if self.jit_start_skip {
                    self.jit_start_skip = false;
                } else {
                    // a frame from its start (a getter, a proxy trap, a call
                    // from compiled code or through the slow call path): its
                    // compiled code, counted as a call
                    pc = self.jit_call_run(pi, rb, bp, fi, pc);
                    cp = code_at(&self.rcode, rb);
                    if pc < 0 {
                        if pc == -1 || (pc == -2 && !self.unwind(base)) {
                            return;
                        }
                        continue 'frames;
                    }
                }
            }
            loop {
                let ins = code_op(&self.rcode, cp, pc);
                let w0 = ins.code;
                // the operands widened once here: the arms index with them
                let w1 = ins.a as int;
                let w2 = ins.b as int;
                let w3 = ins.c as int;
                let mut npc: int = -1;
                match ((w0 & 255) as int) {
                    R_NOP => {
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_MOVE => {
                        let v = self.rget(bp, (w2 as int)).clone();
                        self.rset((bp + (w1 as int)) as usize, v);
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_PERM => {
                        let s0 = (bp + (w1 as int)) as usize;
                        let m = (((w0 >> 8) & 255) as usize) + 1;
                        let top = self.stack[s0 + m - 1].clone();
                        let mut k = m - 1;
                        while k > 0 {
                            let v = self.stack[s0 + k - 1].clone();
                            self.stack[s0 + k] = v;
                            k -= 1;
                        }
                        self.stack[s0] = top;
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_LOAD2 => {
                        let v = self.rget(bp, (w2 as int)).clone();
                        let u = self.rget(bp, (w3 as int)).clone();
                        self.rset((bp + (w1 as int)) as usize, v);
                        self.rset((bp + (w1 as int) + 1) as usize, u);
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_ADD => {
                        let mut r = Val::Undef();
                        let mut done = false;
                        let va_ = *self.rget(bp, (w2 as int)); let vb_ = *self.rget(bp, (w3 as int));
                        if va_.is_num() && vb_.is_num() { let x = va_.num(); let y = vb_.num();
                            r = Val::NumC(x + y);
                            done = true;
                        }
                        if done {
                            self.rset((bp + (w1 as int)) as usize, r);
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        self.r_add_slow(bp, fi, pc, (w1 as int), (w2 as int), (w3 as int));
                    }
                    R_SUB | R_MUL => {
                        let va_ = *self.rget(bp, (w2 as int)); let vb_ = *self.rget(bp, (w3 as int));
                        if va_.is_num() && vb_.is_num() { let x = va_.num(); let y = vb_.num();
                            let r = if ((w0 & 255) as int) == R_SUB { x - y } else { x * y };
                            self.rset((bp + (w1 as int)) as usize, Val::NumC(r));
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        let code = if ((w0 & 255) as int) == R_SUB { OP_SUB } else { OP_MUL };
                        self.r_arith_slow(code, bp, fi, pc, (w1 as int), (w2 as int), (w3 as int));
                    }
                    R_ARITH => {
                        let code = ((w0 >> 8) & 255) as int;
                        let va_ = *self.rget(bp, (w2 as int)); let vb_ = *self.rget(bp, (w3 as int));
                        if va_.is_num() && vb_.is_num() { let x = va_.num(); let y = vb_.num();
                            let (a, b) = (x, y);
                            let r = if code >= OP_BAND && code <= OP_USHR {
                                bit_fast(code, a, b)
                            } else if code == OP_MOD && a >= 1.0 && b > 0.0 && a <= 2147483647.0 && b <= 2147483647.0 && a == ((a as int) as double) && b == ((b as int) as double) {
                                // whole positive int32s: an int remainder (a 0
                                // keeps its sign in arith_num: -0 % 5 is -0)
                                let p = a as int;
                                let q = b as int;
                                (p % q) as double
                            } else {
                                arith_num(code, a, b)
                            };
                            self.rset((bp + (w1 as int)) as usize, Val::NumC(r));
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        self.r_arith_slow(code, bp, fi, pc, (w1 as int), (w2 as int), (w3 as int));
                    }
                    R_CMP => {
                        let code = (w0 >> 8) & 255;
                        let r = self.rcmp((code as int), pi, bp, (w2 as int), (w3 as int), fi, pc);
                        if !self.throwing {
                            self.rset((bp + (w1 as int)) as usize, Val::Bool(r));
                        }
                    }
                    R_CMP_JF | R_CMP_JT => {
                        let code = (w0 >> 8) & 255;
                        let mut num = false;
                        let mut r = false;
                        let va_ = *self.rget(bp, (w1 as int)); let vb_ = *self.rget(bp, (w2 as int));
                        if va_.is_num() && vb_.is_num() { let a = va_.num(); let b = vb_.num();
                            num = true;
                            r = match (code as int) {
                                OP_LT => a < b,
                                OP_GT => a > b,
                                OP_LE => a <= b,
                                OP_GE => a >= b,
                                OP_SEQ | OP_EQ => a == b,
                                _ => a != b,
                            };
                        }
                        if !num {
                            r = self.rcmp((code as int), pi, bp, (w1 as int), (w2 as int), fi, pc);
                        }
                        if r == (((w0 & 255) as int) == R_CMP_JT) && !self.throwing {
                            if (w3 as int) <= pc {
                                self.frames[fi].pc = (w3 as int);
                                if self.gc_due() {
                                    self.rgc(want);
                                }
                            }
                            npc = (w3 as int);
                            if self.checking && self.brk(fi, npc) {
                                return;
                            }
                        }
                    }
                    R_LOOP => {
                        let code = (w0 >> 8) & 255;
                        let mut num = false;
                        let mut r = false;
                        let va_ = *self.rget(bp, (w1 as int)); let vb_ = *self.rget(bp, (w2 as int));
                        if va_.is_num() && vb_.is_num() { let a = va_.num(); let b = vb_.num();
                            num = true;
                            r = match (code as int) {
                                OP_LT => a < b,
                                OP_GT => a > b,
                                OP_LE => a <= b,
                                OP_GE => a >= b,
                                OP_SEQ | OP_EQ => a == b,
                                _ => a != b,
                            };
                        }
                        if !num {
                            r = self.rcmp((code as int), pi, bp, (w1 as int), (w2 as int), fi, pc);
                            if self.throwing {
                                self.frames[fi].pc = pc + 1;
                                if !self.unwind(base) {
                                    return;
                                }
                                continue 'frames;
                            }
                        }
                        let t = if r { (w0 >> 16) as int } else { w3 };
                        if (t as int) <= pc && self.gc_due() {
                            self.frames[fi].pc = (t as int);
                            self.rgc(want);
                        }
                        let back = (t as int) <= pc;
                        pc = (t as int);
                        if self.checking && self.brk(fi, pc) {
                            return;
                        }
                        if back && self.jit_on {
                            pc = self.jit_run(pi, rb, bp, fi, pc);
                            cp = code_at(&self.rcode, rb);
                            if pc < 0 {
                                if pc == -1 || (pc == -2 && !self.unwind(base)) {
                                    return;
                                }
                                continue 'frames;
                            }
                        }
                        continue;
                    }
                    R_JUMP => {
                        let back = (w1 as int) <= pc;
                        if back && self.gc_due() {
                            self.frames[fi].pc = (w1 as int);
                            self.rgc(want);
                        }
                        pc = (w1 as int);
                        if self.checking && self.brk(fi, pc) {
                            return;
                        }
                        if back && self.jit_on {
                            pc = self.jit_run(pi, rb, bp, fi, pc);
                            cp = code_at(&self.rcode, rb);
                            if pc < 0 {
                                if pc == -1 || (pc == -2 && !self.unwind(base)) {
                                    return;
                                }
                                continue 'frames;
                            }
                        }
                        continue;
                    }
                    R_JNU => {
                        if (self.rget(bp, (w1 as int))).is_undef() {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        } else {
                            pc = (w2 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        }
                        continue;
                    }
                    R_JF => {
                        if self.truthy_v(self.rget(bp, (w1 as int))) {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        } else {
                            pc = (w2 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        }
                        continue;
                    }
                    R_JT => {
                        if self.truthy_v(self.rget(bp, (w1 as int))) {
                            pc = (w2 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        } else {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        }
                        continue;
                    }
                    R_CMP_JFK | R_CMP_JTK => {
                        // the value is written either way: it may be a local
                        // (var b = x === y) that is read after the jump
                        let code = (w0 >> 8) & 255;
                        let mut num = false;
                        let mut r = false;
                        let va_ = *self.rget(bp, (w2 as int)); let vb_ = *self.rget(bp, (w3 as int));
                        if va_.is_num() && vb_.is_num() { let a = va_.num(); let b = vb_.num();
                            num = true;
                            r = match (code as int) {
                                OP_LT => a < b,
                                OP_GT => a > b,
                                OP_LE => a <= b,
                                OP_GE => a >= b,
                                OP_SEQ | OP_EQ => a == b,
                                _ => a != b,
                            };
                        }
                        if !num {
                            r = self.rcmp((code as int), pi, bp, (w2 as int), (w3 as int), fi, pc);
                        }
                        if !self.throwing {
                            self.stack[(bp + ((w1 & 65535) as int)) as usize] = Val::Bool(r);
                            if r == (((w0 & 255) as int) == R_CMP_JTK) {
                                npc = ((w1 >> 16 as int) as int);
                                if self.checking && self.brk(fi, npc) {
                                    return;
                                }
                            }
                        }
                    }
                    R_JF_KEEP => {
                        if self.truthy_v(self.rget(bp, (w1 as int))) {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        } else {
                            pc = (w2 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        }
                        continue;
                    }
                    R_JT_KEEP => {
                        if self.truthy_v(self.rget(bp, (w1 as int))) {
                            pc = (w2 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        } else {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        }
                        continue;
                    }
                    R_JNN_KEEP => {
                        let nullish = match (self.rget(bp, (w1 as int))).kind() {
                            VK::Undef | VK::Null => true,
                            _ => false,
                        };
                        if (w0 & 65280) != 0 {
                            // sub 1, `x?.`: the jump when nullish (r_jnull)
                            let to = self.r_jnull(bp, (w1 as int), (w2 as int));
                            pc = if to >= 0 { to } else { pc + 1 + ((w0 >> 16) as int) };
                            continue;
                        }
                        if nullish {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        } else {
                            pc = (w2 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        }
                        continue;
                    }
                    R_LOCAL_NULL_JF => {
                        let cmp = w2;
                        let r = if (self.stack[(bp + (w1 as int)) as usize]).is_null() { (cmp as int) == OP_SEQ || (cmp as int) == OP_EQ } else if (self.stack[(bp + (w1 as int)) as usize]).is_undef() { (cmp as int) == OP_SNE || (cmp as int) == OP_EQ } else { (cmp as int) == OP_SNE || (cmp as int) == OP_NE };
                        if !r {
                            if (w3 as int) <= pc {
                                self.frames[fi].pc = (w3 as int);
                                if self.gc_due() {
                                    self.rgc(want);
                                }
                            }
                            pc = (w3 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        } else {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        }
                        continue;
                    }
                    R_CASE_INT_JT => {
                        let mut hit = false;
                        if let Some(x) = (self.rget(bp, (w1 as int))).as_num() {
                            hit = x == (w2 as double);
                        }
                        if hit {
                            pc = (w3 as int);
                            if self.checking && self.brk(fi, pc) {
                                return;
                            }
                        } else {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                        }
                        continue;
                    }
                    R_SWITCH => {
                        let mut t = -1;
                        if let Some(x) = (self.rget(bp, (w1 as int))).as_num() {
                            let k = x - (w3 as double);
                            let size = self.rtab[w2 as usize];
                            if k >= 0.0 && k < (size as double) && k == ((k as int) as double) {
                                t = self.rtab[(w2 + 1 + (k as int)) as usize];
                            }
                        }
                        if t < 0 {
                            t = self.rtab[(w2 + 1 + (self.rtab[w2 as usize] as int)) as usize];
                        }
                        pc = t;
                        if self.checking && self.brk(fi, pc) {
                            return;
                        }
                        continue;
                    }
                    R_CASES => {
                        // a switch's case tests in one go (regs.rs case_run):
                        // each reads a constant, a local or a scope slot,
                        // so doing them here is what the ops would do
                        pc = self.r_cases(fi, bp, (w1 as int), (w2 as usize));
                        if self.checking && self.brk(fi, pc) {
                            return;
                        }
                        continue;
                    }
                    R_CASE_JT => {
                        let r = self.rcmp(OP_SEQ, pi, bp, (w1 as int), (w2 as int), fi, pc);
                        if r && !self.throwing {
                            npc = (w3 as int);
                            if self.checking && self.brk(fi, npc) {
                                return;
                            }
                        }
                    }
                    R_GET_PROP | R_GET_THIS_PROP => {
                        // w3 is the inline cache; the atom is the stack op's
                        let c = w3;
                        let mut o: int = -1;
                        if ((w0 & 255) as int) == R_GET_PROP {
                            if let Some(x) = (self.rget(bp, (w2 as int))).as_obj() {
                                o = x;
                            }
                        } else if let Some(x) = (&self.frames[fi].this_val).as_obj() {
                            o = x;
                        }
                        if o >= 0 && c >= 65536 && ((c >> 16) as int) == self.ob(o).shape as int {
                            // the cache's shape: the slot without a call
                            // the shape matched, so its slot exists
                            let r = slot_at(self.ob(o), (c & 65535) as usize);
                            self.rset((bp + (w1 as int)) as usize, r);
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        if o >= 0 && c >= 65536 && ((rb + pc) as usize) < self.ic2.len() {
                            // the site's second shape (ic2): the two swap
                            let site = (rb + pc) as usize;
                            let c2 = self.ic2[site];
                            if c2 >= 65536 && ((c2 >> 16) as int) == self.ob(o).shape as int {
                                self.rcode[site].c = c2;
                                self.ic2[site] = c as i32;
                                let r = slot_at(self.ob(o), (c2 & 65535) as usize);
                                self.rset((bp + (w1 as int)) as usize, r);
                                pc = (pc + 1 + ((w0 >> 16) as int));
                                continue;
                            }
                        }
                        if c == -4 && o >= 0 && (self.ob(o).class == C_ARRAY || self.ob(o).class == C_ARGUMENTS) {
                            // a site r_get_prop_slow saw reading an array's length (or
                            // an unmodified arguments object's: a written or deleted
                            // length makes it C_SARGS)
                            let n = evec_at(&self.evecs, self.ob(o).elems as usize).v.len() as double;
                            self.rset((bp + (w1 as int)) as usize, Val::NumC(n));
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        if c == -5 || c == -6 {
                            // a site that read a typed array's (-5) or a string's
                            // (-6) length (r_get_prop_slow)
                            let n = self.len_site(c, o, bp, (w2 as int));
                            if n >= 0 {
                                self.rset((bp + (w1 as int)) as usize, Val::NumC(n as double));
                                pc = (pc + 1 + ((w0 >> 16) as int));
                                continue;
                            }
                        }
                        if self.r_get_prop_slow(o, pi, rb, bp, fi, pc, (w0 as int), (w1 as int), (w2 as int)) {
                            continue 'frames;
                        }
                    }
                    R_SET_PROP => {
                        let o = obj_of(self.rget(bp, (w1 as int)));
                        if o >= 0 && w3 >= 65536 && ((w3 >> 16) as int) == self.ob(o).shape as int && ((w0 >> 8) & 255) == 0 {
                            let val = self.rget(bp, (w2 as int)).clone();
                            self.put_slot(o, ((w3 & 65535) as int), val);
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        if o >= 0 && w3 >= 65536 && ((w0 >> 8) & 255) == 0 && ((rb + pc) as usize) < self.ic2.len() {
                            let site = (rb + pc) as usize;
                            let c2 = self.ic2[site];
                            if c2 >= 65536 && ((c2 >> 16) as int) == self.ob(o).shape as int {
                                self.rcode[site].c = c2;
                                self.ic2[site] = w3 as i32;
                                let val = self.rget(bp, (w2 as int)).clone();
                                self.put_slot(o, ((c2 & 65535) as int), val);
                                pc = (pc + 1 + ((w0 >> 16) as int));
                                continue;
                            }
                        }
                        if self.r_set_prop_slow(o, pi, rb, bp, fi, pc, (w0 as int), (w1 as int), (w2 as int), (w3 as int)) {
                            continue 'frames;
                        }
                    }
                    R_GET_ELEM => {
                        let mut r = Val::Undef();
                        let mut done = false;
                        if let Some(o) = (self.rget(bp, (w2 as int))).as_obj() { if let Some(n) = (self.rget(bp, (w3 as int))).as_num() {
                            let ob = obj_at(&self.objs, o as usize);
                            if ob.class == C_ARRAY {
                                let i = n as int;
                                let ev = ob.elems as usize;
                                if i >= 0 && i < (evec_at(&self.evecs, ev).v.len() as int) && (i as double) == n && ob.pos != 3 && !self.idx_protos {
                                    r = val_at(&evec_at(&self.evecs, ev).v, i as usize).clone();
                                    done = true;
                                }
                            } else if ob.class == C_TYPED {
                                // a typed array's element (ta_fast_get: no detached, resizable or converted buffer)
                                let i = index_int(n);
                                if i >= 0 {
                                    let (ok, x) = self.ta_fast_get(o, i);
                                    if ok {
                                        r = Val::Num(x);
                                        done = true;
                                    }
                                }
                            }
                        }}
                        if done {
                            self.rset((bp + (w1 as int)) as usize, r);
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        let v = self.rget(bp, (w2 as int)).clone();
                        let kv = self.rget(bp, (w3 as int)).clone();
                        self.frames[fi].pc = pc + 1;
                        if v.is_obj() && kv.is_str() { let po = v.obj(); let kh = kv.strh();
                            if self.objs[po as usize].class == C_PROXY && self.strs[kh as usize].atom >= 0 {
                                let a = self.strs[kh as usize].atom as int;
                                let fpos = bp + self.protos[pi].fsize;
                                if self.r_proxy_get(po, a, v, fpos, bp + (w1 as int)) {
                                    continue 'frames;
                                }
                            }
                        }
                        let r = self.get_elem(&v, &kv);
                        if !self.throwing {
                            self.rset((bp + (w1 as int)) as usize, r);
                        }
                    }
                    R_SET_ELEM => {
                        let val = self.rget(bp, (w3 as int)).clone();
                        let o = obj_of(self.rget(bp, (w1 as int)));
                        let mut n: double = 0.0;
                        let mut num = false;
                        if let Some(x) = (self.rget(bp, (w2 as int))).as_num() {
                            n = x;
                            num = true;
                        }
                        let mut done = false;
                        if o >= 0 && num && obj_at(&self.objs, o as usize).class == C_TYPED {
                            if let Some(x) = val.as_num() {
                                let i = index_int(n);
                                if i >= 0 && self.ta_put_num(o, i, x) {
                                    if ((w0 >> 8) & 255) == 1 {
                                        self.rset((bp + (w1 as int)) as usize, val);
                                    }
                                    pc = (pc + 1 + ((w0 >> 16) as int));
                                    continue;
                                }
                            }
                        }
                        if !done && o >= 0 && num {
                            self.inc(&val);
                            let ob = &mut self.objs[o as usize];
                            let mut old: int = -1;
                            let mut old_s: int = 0;
                            if ob.class == C_ARRAY {
                                let i = n as int;
                                let ev = ob.elems as usize;
                                if i >= 0 && i < (evec_at(&self.evecs, ev).v.len() as int) && (i as double) == n && ob.pos < 2 {
                                    old = obj_of(val_at(&evec_at(&self.evecs, ev).v, i as usize));
                                    old_s = str_of(val_at(&evec_at(&self.evecs, ev).v, i as usize));
                                    elem_put_in(evec_mut(&mut self.evecs, ev), i as usize, val.clone());
                                    let oc = ob.cold as usize;
                                    if oc > 0 && i < (self.colds[oc].elems2.len() as int) {
                                        self.colds[oc].elems2[i as usize] = Val::Bool(false);
                                    }
                                    done = true;
                                } else if i >= 0 && i < MAX_ELEMS && i == (self.evecs[ob.elems as usize].v.len() as int) && (i as double) == n && ob.extensible && ob.pos != 3 && !self.idx_protos {
                                    if ob.elems == 0 {
                                        if !self.efree.is_empty() {
                                            ob.elems = self.efree.pop().unwrap();
                                        } else {
                                            grow_evecs(&mut self.evecs);
                                            self.evecs.push(elems_of(Vec::new()));
                                            ob.elems = (self.evecs.len() - 1) as i32;
                                        }
                                    }
                                    self.evecs[ob.elems as usize].v.push(val.clone());
                                    done = true;
                                }
                            }
                            if done {
                                self.dec_o(old);
                                self.sdec(old_s);
                            } else {
                                self.dec(&val);
                            }
                        }
                        if !done {
                            self.r_set_elem_slow(bp, fi, pc, (w1 as int), (w2 as int), val);
                        }
                        if ((w0 >> 8) & 255) == 1 {
                            // the assignment's value, where the object was
                            self.rset((bp + (w1 as int)) as usize, val);
                        }
                    }
                    R_GET_METHOD => {
                        if (self.rget(bp, (w2 as int))).is_str() {
                            // a string's method, from String.prototype's slot
                            // the site learnt (r_str_method)
                            let to = self.r_str_method(bp, rb, fi, pc, (w0 as int), (w1 as int), (w2 as int), (w3 as int));
                            if to >= 0 {
                                pc = to;
                                continue;
                            }
                        }
                        if w3 <= MC_BASE {
                            // r_get_method's first case in place: the
                            // site's mcache entry, a method one prototype up
                            let v = *self.rget(bp, w2 as int);
                            if let Some(o) = v.as_obj() {
                                let k = ((MC_BASE - w3) * 5) as usize;
                                let osh = self.ob(o).shape;
                                let p = self.ob(o).proto;
                                if k + 4 < self.mcache.len() && i32_at(&self.mcache, k) == osh && i32_at(&self.mcache, k + 1) == (self.chain_epoch as i32) && p == i32_at(&self.mcache, k + 2) && self.ob(p as int).shape == i32_at(&self.mcache, k + 3) {
                                    let f = slot_at(self.ob(p as int), i32_at(&self.mcache, k + 4) as usize);
                                    let fo = obj_of(&f);
                                    if fo >= 0 && (self.ob(fo).class == C_FUNCTION || self.ob(fo).class == C_NATIVE) {
                                        self.rset((bp + (w1 as int)) as usize, f);
                                        self.rset((bp + (w1 as int) + 1) as usize, v);
                                        pc = (pc + 1 + ((w0 >> 16) as int));
                                        continue;
                                    }
                                }
                            }
                        }
                        self.r_get_method(bp, (w1 as int), (w2 as int), (w3 as int), rb, fi, pc, (w0 as int));
                    }
                    R_CALL => {
                        let argc = w2;
                        frame_mut(&mut self.frames, fi).pc = (pc + 1 + ((w0 >> 16) as int));
                        if self.gc_due() {
                            self.rgc(want);
                        }
                        let fpos = bp + (w1 as int);
                        if ((w0 >> 8) & 255) == 1 {
                            self.stack[(fpos + 1) as usize] = Val::Undef();
                        }
                        let fo = obj_of(val_at(&self.stack, fpos as usize));
                        // a function whose call needs nothing special, in a
                        // frame that fits the stack: all it takes is in its
                        // row of ctab, without a look at its Proto
                        if fo >= 0 && self.ob(fo).class == C_FUNCTION {
                            let fp = self.ob(fo).func as usize;
                            let ct = fp * CT_W;
                            if ct < self.ctab.len() && i32_at(&self.ctab, ct) == 2 {
                                let fsz = i32_at(&self.ctab, ct + 6) as int;
                                if self.stack.len() >= (fpos + 2 + fsz) as usize {
                                    self.renter_plain(fo, fp, fpos, argc as int, if w3 > 0 { bp + (w3 as int) - 1 } else { fpos });
                                    fi = self.frames.len() - 1;
                                    pi = fp;
                                    bp = fpos + 2;
                                    pc = i32_at(&self.ctab, ct + 5) as int;
                                    want = (bp + fsz) as usize;
                                    rb = i32_at(&self.ctab, ct + 7) as int;
                                    cp = code_at(&self.rcode, rb);
                                    if self.checking && self.frame_brk() {
                                        return;
                                    }
                                    if self.jit_on && jit_at_call() {
                                        // the callee's compiled code from its start
                                        pc = self.jit_call_run(pi, rb, bp, fi, pc);
                                        cp = code_at(&self.rcode, rb);
                                        if pc < 0 {
                                            if pc == -1 || (pc == -2 && !self.unwind(base)) {
                                                return;
                                            }
                                            continue 'frames;
                                        }
                                    }
                                    continue;
                                }
                            }
                        }
                        if fo >= 0 && self.ob(fo).class == C_FUNCTION {
                            let fp = self.ob(fo).func as usize;
                            let plain = !proto_at(&self.protos, fp).class_ctor;
                            // the result goes to the slot of f, or to w3 - 1
                            let dst = if w3 > 0 { bp + (w3 as int) - 1 } else { fpos };
                            if plain {
                                let co = proto_at(&self.protos, fp).generator || proto_at(&self.protos, fp).is_async;
                                if co && dst != fpos {
                                    self.frames[fi].mv_from = fpos;
                                    self.frames[fi].mv_to = dst;
                                }
                                if !self.renter(fo, fpos, (argc as int), if co { -1 } else { dst }) {
                                    continue 'frames;
                                }
                                // the callee runs in this loop
                                fi = self.frames.len() - 1;
                                pi = fp;
                                bp = fpos + 2;
                                pc = frame_at(&self.frames, fi).pc;
                                want = (bp + proto_at(&self.protos, pi).fsize) as usize;
                                rb = proto_at(&self.protos, pi).rbase;
                                cp = code_at(&self.rcode, rb);
                                if self.checking && self.frame_brk() {
                                    return;
                                }
                                if self.jit_on && jit_at_call() {
                                    // the callee's compiled code from its start
                                    pc = self.jit_call_run(pi, rb, bp, fi, pc);
                                    cp = code_at(&self.rcode, rb);
                                    if pc < 0 {
                                        if pc == -1 || (pc == -2 && !self.unwind(base)) {
                                            return;
                                        }
                                        continue 'frames;
                                    }
                                }
                                continue;
                            }
                        }
                        if self.r_call_slow(fo, fpos, (argc as int), bp, (w3 as int), want) {
                            continue 'frames;
                        }
                        if self.throwing {
                            if !self.unwind(base) {
                                return;
                            }
                            continue 'frames;
                        }
                        cp = code_at(&self.rcode, rb);
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        if self.jit_on && jit_at_call() && ((rb + pc) as usize) < self.jit_res.len() && self.jit_res[(rb + pc) as usize] {
                            // after a native call out of compiled code: back in
                            pc = self.jit_go(pi, bp, fi, pc, false);
                            cp = code_at(&self.rcode, rb);
                            if pc < 0 {
                                if pc == -1 || (pc == -2 && !self.unwind(base)) {
                                    return;
                                }
                                continue 'frames;
                            }
                        }
                        continue;
                    }
                    R_NEW_ARRAY => {
                        if ((w0 >> 8) & 255) == 1 {
                            self.r_concat(bp, fi, pc, (w1 as int), (w2 as int));
                        } else {
                            self.r_new_array(bp, (w1 as int), (w2 as int));
                        }
                    }
                    R_NEW => {
                        let argc = w2 as int;
                        let fpos = bp + (w1 as int);
                        let fo = obj_of(&self.stack[fpos as usize]);
                        let mut plain = false;
                        if fo >= 0 && self.ob(fo).class == C_FUNCTION {
                            let p = &self.protos[self.ob(fo).func as usize];
                            plain = p.rest < 0 && !p.class_ctor && p.constructible();
                        }
                        if plain {
                            self.frames[fi].pc = (pc + 1 + ((w0 >> 16) as int));
                            if self.gc_due() {
                                self.rgc(want);
                            }
                            let top = (fpos + argc + 2) as usize;
                            if self.stack.len() < top {
                                grow_stack(&mut self.stack, top);
                            }
                            let mut k = argc;
                            while k > 0 {
                                self.stack[(fpos + 1 + k) as usize] = self.stack[(fpos + k) as usize];
                                k -= 1;
                            }
                            let f = self.stack[fpos as usize];
                            let this = self.make_this(&f);
                            self.stack[(fpos + 1) as usize] = this;
                            // a forwarder's m in its place
                            let m = if self.ob(fo).func >= 0 && self.protos[self.ob(fo).func as usize].fwd_atom >= 0 { self.fwd_target(self.ob(fo).func as usize, &this) } else { -1 };
                            if m >= 0 {
                                self.stack[fpos as usize] = Val::Obj(m);
                            }
                            if !self.renter(if m >= 0 { m } else { fo }, fpos, argc, fpos) {
                                continue 'frames;
                            }
                            fi = self.frames.len() - 1;
                            self.frames[fi].construct = true;
                            self.frames[fi].new_target = if m >= 0 { Val::Undef() } else { f };
                            pi = self.frames[fi].proto as usize;
                            bp = fpos + 2;
                            pc = self.frames[fi].pc;
                            want = (bp + self.protos[pi].fsize) as usize;
                            rb = self.protos[pi].rbase;
                            cp = code_at(&self.rcode, rb);
                            if self.checking && self.frame_brk() {
                                return;
                            }
                            continue;
                        }
                        let p2 = self.r_win(pi, bp, fi, pc, (w3 as int), want);
                        if self.throwing {
                            if !self.unwind(base) {
                                return;
                            }
                            continue 'frames;
                        }
                        if p2 < 0 {
                            continue 'frames;
                        }
                        npc = p2;
                    }
                    R_RET | R_RET_UNDEF => {
                        let mut v = if ((w0 & 255) as int) == R_RET { self.rget(bp, (w1 as int)).clone() } else { Val::Undef() };
                        if frame_at(&self.frames, fi).construct && (!is_obj(&v) || self.class_of(&v) == C_SYMBOL) {
                            if self.r_ret_construct(&v, fi, pc) {
                                if !self.unwind(base) {
                                    return;
                                }
                                continue 'frames;
                            }
                            // (`this` here, not through a &mut parameter: the
                            // Ranger JavaScript build passes a Val by value)
                            v = self.frames[fi].this_val.clone();
                        }
                        let fr = self.frames.pop().unwrap();
                        let depth = self.frames.len() as int;
                        while !self.handlers.is_empty() && self.handlers[self.handlers.len() - 1].frame >= depth {
                            self.handlers.pop();
                        }
                        let fpos = (fr.bp - 2) as usize;
                        if (self.frames.len() as int) > base {
                            // into the caller's slot of f (or the one the
                            // call named); the stack ends at the caller's
                            // frame again and the caller goes on here
                            fi = self.frames.len() - 1;
                            let fc = frame_at(&self.frames, fi);
                            pi = fc.proto as usize;
                            bp = fc.bp;
                            pc = fc.pc;
                            // (a frame of this loop is translated: it has a row)
                            want = (bp + (i32_at(&self.ctab, pi * CT_W + 6) as int)) as usize;
                            rb = i32_at(&self.ctab, pi * CT_W + 7) as int;
                            cp = code_at(&self.rcode, rb);
                            let to = if fr.ret >= 0 { fr.ret as usize } else { fpos };
                            // the caller's slot of f or a register of its frame
                            val_put(&mut self.stack, to, v);
                            if self.stack.len() < want {
                                self.grow_stack(want);
                            }
                            if self.checking && self.frame_brk() {
                                return;
                            }
                            if self.jit_on && ((rb + pc) as usize) < self.jit_res.len() && self.jit_res[(rb + pc) as usize] {
                                // after a call out of compiled code: back in
                                pc = self.jit_go(pi, bp, fi, pc, false);
                                cp = code_at(&self.rcode, rb);
                                if pc < 0 {
                                    if pc == -1 || (pc == -2 && !self.unwind(base)) {
                                        return;
                                    }
                                    continue 'frames;
                                }
                            }
                            continue;
                        } else {
                            self.stack.truncate(fpos);
                            self.stack.push(v);
                        }
                        continue 'frames;
                    }
                    R_THIS => {
                        let t = self.frames[fi].this_val.clone();
                        self.rset((bp + (w1 as int)) as usize, t);
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_GET_ENV => {
                        let e = self.env_of(fi, (w2 as int));
                        let v = self.env_slot(e, (w3 as int));
                        let nx = pc + 1 + ((w0 >> 16) as int);
                        if ((w0 >> 8) & 255) == 1 {
                            self.rset((bp + (w1 as int)) as usize, v);
                            self.rset((bp + (w1 as int) + 1) as usize, Val::Undef());
                            pc = nx;
                            continue;
                        }
                        // sub 2: the binding's TDZ check comes right after it
                        // (regs.rs); done here, without its own dispatch, when
                        // it passes
                        if ((w0 >> 8) & 255) == 2 {
                            let n = code_op(&self.rcode, cp, nx);
                            let tdz = if let Some(o) = v.as_obj() { o == self.tdz_obj } else { false };
                            self.rset((bp + (w1 as int)) as usize, v);
                            if (n.code & 65535) == (R_CHECK as i32) && n.a == (w1 as i32) && !tdz {
                                pc = nx + 1 + ((n.code >> 16) as int);
                                continue;
                            }
                            pc = nx;
                            continue;
                        }
                        self.rset((bp + (w1 as int)) as usize, v);
                        pc = nx;
                        continue;
                    }
                    R_SET_ENV => {
                        let e = self.env_of(fi, (w2 as int));
                        let v = self.rget(bp, (w1 as int)).clone();
                        self.env_put(e, (w3 as int), v);
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_GET_GLOBAL => {
                        let g = self.global;
                        let c = op_at(&proto_at(&self.protos, pi).code, pc as usize).c;
                        let slot = self.global_ic(g, (w3 as int), (c as int));
                        if slot >= 0 {
                            let v = slot_at(self.ob(g), slot as usize);
                            self.rset((bp + (w1 as int)) as usize, v);
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        self.r_step_push(pi, bp, fi, pc, (w1 as int));
                    }
                    R_ITER_NEXT => {
                        if !self.r_iter_next(bp, fi, pc, (w1 as int), (w3 as int)) && !self.throwing {
                            npc = (w2 as int);
                            if self.checking && self.brk(fi, npc) {
                                return;
                            }
                        }
                    }
                    R_GET_PRIVATE => {
                        if let Some(o) = (self.rget(bp, (w2 as int))).as_obj() {
                            if w3 >= 65536 && ((w3 >> 16) as int) == self.ob(o).shape as int {
                                let r = slot_at(self.ob(o), (w3 & 65535) as usize);
                                self.rset((bp + (w1 as int)) as usize, r);
                                pc = (pc + 1 + ((w0 >> 16) as int));
                                continue;
                            }
                        }
                        self.r_get_private_slow(pi, rb, bp, fi, pc, (w1 as int), (w2 as int));
                    }
                    R_SET_PRIVATE => {
                        if let Some(o) = (self.rget(bp, (w1 as int))).as_obj() {
                            if w3 >= 65536 && ((w3 >> 16) as int) == self.ob(o).shape as int {
                                let val = *self.rget(bp, (w2 as int));
                                self.put_slot(o, (w3 & 65535) as int, val);
                                self.rset((bp + (w1 as int)) as usize, val);
                                pc = (pc + 1 + ((w0 >> 16) as int));
                                continue;
                            }
                        }
                        self.r_set_private_slow(pi, rb, bp, fi, pc, (w1 as int), (w2 as int));
                    }
                    R_ADD_PROP => {
                        if let Some(o) = (self.rget(bp, (w1 & 65535) as int)).as_obj() {
                            if w3 >= 65536 && ((w3 >> 16) as int) == self.ob(o).shape as int {
                                let va_ = *self.rget(bp, (w1 >> 16) as int); let vb_ = *self.rget(bp, (w2 as int));
                                if va_.is_num() && vb_.is_num() { let x = va_.num(); let y = vb_.num();
                                    self.put_slot(o, (w3 & 65535) as int, Val::NumC(x + y));
                                    pc = (pc + 1 + ((w0 >> 16) as int));
                                    continue;
                                }
                            }
                        }
                        self.r_add_prop_slow(pi, rb, bp, fi, pc, (w1 as int), (w2 as int));
                    }
                    R_TYPEOF => {
                        let v = self.rget(bp, (w2 as int)).clone();
                        let t = self.type_val(&v);
                        self.rset((bp + (w1 as int)) as usize, t);
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_ADD_ENV => {
                        let va_ = *self.rget(bp, (w1 as int)); let vb_ = *self.rget(bp, (w2 as int));
                        if va_.is_num() && vb_.is_num() { let x = va_.num(); let y = vb_.num();
                            let r = Val::NumC(x + y);
                            let e = self.env_of(fi, ((w0 >> 8) & 255) as int);
                            self.env_put(e, (w3 as int), r);
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        self.r_add_env(bp, fi, pc, (w0 as int), (w1 as int), (w2 as int), (w3 as int));
                    }
                    R_GET_METHOD_ELEM => {
                        self.r_get_method_elem(bp, fi, pc, (w1 as int), (w2 as int), (w3 as int));
                    }
                    R_CHECK => {
                        let v = *self.rget(bp, (w1 as int));
                        let sub = (w0 >> 8) & 255;
                        let bad = if sub == 0 {
                            if let Some(o) = v.as_obj() { o == self.tdz_obj } else { false }
                        } else if sub == 1 {
                            v.is_undef() || v.is_null()
                        } else if sub >= 3 {
                            v.is_obj()
                        } else {
                            if let Some(o) = v.as_obj() { o != self.tdz_obj } else { true }
                        };
                        if bad {
                            self.frames[fi].pc = pc + 1;
                            if sub >= 3 {
                                self.r_tostr(bp, (w1 as int), sub == 4);
                            } else {
                                self.r_check_fail(pi, ((w0 >> 8) & 255) as int, (w2 as int));
                            }
                        } else {
                            // (nothing called out: straight on)
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                    }
                    R_TONUM => {
                        let neg = ((w0 >> 8) & 255) == 1;
                        if let Some(x) = (self.rget(bp, (w2 as int))).as_num() {
                            let r = if neg { -x } else { x };
                            self.rset((bp + (w1 as int)) as usize, Val::NumC(r));
                        } else {
                            self.r_unary_slow(bp, fi, pc, if neg { 1 } else if ((w0 >> 8) & 255) == 2 { 4 } else { 0 }, (w1 as int), (w2 as int));
                        }
                    }
                    R_INC => {
                        let dec = ((w0 >> 8) & 255) == 1;
                        if let Some(x) = (self.rget(bp, (w2 as int))).as_num() {
                            let r = if dec { x - 1.0 } else { x + 1.0 };
                            self.rset((bp + (w1 as int)) as usize, Val::NumC(r));
                        } else {
                            self.r_unary_slow(bp, fi, pc, if dec { 3 } else { 2 }, (w1 as int), (w2 as int));
                        }
                    }
                    R_SET_GLOBAL => {
                        let g = self.global;
                        let c = self.protos[pi].code[pc as usize].c;
                        let v = self.rget(bp, (w1 as int)).clone();
                        let slot = self.ic_slot(g, (w3 as int), (c as int), true);
                        if slot >= 0 {
                            self.put_slot(g, slot, v);
                        } else {
                            self.frames[fi].pc = pc + 1;
                            self.set_global((w3 as int), v, ((w0 >> 8) & 255) as int, pi, pc + 1);
                        }
                    }
                    R_NOT => {
                        let r = !self.truthy_v(self.rget(bp, (w2 as int)));
                        self.rset((bp + (w1 as int)) as usize, Val::Bool(r));
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_NEW_OBJECT => {
                        let o = self.new_object();
                        self.rset((bp + (w1 as int)) as usize, Val::Obj(o));
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_INIT_PROP => {
                        let v = self.rget(bp, (w2 as int)).clone();
                        let o = obj_of(self.rget(bp, (w1 as int)));
                        // c caches the transition: shape before * 65536 + after
                        let sh = self.objs[o as usize].shape as int;
                        let c = self.protos[pi].code[pc as usize].c;
                        if c >= 0 && ((c >> 16) as int) == sh {
                            self.objs[o as usize].shape = c & 65535;
                            let most = self.shapes[self.holder((c & 65535) as int)].keys.len();
                            slot_room(&mut self.objs[o as usize], most);
                            self.push_val(o, v);
                        } else {
                            self.frames[fi].pc = pc + 1;
                            self.define(o, (w3 as int), v, 0);
                            let sh2 = self.objs[o as usize].shape as int;
                            if sh2 != sh && sh < 32768 && sh2 < 65536 && !self.shapes[sh as usize].owned && !self.shapes[sh2 as usize].owned {
                                self.protos[pi].code[pc as usize].c = (sh * 65536 + sh2) as i32;
                            }
                        }
                    }
                    R_DEFINE_FIELD => {
                        if self.define_field_cached(pi, bp, pc, (w0 as int), w1, w2) {
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        self.r_define_field(pi, bp, fi, pc, (w0 as int), (w1 as int), (w2 as int), (w3 as int));
                    }
                    R_CLOSURE => {
                        let f = self.closure((w2 as int));
                        self.rset((bp + (w1 as int)) as usize, Val::Obj(f));
                        pc = (pc + 1 + ((w0 >> 16) as int));
                        continue;
                    }
                    R_INC_LOCAL => {
                        let i = (bp + (w1 as int)) as usize;
                        if let Some(n) = self.stack[i].as_num() {
                            self.stack[i] = Val::NumC(n + (w2 as double));
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        let v = self.stack[i].clone();
                        self.frames[fi].pc = pc + 1;
                        let (_, nv) = self.numeric_step(&v, (w2 as int));
                        if !self.throwing {
                            self.stack[i] = nv;
                        }
                    }
                    R_POSTINC => {
                        let i = (bp + (w2 as int)) as usize;
                        let pre = ((w0 >> 8) & 255) == 1;
                        if let Some(old) = self.stack[i].as_num() {
                            let nv = old + (w3 as double);
                            self.stack[i] = Val::NumC(nv);
                            self.rset((bp + (w1 as int)) as usize, Val::NumC(if pre { nv } else { old }));
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        let v = self.stack[i].clone();
                        self.frames[fi].pc = pc + 1;
                        let (old, nv) = self.numeric_step(&v, (w3 as int));
                        if !self.throwing {
                            self.stack[i] = nv.clone();
                            self.rset((bp + (w1 as int)) as usize, if pre { nv } else { old });
                        }
                    }
                    R_ADD_LOCAL_POP => {
                        let b = *self.rget(bp, (w2 as int));
                        let i = (bp + (w1 as int)) as usize;
                        // numbers first: the string append below is the rarer case
                        if (val_at(&self.stack, i)).is_num() && (&b).is_num() { let x = (val_at(&self.stack, i)).num(); let y = (&b).num();
                            let r = Val::NumC(x + y);
                            self.rset(i, r);
                            pc = (pc + 1 + ((w0 >> 16) as int));
                            continue;
                        }
                        let h = self.append_val(self.stack[i], b);
                        if h >= 0 {
                            self.stack[i] = Val::Str(h);
                        } else {
                            let a = self.stack[i].clone();
                            let mut r = Val::Undef();
                            let mut quick = false;
                            if (&a).is_num() && (&b).is_num() { let x = (&a).num(); let y = (&b).num();
                                r = Val::NumC(x + y);
                                quick = true;
                            }
                            if !quick {
                                self.frames[fi].pc = pc + 1;
                                r = self.add_vals(&a, &b);
                            }
                            if !self.throwing {
                                self.stack[i] = r;
                            }
                        }
                    }
                    R_STEP0 => {
                        let op = self.protos[pi].code[pc as usize];
                        let mut p2 = pc + 1;
                        self.frames[fi].pc = p2;
                        self.step(op, pi, bp, fi, &mut p2);
                    }
                    R_STEP_PUSH => {
                        let way = self.r_get_super(pi, bp, fi, pc, (w0 as int), (w1 as int));
                        if way == 2 {
                            continue 'frames;
                        }
                        if way == 0 {
                            self.r_step_push(pi, bp, fi, pc, (w1 as int));
                        }
                    }
                    R_STEP_K => {
                        self.r_step_k(pi, bp, fi, pc, (w0 as int), (w1 as int), (w2 as int), (w3 as int));
                    }
                    R_WIN => {
                        let p2 = self.r_win(pi, bp, fi, pc, (w1 as int), want);
                        if self.throwing {
                            if !self.unwind(base) {
                                return;
                            }
                            continue 'frames;
                        }
                        if p2 < 0 {
                            continue 'frames;
                        }
                        npc = p2;
                        if npc != pc + 1 + ((w0 >> 16) as int) && self.checking && self.brk(fi, npc) {
                            return;
                        }
                    }
                    _ => {
                        // translate() writes only the R_ ops above
                        unknown_op();
                        self.throw_type("register code: unknown instruction");
                    }
                }
                if self.throwing {
                    self.frames[fi].pc = pc + 1;
                    if !self.unwind(base) {
                        return;
                    }
                    continue 'frames;
                }
                // the arm may have called out: rcode may have moved
                cp = code_at(&self.rcode, rb);
                pc = if npc >= 0 { npc } else { pc + 1 + ((code_op(&self.rcode, cp, pc).code >> 16) as int) };
            }
        }
    }

    /// R_JNN_KEEP sub 1 (`x?.`): slot w1 undefined or null becomes undefined, and the
    /// jump's target w2; -1 to fall through. Kept out of rrun's loop.
    #[inline(never)]
    pub fn r_jnull(&mut self, bp: int, w1: int, w2: int) -> int {
        let i = (bp + w1) as usize;
        if self.stack[i].is_nullish() {
            self.stack[i] = Val::Undef();
            return w2;
        }
        -1
    }

    #[inline(never)]
    pub fn r_add_slow(&mut self, bp: int, fi: usize, pc: int, w1: int, w2: int, w3: int) {
        if self.jit_on {
            self.note_nonnum(fi, pc);
        }
        let a = self.rget(bp, w2).clone();
        let b = self.rget(bp, w3).clone();
        // a longer string whose buffer nothing else holds grows in place
        // (str_append: a keeps its text as a prefix), as `s += x` does
        let b_ok = b.is_str() || b.is_num();
        if let Some(h) = (&a).as_str() {
            if b_ok && stx(&self.strs[h as usize]).as_bytes().len() >= 32 {
                let r = self.append_val(a, b);
                if r >= 0 {
                    self.stack[(bp + w1) as usize] = Val::Str(r);
                    return;
                }
            }
        }
        self.frames[fi].pc = pc + 1;
        let r = self.add_vals(&a, &b);
        if !self.throwing {
            self.stack[(bp + w1) as usize] = r;
        }
    }

    #[inline(never)]
    pub fn r_arith_slow(&mut self, code: int, bp: int, fi: usize, pc: int, w1: int, w2: int, w3: int) {
        if self.jit_on {
            self.note_nonnum(fi, pc);
        }
        let a = self.rget(bp, w2).clone();
        let b = self.rget(bp, w3).clone();
        self.frames[fi].pc = pc + 1;
        let r = self.arith(code, &a, &b);
        if !self.throwing {
            self.stack[(bp + w1) as usize] = r;
        }
    }

    /// The length at an R_GET_PROP site that read a typed array's (c ==
    /// -5) or a string's (-6): -1 when the value is not one, or the typed
    /// array's getter is not the native one (r_get_prop_slow then).
    #[inline(never)]
    pub fn len_site(&mut self, c: int, o: int, bp: int, w2: int) -> int {
        if c == -6 {
            if let Some(h) = (*self.rget(bp, w2)).as_str() {
                return self.hlen(h);
            }
            return -1;
        }
        if o < 0 || obj_at(&self.objs, o as usize).class != C_TYPED {
            return -1;
        }
        self.ta_len_hit(o)
    }

    /// R_DEFINE_FIELD past its cache: as the stack op (a private field
    /// added, a public one defined, CreateDataPropertyOrThrow's throw), then
    /// a plain object's transition cached.
    #[inline(never)]
    pub fn r_define_field(&mut self, pi: usize, bp: int, fi: usize, pc: int, w0: int, w1: int, w2: int, w3: int) {
        let o = obj_of(self.rget(bp, w1));
        if o < 0 {
            return;
        }
        let v = *self.rget(bp, w2);
        let atom = w3;
        self.frames[fi].pc = pc + 1;
        let sh = self.objs[o as usize].shape as int;
        let slot = self.find(o, atom);
        if ((w0 >> 8) & 255) == 1 {
            // a private field or brand (PrivateFieldAdd): a non-extensible
            // object still takes it
            if slot >= 0 {
                self.throw_private(atom, "initialize twice");
                return;
            }
            if !self.objs[o as usize].extensible {
                self.throw_type("Cannot define private field on a non-extensible object");
                return;
            }
            self.add_own(o, atom, v, 0);
        } else if (slot >= 0 && (self.attr_at(o, slot) & P_FIXED) != 0) || (slot < 0 && !self.objs[o as usize].extensible && self.objs[o as usize].class == C_OBJECT) {
            let n = self.atom_str(atom);
            self.throw_type(format!("Cannot define property {}, object is not extensible", n).as_str());
            return;
        } else {
            self.define(o, atom, v, 0);
        }
        if self.throwing || self.objs[o as usize].class != C_OBJECT || slot >= 0 {
            return;
        }
        // a new key as the next slot: the transition is cached
        let sh2 = self.objs[o as usize].shape as int;
        if sh2 != sh && sh < 32768 && sh2 < 65536 && !self.shapes[sh as usize].owned && !self.shapes[sh2 as usize].owned && self.shapes[sh2 as usize].nkeys == self.shapes[sh as usize].nkeys + 1 {
            self.protos[pi].code[pc as usize].c = (sh * 65536 + sh2) as i32;
        }
    }

    /// R_ADD_PROP past its inline cache: OP_ADD_PROP_POP's way (a string
    /// appended in place while the property still holds it, else the sum
    /// set), then the cache of an own writable data property filled.
    #[inline(never)]
    pub fn r_add_prop_slow(&mut self, pi: usize, rb: int, bp: int, fi: usize, pc: int, w1: int, w2: int) {
        let target = *self.rget(bp, w1 & 65535);
        let ra = w1 >> 16;
        let a = *self.rget(bp, ra);
        let b = *self.rget(bp, w2);
        let atom = self.ratom(pi, pc);
        let o = obj_of(&target);
        self.frames[fi].pc = pc + 1;
        if o >= 0 && a.is_str() && b.is_str() {
            let slot = self.find(o, atom);
            if slot >= 0 && self.attr_at(o, slot) == 0 {
                let cur = self.objs[o as usize].get_slot(slot as usize);
                if cur.is_str() && cur.strh() == a.strh() {
                    let x = a.strh();
                    let h = self.append_val(cur, b);
                    if h >= 0 {
                        self.objs[o as usize].set_slot(slot as usize, Val::Str(h));
                        self.sinc(h);
                        self.sdec(x);
                        // the old value's register (the get's result, read
                        // by nothing after) no longer names a string
                        self.rset((bp + ra) as usize, Val::Undef());
                        return;
                    }
                }
            }
        }
        let r = if a.is_num() && b.is_num() { Val::NumC(a.num() + b.num()) } else { self.add_vals(&a, &b) };
        if self.throwing {
            return;
        }
        self.set(&target, atom, r);
        if self.throwing || o < 0 {
            return;
        }
        let slot = self.find(o, atom);
        if slot >= 0 && (self.attr_at(o, slot) & (P_READONLY | P_ACCESSOR)) == 0 {
            let c = self.ic_of(o, slot);
            if c >= 65536 {
                self.rcode[(rb + pc) as usize].c = c as i32;
            }
        }
    }

    /// R_SET_PRIVATE past its inline cache: an own data field fills the
    /// cache; anything else as Vm::priv_set (an accessor's setter, the
    /// TypeErrors).
    pub fn r_set_private_slow(&mut self, pi: usize, rb: int, bp: int, fi: usize, pc: int, w1: int, w2: int) {
        let op = self.protos[pi].code[pc as usize];
        let a = op.a as int;
        let v = *self.rget(bp, w1);
        let val = *self.rget(bp, w2);
        if let Some(o) = v.as_obj() {
            let s = self.find(o, a);
            if s >= 0 && (self.attr_at(o, s) & P_ACCESSOR) == 0 {
                self.put_slot(o, s, val);
                self.rset((bp + w1) as usize, val);
                let nc = self.ic_of(o, s);
                self.rcode[(rb + pc) as usize].c = nc as i32;
                return;
            }
        }
        self.frames[fi].pc = pc + 1;
        self.priv_set(&v, a, op.b as int, op.c as int, val);
        if !self.throwing {
            self.rset((bp + w1) as usize, val);
        }
    }

    /// R_GET_PRIVATE past its inline cache: an own data field fills the
    /// cache; a private method or accessor (on the class's home object, by
    /// the brand) as Vm::priv_get.
    pub fn r_get_private_slow(&mut self, pi: usize, rb: int, bp: int, fi: usize, pc: int, w1: int, w2: int) {
        let op = self.protos[pi].code[pc as usize];
        let a = op.a as int;
        let v = *self.rget(bp, w2);
        if let Some(o) = v.as_obj() {
            let c = self.rcode[(rb + pc) as usize].c as int;
            if c >= 65536 && (c >> 16) == self.ob(o).shape as int {
                let r = slot_at(self.ob(o), (c & 65535) as usize);
                self.rset((bp + w1) as usize, r);
                return;
            }
            let s = self.find(o, a);
            if s >= 0 && (self.attr_at(o, s) & P_ACCESSOR) == 0 {
                let r = self.objs[o as usize].get_slot(s as usize);
                self.rset((bp + w1) as usize, r);
                let nc = self.ic_of(o, s);
                self.rcode[(rb + pc) as usize].c = nc as i32;
                return;
            }
        }
        let site = (rb + pc) as usize;
        let brand = op.b as int;
        if let Some(o) = v.as_obj() {
            // a private method: the receiver's brand slot gives the class's
            // home object, whose slot holds the method (fixed: a private
            // method cannot be written or deleted). The cache: ic2 the
            // receiver's (shape, brand slot), c -10 - the home's (shape,
            // slot).
            let c = self.rcode[site].c as int;
            if c <= -10 && site < self.ic2.len() {
                let rc = self.ic2[site] as int;
                if rc >= 65536 && (rc >> 16) == self.ob(o).shape as int {
                    if let Some(h) = slot_at(self.ob(o), (rc & 65535) as usize).as_obj() {
                        let hc = -10 - c;
                        if (hc >> 16) == self.ob(h).shape as int {
                            let r = slot_at(self.ob(h), (hc & 65535) as usize);
                            self.rset((bp + w1) as usize, r);
                            return;
                        }
                    }
                }
            }
            if brand >= 0 {
                let h = self.priv_holder(o, a, brand);
                if h >= 0 && h != o {
                    let hs = self.find(h, a);
                    let bs = self.find(o, brand);
                    if hs >= 0 && bs >= 0 && (self.attr_at(h, hs) & P_ACCESSOR) == 0 {
                        let r = self.objs[h as usize].get_slot(hs as usize);
                        self.rset((bp + w1) as usize, r);
                        let rc = self.ic_of(o, bs);
                        let hc = self.ic_of(h, hs);
                        if rc >= 65536 && hc >= 65536 {
                            self.ic2_keep(site, rc as i32);
                            self.rcode[site].c = (-10 - hc) as i32;
                        }
                        return;
                    }
                }
            }
        }
        self.frames[fi].pc = pc + 1;
        let r = self.priv_get(&v, a, brand);
        if !self.throwing {
            self.rset((bp + w1) as usize, r);
        }
    }

    /// R_GET_PROP / R_GET_THIS_PROP past its inline cache.
    #[inline(never)]
    pub fn r_get_prop_slow(&mut self, o: int, pi: usize, rb: int, bp: int, fi: usize, pc: int, w0: int, w1: int, w2: int) -> bool {
        if o >= 0 && obj_at(&self.objs, o as usize).class == C_TYPED {
            // a typed array's length: its getter's answer without the call
            // (ta_len_plain), at once at a site that read one before (-5)
            let n = if self.rcode[(rb + pc) as usize].c == -5 {
                // -2 (no way fits) as -1: the lookup below
                let k = self.ta_len_hit(o);
                if k < 0 {
                    -1
                } else {
                    k
                }
            } else if self.ratom(pi, pc) == A_LENGTH {
                self.ta_len_plain(o)
            } else {
                -1
            };
            if n >= 0 {
                self.stack[(bp + w1) as usize] = Val::NumC(n as double);
                self.rcode[(rb + pc) as usize].c = -5;
                return false;
            }
        }
        let atom = self.ratom(pi, pc);
        if o < 0 && atom == A_LENGTH && (w0 & 255) == R_GET_PROP {
            if let Some(h) = (*self.rget(bp, w2)).as_str() {
                let n = self.hlen(h) as double;
                self.stack[(bp + w1) as usize] = Val::NumC(n);
                if self.rcode[(rb + pc) as usize].c < 0 {
                    // the site's next string goes through len_site
                    self.rcode[(rb + pc) as usize].c = -6;
                }
                return false;
            }
        }
        let mut h0: int = -1;
        if o >= 0 && self.rcode[(rb + pc) as usize].c == -3 {
            // the site last read through the chain: its cache first (a hit
            // means o's shape has no such own property)
            h0 = self.pic_probe_any(rb + pc, o, atom);
            if h0 != -1 {
                let way = self.pic_way as usize;
                if h0 < 0 || self.pic[way + 4] == 0 {
                    let r = if h0 >= 0 { self.objs[h0 as usize].get_slot(self.pic[way + 3] as usize) } else { Val::Undef() };
                    self.stack[(bp + w1) as usize] = r;
                    return false;
                }
                // a getter on the chain: on to its call
            }
        }
        if o >= 0 && h0 == -1 {
            let site = (rb + pc) as usize;
            let c = self.rcode[site].c;
            let c2 = self.ic2_hit(site, o);
            if c2 >= 0 {
                self.rcode[site].c = c2;
                self.ic2[site] = c;
                let r = self.objs[o as usize].get_slot((c2 & 65535) as usize);
                self.stack[(bp + w1) as usize] = r;
                return false;
            }
            // a site that sees many shapes: the shared table of own slots
            let osh = self.objs[o as usize].shape as int;
            let ot = (((osh * 31 + atom) & (OWN_N - 1)) * 2) as usize;
            if self.own_tab.len() > 0 && self.own_tab[ot + 1] == atom as i32 && ((self.own_tab[ot] as int) >> 16) == osh {
                let nc = self.own_tab[ot];
                self.rcode[site].c = nc;
                if c >= 65536 {
                    self.ic2_keep(site, c);
                }
                let r = self.objs[o as usize].get_slot(((nc as int) & 65535) as usize);
                self.stack[(bp + w1) as usize] = r;
                return false;
            }
            let slot = self.ic_get(o, atom, (c as int), pi, pc + 1);
            self.rcode[site].c = self.protos[pi].code[pc as usize].c;
            if slot >= 0 && self.rcode[site].c >= 65536 {
                while (self.own_tab.len() as int) < OWN_N * 2 {
                    self.own_tab.push(-1);
                }
                self.own_tab[ot] = self.rcode[site].c;
                self.own_tab[ot + 1] = atom as i32;
            }
            if slot >= 0 && c >= 65536 {
                self.ic2_keep(site, c);
            }
            if slot >= 0 {
                let r = self.objs[o as usize].get_slot(slot as usize).clone();
                self.stack[(bp + w1) as usize] = r;
                return false;
            }
            if atom == A_LENGTH && (self.objs[o as usize].class == C_ARRAY || self.objs[o as usize].class == C_ARGUMENTS) && self.find(o, atom) < 0 {
                let r = Val::NumC(self.evecs[self.objs[o as usize].elems as usize].v.len() as double);
                self.stack[(bp + w1) as usize] = r;
                // the next read here takes rrun's array-length path
                self.rcode[(rb + pc) as usize].c = -4;
                return false;
            }
            // an own getter (an object literal's `get x()`): a plain
            // function runs as a call in this loop, not in a nested run
            let os = self.find(o, atom);
            if os >= 0 && (self.attr_at(o, os) & P_ACCESSOR) != 0 && self.objs[o as usize].class != C_PROXY {
                let acc = self.objs[o as usize].get_slot(os as usize);
                let ao = obj_of(&acc);
                if ao >= 0 {
                    let g = self.evecs[self.objs[ao as usize].elems as usize].v[0];
                    let go = obj_of(&g);
                    if go >= 0 && self.objs[go as usize].class == C_FUNCTION {
                        let plain = {
                            let p = &self.protos[self.objs[go as usize].func as usize];
                            p.rest < 0 && !p.class_ctor && !p.generator && !p.is_async
                        };
                        if plain {
                            let recv = if (w0 & 255) == R_GET_PROP { *self.rget(bp, w2) } else { self.frames[fi].this_val };
                            if self.simple_getter(self.objs[go as usize].func as usize, &recv, (bp + w1) as usize) {
                                return false;
                            }
                            self.frames[fi].pc = pc + 1;
                            let fpos = bp + self.protos[pi].fsize;
                            self.grow_stack((fpos + 2) as usize);
                            self.stack[fpos as usize] = g;
                            self.stack[(fpos + 1) as usize] = recv;
                            return self.renter(go, fpos, 0, bp + w1);
                        }
                    }
                }
            }
        }
        if o >= 0 {
            let h = if h0 != -1 { h0 } else { self.pic_get(rb + pc, o, atom) };
            if h != -1 {
                let way = self.pic_way as usize;
                let r = if h >= 0 { self.objs[h as usize].get_slot(self.pic[way + 3] as usize) } else { Val::Undef() };
                if h < 0 || self.pic[way + 4] == 0 {
                    self.stack[(bp + w1) as usize] = r;
                    self.rcode[(rb + pc) as usize].c = -3;
                    return false;
                }
                // a getter: a plain function runs as a call in this loop
                self.rcode[(rb + pc) as usize].c = -3;
                let g = self.evecs[self.objs[obj_of(&r) as usize].elems as usize].v[0];
                let go = obj_of(&g);
                if go >= 0 && self.objs[go as usize].class == C_NATIVE && (self.objs[go as usize].func as int) == crate::dom::NF_DOM {
                    // a DOM node's own field or link
                    let recv = if (w0 & 255) == R_GET_PROP { *self.rget(bp, w2) } else { self.frames[fi].this_val };
                    let s = self.node_of(&recv);
                    if s >= 0 {
                        let op = self.objs[go as usize].pos as int;
                        let q = if op < crate::dom::DF_MAKE { self.dom_quick(op, s) } else { Val::Undef() };
                        if !q.is_undef() {
                            self.stack[(bp + w1) as usize] = q;
                            return false;
                        }
                    }
                }
                if go >= 0 && self.objs[go as usize].class == C_NATIVE && (self.objs[go as usize].func as int) == crate::typed::NF_TA_LEN {
                    // TypedArray.prototype.length's own getter on a typed array
                    let recv = if (w0 & 255) == R_GET_PROP { *self.rget(bp, w2) } else { self.frames[fi].this_val };
                    let ro = obj_of(&recv);
                    if ro >= 0 && self.objs[ro as usize].class == C_TYPED {
                        self.stack[(bp + w1) as usize] = Val::NumC(self.ta_length(ro) as double);
                        return false;
                    }
                }
                if go >= 0 && self.objs[go as usize].class == C_FUNCTION {
                    let gp = self.objs[go as usize].func as usize;
                    let plain = {
                        let p = &self.protos[gp];
                        p.rest < 0 && !p.class_ctor && !p.generator && !p.is_async
                    };
                    if plain {
                        let recv = if (w0 & 255) == R_GET_PROP { *self.rget(bp, w2) } else { self.frames[fi].this_val };
                        if self.simple_getter(gp, &recv, (bp + w1) as usize) {
                            return false;
                        }
                        self.frames[fi].pc = pc + 1;
                        let fpos = bp + self.protos[pi].fsize;
                        while (self.stack.len() as int) < fpos + 2 {
                            self.stack.push(Val::Undef());
                        }
                        self.stack[fpos as usize] = g;
                        self.stack[(fpos + 1) as usize] = recv;
                        return self.renter(go, fpos, 0, bp + w1);
                    }
                }
            }
        }
        let v = if (w0 & 255) == R_GET_PROP { self.rget(bp, w2).clone() } else { self.frames[fi].this_val.clone() };
        self.frames[fi].pc = pc + 1;
        if o >= 0 && self.objs[o as usize].class == C_PROXY {
            let fpos = bp + self.protos[pi].fsize;
            if self.r_proxy_get(o, atom, v, fpos, bp + w1) {
                return true;
            }
        }
        let r = self.get(&v, atom);
        if !self.throwing {
            self.stack[(bp + w1) as usize] = r;
        }
        false
    }

    /// A getter whose code is only `return this.x` or `return this.#x` (a
    /// field): the receiver's own data property's value into stack[dst]
    /// without the call, true; false when the getter has other code or
    /// the receiver has no such own data property (the getter runs then).
    fn simple_getter(&mut self, gp: usize, recv: &Val, dst: usize) -> bool {
        let n = self.protos[gp].code.len();
        let atom = if n == 3 {
            let a = self.protos[gp].code[0];
            if (a.code as int) != OP_GET_THIS_PROP || (self.protos[gp].code[1].code as int) != OP_RETURN {
                return false;
            }
            a.a as int
        } else if n == 4 {
            let a = self.protos[gp].code[1];
            if (self.protos[gp].code[0].code as int) != OP_THIS || (a.code as int) != OP_GET_PRIVATE || a.b != -1 || (self.protos[gp].code[2].code as int) != OP_RETURN {
                return false;
            }
            a.a as int
        } else {
            return false;
        };
        let o = obj_of(recv);
        if o < 0 || self.objs[o as usize].class == C_PROXY {
            return false;
        }
        let slot = self.find(o, atom);
        if slot < 0 || (self.attr_at(o, slot) & (P_ACCESSOR | P_MAPPED)) != 0 {
            return false;
        }
        self.stack[dst] = self.objs[o as usize].get_slot(slot as usize);
        true
    }

    /// `p[atom]` (receiver `recv`) for a proxy of a plain object whose
    /// handler has its own `get`, a plain JS function: the trap runs as a
    /// call in this loop, not in a nested run, and its result goes to
    /// `dst`. False when that does not apply: then nothing was done and
    /// the caller takes the ordinary way (proxy_get_atom). The invariant
    /// for a non-configurable own property of the target is checked
    /// before the call (a trap that makes one on its own target as it runs
    /// is not checked against it).
    pub fn r_proxy_get(&mut self, p: int, atom: int, recv: Val, fpos: int, dst: int) -> bool {
        let target = self.objs[p as usize].env as int;
        let handler = self.colds[self.objs[p as usize].cold as usize].home;
        if handler < 0 || target < 0 || self.proxy_hooks < 0 || self.objs[target as usize].class != C_OBJECT || self.objs[handler as usize].class != C_OBJECT {
            return false;
        }
        let hs = self.find(handler, A_GET);
        if hs < 0 || (self.attr_at(handler, hs) & P_ACCESSOR) != 0 {
            return false;
        }
        let trap = self.objs[handler as usize].get_slot(hs as usize);
        let go = obj_of(&trap);
        if go < 0 || self.objs[go as usize].class != C_FUNCTION {
            return false;
        }
        let plain = {
            let q = &self.protos[self.objs[go as usize].func as usize];
            q.rest < 0 && !q.class_ctor && !q.generator && !q.is_async
        };
        if !plain {
            return false;
        }
        let ts = self.find(target, atom);
        if ts >= 0 && (self.attr_at(target, ts) & P_FIXED) != 0 {
            return false;
        }
        let k = self.key_val(atom);
        self.grow_stack((fpos + 5) as usize);
        self.stack[fpos as usize] = trap;
        self.stack[(fpos + 1) as usize] = Val::Obj(handler);
        self.stack[(fpos + 2) as usize] = Val::Obj(target);
        self.stack[(fpos + 3) as usize] = k;
        self.stack[(fpos + 4) as usize] = recv;
        self.renter(go, fpos, 3, dst)
    }

    /// The stack at least `want` long, undefined past its end.
    #[inline]
    pub fn grow_stack(&mut self, want: usize) {
        while self.stack.len() < want {
            self.stack.push(Val::Undef());
        }
    }

    /// Where frame fi's register code starts in rcode.
    #[inline]
    fn rbase_of(&self, fi: usize) -> int {
        self.protos[self.frames[fi].proto as usize].rbase
    }

    /// A read of `atom`, which `o` does not have itself, from o's
    /// prototype or the one after it, through the cache of rcode site
    /// `site`: the object holding it (its slot is the entry's 5th int), or
    /// -1 when the cache does not know and could not learn it.
    fn pic_get(&mut self, site: int, o: int, atom: int) -> int {
        let si = site as usize;
        if si >= self.rpic.len() {
            while self.rpic.len() < self.rcode.len() {
                self.rpic.push(-1);
            }
        }
        let h = self.pic_probe_any(site, o, atom);
        if h != -1 {
            return h;
        }
        self.pic_learn(si, o, atom)
    }

    /// pic_get's lookup without learning: the holder, -2 for a chain
    /// known to end without the property, -1 for no way that fits.
    #[inline(always)]
    fn pic_probe(&mut self, site: int, o: int) -> int {
        let e0 = self.rpic[site as usize];
        if e0 < 0 {
            return -1;
        }
        let epoch = self.chain_epoch as i32;
        let osh = self.ob(o).shape;
        let mut w: int = 0;
        while w < PIC_WAYS {
            let b = ((e0 + w as i32) * PIC_W as i32) as usize;
            w += 1;
            if i32_at(&self.pic, b) != osh || i32_at(&self.pic, b + 1) != epoch {
                continue;
            }
            let h = self.pic_follow(b, o);
            if h != -1 {
                return h;
            }
        }
        -1
    }

    /// pic_probe, then the shared cache (pic_mega) when no way fits.
    #[inline(always)]
    fn pic_probe_any(&mut self, site: int, o: int, atom: int) -> int {
        let h = self.pic_probe(site, o);
        if h != -1 || self.pic_mega < 0 || self.rpic[site as usize] < 0 {
            return h;
        }
        let osh = self.ob(o).shape;
        self.pic_mega_probe(o, osh, atom)
    }

    /// The way at `b` (its shape and epoch fit o) followed up o's chain:
    /// the holder (pic_way set), -2 for a chain that ends without the
    /// property, -1 when a prototype on the way changed.
    #[inline(always)]
    fn pic_follow(&mut self, b: usize, o: int) -> int {
        let depth = i32_at(&self.pic, b + 2) as usize;
        let mut cur = o;
        let mut k: usize = 0;
        while k < depth {
            let pk = i32_at(&self.pic, b + 5 + 2 * k);
            // pk is alive when cur's prototype is pk
            if self.ob(cur).proto != pk || self.ob(pk as int).shape != i32_at(&self.pic, b + 6 + 2 * k) {
                return -1;
            }
            cur = pk as int;
            k += 1;
        }
        if i32_at(&self.pic, b + 3) >= 0 {
            self.pic_way = b as int;
            return cur;
        }
        if self.ob(cur).proto < 0 {
            return -2;
        }
        -1
    }

    /// The shared cache's entry for (shape, atom), PIC_W ints in pic.
    #[inline(always)]
    fn pic_mega_at(&self, osh: i32, atom: int) -> usize {
        let hsh = (osh as int) * 40503 + atom * 9973;
        ((self.pic_mega + (hsh & (PIC_MEGA - 1))) * PIC_W) as usize
    }

    /// pic_probe past a site's ways: the shared cache (pic_mega).
    #[inline(never)]
    fn pic_mega_probe(&mut self, o: int, osh: i32, atom: int) -> int {
        let b = self.pic_mega_at(osh, atom);
        if i32_at(&self.pic, b) != osh || i32_at(&self.pic, b + (PIC_W as usize) - 1) != atom as i32 || i32_at(&self.pic, b + 1) != self.chain_epoch as i32 {
            return -1;
        }
        self.pic_follow(b, o)
    }

    /// pic_get's miss: the chain read and kept in a way of site si.
    #[inline(never)]
    fn pic_learn(&mut self, si: usize, o: int, atom: int) -> int {
        let e0 = self.rpic[si];
        // learn it: plain objects on the way, then a property or the end of
        // the chain
        // a dictionary receiver gains keys without a shape change or an
        // epoch (add_own): not cached
        if !self.pic_plain(o, atom) || self.shapes[self.objs[o as usize].shape as usize].owned || self.find(o, atom) >= 0 {
            return -1;
        }
        let mut chain: Vec<int> = Vec::new();
        let mut cur = o;
        let mut slot: int = -1;
        loop {
            let nx = self.objs[cur as usize].proto as int;
            if nx < 0 {
                break;
            }
            if (chain.len() as int) >= PIC_DEPTH || self.objs[nx as usize].class == C_PROXY {
                return -1;
            }
            chain.push(nx);
            cur = nx;
            slot = self.find(cur, atom);
            if slot >= 0 {
                break;
            }
            if !self.pic_plain(cur, atom) {
                return -1;
            }
        }
        if chain.is_empty() {
            return -1;
        }
        let acc = slot >= 0 && (self.attr_at(cur, slot) & P_ACCESSOR) != 0;
        let base = if e0 >= 0 {
            e0
        } else {
            let n = self.pic.len() as int / PIC_W;
            let mut k: int = 0;
            while k < PIC_W * PIC_WAYS {
                self.pic.push(-1);
                k += 1;
            }
            self.pic[(n * PIC_W + PIC_W - 1) as usize] = 0;
            self.rpic[si] = n as i32;
            n as i32
        };
        // the next way in turn (the first entry's last int counts)
        let ti = (base * PIC_W as i32 + PIC_W as i32 - 1) as usize;
        let turn = self.pic[ti];
        self.pic[ti] = (turn + 1) % PIC_WAYS as i32;
        let b = ((base + turn) * PIC_W as i32) as usize;
        self.pic_fill(b, o, &chain, slot, acc);
        // a site that has seen more shapes than its ways also fills the
        // shared cache (made at the first such site)
        if e0 >= 0 && i32_at(&self.pic, b) != -1 && self.pic_seen_all(base) {
            if self.pic_mega < 0 {
                self.pic_mega = self.pic.len() as int / PIC_W;
                let mut k: int = 0;
                while k < PIC_W * PIC_MEGA {
                    self.pic.push(-1);
                    k += 1;
                }
            }
            let m = self.pic_mega_at(self.objs[o as usize].shape as i32, atom);
            self.pic_fill(m, o, &chain, slot, acc);
            self.pic[m + (PIC_W as usize) - 1] = atom as i32;
        }
        self.pic_way = b as int;
        if slot < 0 {
            -2
        } else {
            cur
        }
    }

    /// One way's ints at `b`: o's shape, the epoch, the chain (each
    /// prototype and its shape), the slot (-1: absent) and the accessor bit.
    fn pic_fill(&mut self, b: usize, o: int, chain: &Vec<int>, slot: int, acc: bool) {
        self.pic[b] = self.objs[o as usize].shape as i32;
        self.pic[b + 1] = self.chain_epoch as i32;
        self.pic[b + 2] = chain.len() as i32;
        self.pic[b + 3] = slot as i32;
        self.pic[b + 4] = if acc { 1 } else { 0 };
        let mut k: usize = 0;
        while k < chain.len() {
            let x = chain[k];
            self.pic[b + 5 + 2 * k] = x as i32;
            self.pic[b + 6 + 2 * k] = self.objs[x as usize].shape as i32;
            k += 1;
        }
    }

    /// Whether every way of the site at `base` holds an entry of this
    /// epoch (the site is past what its ways keep).
    fn pic_seen_all(&self, base: i32) -> bool {
        let mut w: i32 = 0;
        while w < PIC_WAYS as i32 {
            let b = ((base + w) * PIC_W as i32) as usize;
            if self.pic[b] == -1 || self.pic[b + 1] != self.chain_epoch as i32 {
                return false;
            }
            w += 1;
        }
        true
    }

    /// Whether a miss of `atom` on `x` just goes on to its prototype
    /// (get_obj): no proxy, no property made on demand.
    #[inline]
    fn pic_plain(&self, x: int, atom: int) -> bool {
        let c = self.objs[x as usize].class;
        if c == C_OBJECT {
            return true;
        }
        if c == C_TYPED {
            // a typed array's length is TypedArray.prototype's getter
            return atom != A_NAME && atom != A_PROTOTYPE;
        }
        c != C_PROXY && c != C_STRING && atom != A_LENGTH && atom != A_NAME && atom != A_PROTOTYPE
    }

    /// R_SET_PROP past its inline cache, or one that keeps its value; true
    /// when it entered a setter's frame (the caller goes on in that frame).
    #[inline(never)]
    pub fn r_set_prop_slow(&mut self, o: int, pi: usize, rb: int, bp: int, fi: usize, pc: int, w0: int, w1: int, w2: int, w3: int) -> bool {
        let val = self.rget(bp, w2).clone();
        let mut done = false;
        if o >= 0 && w3 <= -2 {
            // the cache's transition: a plain object of the shape before
            // takes the property as its next slot
            let t = -2 - w3;
            let sh = self.objs[o as usize].shape as int;
            if (t >> 16) == sh && self.add_cached(o, pi, pc) {
                let after = (t & 65535) as int;
                self.objs[o as usize].shape = after as i32;
                let most = self.shapes[self.holder(after)].keys.len();
                slot_room(&mut self.objs[o as usize], most);
                self.push_val(o, val);
                if ((w0 >> 8) & 255) == 1 {
                    self.stack[(bp + w1) as usize] = val;
                }
                return false;
            }
        }
        if o >= 0 {
            let slot = if w3 >= 65536 && (w3 >> 16) == self.objs[o as usize].shape as int {
                w3 & 65535
            } else {
                let site = (rb + pc) as usize;
                let c2 = self.ic2_hit(site, o);
                if c2 >= 0 {
                    self.rcode[site].c = c2;
                    self.ic2[site] = w3 as i32;
                    (c2 & 65535) as int
                } else {
                    let atom = self.ratom(pi, pc);
                    let s = self.ic_set(o, atom, w3, pi, pc + 1);
                    self.rcode[site].c = self.protos[pi].code[pc as usize].c;
                    if s >= 0 && w3 >= 65536 {
                        self.ic2_keep(site, w3 as i32);
                    }
                    s
                }
            };
            if slot >= 0 {
                self.put_slot(o, slot, val.clone());
                done = true;
            }
        }
        if !done && o >= 0 && self.any_setter && self.objs[o as usize].class == C_OBJECT && self.r_setter_call(o, pi, bp, fi, pc, w0, w1, &val) {
            return true;
        }
        if !done {
            let target = self.rget(bp, w1).clone();
            self.frames[fi].pc = pc + 1;
            let atom = self.ratom(pi, pc);
            let sh = if o >= 0 { self.objs[o as usize].shape as int } else { -1 };
            self.set(&target, atom, val.clone());
            if sh >= 0 && sh < 32768 && !self.throwing && self.add_cached(o, pi, pc) {
                // an add that went to the next slot: the transition is cached
                let sh2 = self.objs[o as usize].shape as int;
                if sh2 != sh && sh2 < 65536 && !self.shapes[sh as usize].owned && !self.shapes[sh2 as usize].owned
                    && self.shapes[sh2 as usize].nkeys == self.shapes[sh as usize].nkeys + 1 {
                    let k = self.shapes[sh as usize].nkeys as usize;
                    let h = self.holder(sh2);
                    if self.shapes[h].keys[k] == atom && self.shapes[h].attrs[k] == 0 {
                        let c = (-2 - (sh * 65536 + sh2)) as i32;
                        self.protos[pi].code[pc as usize].c = c;
                        self.rcode[(rb + pc) as usize].c = c;
                    }
                }
            }
        }
        if ((w0 >> 8) & 255) == 1 && !self.throwing {
            self.stack[(bp + w1) as usize] = val;
        }
        false
    }

    /// A setter of a plain function on o's chain runs as a call in this
    /// loop, as a getter does (r_get_prop_slow), not in a nested run: true
    /// when its frame was entered.
    fn r_setter_call(&mut self, o: int, pi: usize, bp: int, fi: usize, pc: int, w0: int, w1: int, val: &Val) -> bool {
        let atom = self.ratom(pi, pc);
        if atom == A_PROTO || !self.setter_atom(atom) {
            return false;
        }
        let mut cur = o;
        let mut pair: int = -1;
        while cur >= 0 {
            let class = self.objs[cur as usize].class;
            if class == C_PROXY || class == C_TYPED {
                return false;
            }
            let slot = self.find(cur, atom);
            if slot >= 0 {
                if (self.attr_at(cur, slot) & P_ACCESSOR) == 0 {
                    return false;
                }
                pair = obj_of(&self.objs[cur as usize].get_slot(slot as usize));
                break;
            }
            cur = self.objs[cur as usize].proto as int;
        }
        if pair < 0 {
            return false;
        }
        let f = self.evecs[self.objs[pair as usize].elems as usize].v[1];
        let fo = obj_of(&f);
        if fo < 0 || self.objs[fo as usize].class != C_FUNCTION {
            return false;
        }
        let plain = {
            let p = &self.protos[self.objs[fo as usize].func as usize];
            p.rest < 0 && !p.class_ctor && !p.generator && !p.is_async
        };
        if !plain {
            return false;
        }
        self.frames[fi].pc = pc + 1;
        if ((w0 >> 8) & 255) == 1 {
            // the assignment's value, where the object was
            self.stack[(bp + w1) as usize] = val.clone();
        }
        let fpos = bp + self.protos[pi].fsize;
        while (self.stack.len() as int) < fpos + 3 {
            self.stack.push(Val::Undef());
        }
        self.stack[fpos as usize] = f;
        self.stack[(fpos + 1) as usize] = Val::Obj(o);
        self.stack[(fpos + 2) as usize] = val.clone();
        // the setter's result is dropped: it goes to the slot the callee had
        self.renter(fo, fpos, 1, fpos)
    }

    /// The second cache of register site `site` when it holds `o`'s shape
    /// (shape * 65536 + slot), else -1.
    #[inline]
    fn ic2_hit(&self, site: usize, o: int) -> i32 {
        if site < self.ic2.len() {
            let c2 = self.ic2[site];
            if c2 >= 65536 && (c2 >> 16) == self.objs[o as usize].shape {
                return c2;
            }
        }
        -1
    }

    /// Keeps `c` (a cache the site's c held before a miss) as its second.
    fn ic2_keep(&mut self, site: usize, c: i32) {
        if site >= self.ic2.len() {
            let n = if self.rcode.len() > site { self.rcode.len() } else { site + 1 };
            while self.ic2.len() < n {
                self.ic2.push(-1);
            }
        }
        self.ic2[site] = c;
    }

    /// Whether an add of the property of the set op at pc to `o` may skip
    /// set_obj: a plain extensible object, no setter or read-only property
    /// of that name anywhere, no proxy that could be on its chain.
    fn add_cached(&self, o: int, pi: usize, pc: int) -> bool {
        let ob = &self.objs[o as usize];
        if ob.class != C_OBJECT || !ob.extensible || (self.proxy_made && self.proxy_on_chain(o)) {
            return false;
        }
        let atom = self.ratom(pi, pc);
        atom != A_PROTO && !self.setter_atom(atom)
    }

    #[inline(never)]
    pub fn r_set_elem_slow(&mut self, bp: int, fi: usize, pc: int, w1: int, w2: int, val: Val) {
        let target = self.rget(bp, w1).clone();
        let kv = self.rget(bp, w2).clone();
        self.frames[fi].pc = pc + 1;
        self.set_elem(&target, &kv, val);
    }

    /// R_GET_METHOD: the method and its receiver into w1, w1 + 1; the
    /// chain cache answers here, the rest goes to r_get_method_slow.
    #[inline(never)]
    pub fn r_get_method(&mut self, bp: int, w1: int, w2: int, w3: int, rb: int, fi: usize, pc: int, w0: int) {
        let v = *self.rget(bp, w2);
        if w3 <= MC_BASE {
            if let Some(o) = v.as_obj() {
                // a method one prototype up: the site's entry in mcache
                let k = ((MC_BASE - w3) * 5) as usize;
                let (osh, p) = {
                    let ob = self.ob(o);
                    (ob.shape, ob.proto)
                };
                if k + 4 < self.mcache.len() && i32_at(&self.mcache, k) == osh && i32_at(&self.mcache, k + 1) == (self.chain_epoch as i32) && p == i32_at(&self.mcache, k + 2) {
                    let po = self.ob(p as int);
                    if po.shape == i32_at(&self.mcache, k + 3) {
                        let f = slot_at(po, i32_at(&self.mcache, k + 4) as usize);
                        if let Some(fo) = f.as_obj() {
                            let fc = self.ob(fo).class;
                            if fc == C_FUNCTION || fc == C_NATIVE {
                                self.rset((bp + w1) as usize, f);
                                self.rset((bp + w1 + 1) as usize, v);
                                return;
                            }
                        }
                    }
                }
            }
        }
        self.r_get_method_more(bp, rb, fi, pc, w0, w1, v, w3);
    }

    /// R_GET_METHOD on a string, at a site that learnt String.prototype's
    /// slot -16 - w3 (r_get_method_more's first case, its key checked as an
    /// inline cache's): the method and receiver put in place, the next pc
    /// returned; for the native charCodeAt, r_char_code_call's pc after the
    /// call when it answers the call too; -1 when the site has no such slot
    /// (nothing done: r_get_method's way then).
    #[inline(never)]
    pub fn r_str_method(&mut self, bp: int, rb: int, fi: usize, pc: int, w0: int, w1: int, w2: int, w3: int) -> int {
        if w3 <= MC_BASE || w3 > -16 {
            return -1;
        }
        let sp = self.string_proto;
        let slot = -16 - w3;
        let sh = self.ob(sp).shape;
        // this site's key in the slot as last checked (sm_memo, five
        // numbers for each of 16 sites by site % 16): same shape and
        // epoch, so the slot still holds it as a data property
        let site = rb + pc;
        let e = ((site & 15) * 5) as usize;
        while self.sm_memo.len() < 80 {
            self.sm_memo.push(-1);
        }
        let m = &self.sm_memo;
        let known = i32_at(m, e) == sh && i32_at(m, e + 1) == (self.shape_epoch as i32) && (i32_at(m, e + 2) as int) == slot && (i32_at(m, e + 3) as int) == site;
        if !known {
            let atom = self.protos[self.frames[fi].proto as usize].code[pc as usize].a as int;
            if self.ic_slot(sp, atom, slot, false) < 0 {
                return -1;
            }
            let f0 = obj_of(&slot_at(self.ob(sp), slot as usize));
            let cc = if f0 >= 0 && self.ob(f0).class == C_NATIVE && (self.ob(f0).func as int) == crate::builtins::NF_SP_CHARCODEAT { f0 } else { -1 };
            self.sm_memo[e] = sh;
            self.sm_memo[e + 1] = self.shape_epoch as i32;
            self.sm_memo[e + 2] = slot as i32;
            self.sm_memo[e + 3] = site as i32;
            self.sm_memo[e + 4] = cc as i32;
        }
        let v = *self.rget(bp, w2);
        let f = slot_at(self.ob(sp), slot as usize);
        let fo = obj_of(&f);
        // the native charCodeAt checked then (and still: the id could be
        // another object's by now)
        if fo >= 0 && (fo as i32) == i32_at(&self.sm_memo, e + 4) && self.ob(fo).class == C_NATIVE && (self.ob(fo).func as int) == crate::builtins::NF_SP_CHARCODEAT {
            let to = self.r_char_code_call(bp, rb, pc, w0, w1, v);
            if to >= 0 {
                return to;
            }
        }
        self.rset((bp + w1) as usize, f);
        self.rset((bp + w1 + 1) as usize, v);
        pc + 1 + (w0 >> 16)
    }

    /// R_GET_METHOD of String.prototype's native charCodeAt on string `t`
    /// (r_get_method_more found it) followed by its one argument's R_MOVE
    /// and the R_CALL (a method call of one argument): when char_code_fast
    /// answers, the answer goes where the call puts it and the pc after the
    /// call is returned (the method, receiver and argument are not written
    /// to the call's slots: nothing reads them after it); -1 otherwise,
    /// nothing done.
    #[inline(always)]
    pub fn r_char_code_call(&mut self, bp: int, rb: int, pc: int, w0: int, w1: int, t: Val) -> int {
        // the ops after a method get: a function's code ends with a return,
        // so the get and a move are never its last
        let p1 = pc + 1 + (w0 >> 16);
        let m = op_at(&self.rcode, (rb + p1) as usize);
        if ((m.code & 255) as int) != R_MOVE || (m.a as int) != w1 + 2 {
            return -1;
        }
        let p2 = p1 + 1 + ((m.code >> 16) as int);
        let c = op_at(&self.rcode, (rb + p2) as usize);
        if ((c.code & 255) as int) != R_CALL || (c.a as int) != w1 || (c.b as int) != 1 || ((c.code >> 8) & 255) != 0 {
            return -1;
        }
        let a = *self.rget(bp, m.b as int);
        let mut r = Val::Undef();
        if let Some(h) = t.as_str() { if let Some(x) = a.as_num() {
            let u = self.char_unit(h, x);
            if u != -1.0 {
                r = Val::NumC(u);
            }
        }}
        if r.is_undef() {
            r = self.char_code_fast(&t, &a);
            if r.is_undef() {
                return -1;
            }
        }
        let dst = if c.c > 0 { bp + (c.c as int) - 1 } else { bp + w1 };
        self.stack[dst as usize] = r;
        p2 + 1 + ((c.code >> 16) as int)
    }

    /// r_get_method past the site's mcache entry: a primitive's method,
    /// the receiver's own property, the site's ways (pic).
    #[inline(never)]
    fn r_get_method_more(&mut self, bp: int, rb: int, fi: usize, pc: int, w0: int, w1: int, v: Val, w3: int) {
        if w3 > MC_BASE && w3 <= -16 {
            if v.is_str() || v.is_num() {
                // a string's (number's) method: String.prototype's
                // (Number.prototype's) slot -16 - w3, its key checked as an
                // inline cache's
                let sp = if v.is_num() { self.number_proto } else { self.string_proto };
                let atom = self.protos[self.frames[fi].proto as usize].code[pc as usize].a as int;
                let slot = self.ic_slot(sp, atom, -16 - w3, false);
                if slot >= 0 {
                    let f = slot_at(self.ob(sp), slot as usize);
                    self.rset((bp + w1) as usize, f);
                    self.rset((bp + w1 + 1) as usize, v);
                    return;
                }
            }
        }
        if let Some(o) = v.as_obj() {
            if w3 >= 65536 && ((w3 >> 16) as int) == self.ob(o).shape as int {
                // the cache's shape: o's own data property
                let f = slot_at(self.ob(o), (w3 & 65535) as usize);
                if ((w0 >> 8) & 255) != 0 || self.is_callable(&f) {
                    self.rset((bp + w1) as usize, f);
                    self.rset((bp + w1 + 1) as usize, v);
                    return;
                }
            }
            let site = rb + pc;
            if (site as usize) < self.rpic.len() {
                // a way that fits o's shape was learnt on that shape
                // without the property of its own
                let mut h = self.pic_probe(site, o);
                if h == -1 && self.pic_mega >= 0 && self.rpic[site as usize] >= 0 {
                    let atom = self.protos[self.frames[fi].proto as usize].code[pc as usize].a as int;
                    let osh = self.ob(o).shape;
                    h = self.pic_mega_probe(o, osh, atom);
                }
                if h != -1 && (h < 0 || i32_at(&self.pic, (self.pic_way + 4) as usize) == 0) {
                    let f = if h >= 0 { slot_at(self.ob(h), i32_at(&self.pic, (self.pic_way + 3) as usize) as usize) } else { Val::Undef() };
                    let fun = if let Some(fo) = f.as_obj() { self.ob(fo).class == C_FUNCTION } else { false };
                    if fun || ((w0 >> 8) & 255) != 0 || self.is_callable(&f) {
                        self.rset((bp + w1) as usize, f);
                        self.rset((bp + w1 + 1) as usize, v);
                        return;
                    }
                }
            }
        }
        self.r_get_method_slow(bp, rb, fi, pc, w0, w1, v, w3);
    }

    /// Keeps a method found one prototype up (holder h, slot) in the
    /// site's mcache entry, taking a new entry the first time.
    fn mc_learn(&mut self, site: int, o: int, h: int, slot: i32, w3: int, f: &Val) {
        let fun = if let Some(fo) = f.as_obj() { self.ob(fo).class == C_FUNCTION || self.ob(fo).class == C_NATIVE } else { false };
        if !fun || slot < 0 {
            return;
        }
        let k = if w3 <= MC_BASE { (MC_BASE - w3) as usize } else { self.mcache.len() / 5 };
        if k >= 100000000 {
            return;
        }
        while self.mcache.len() < k * 5 + 5 {
            self.mcache.push(-1);
        }
        self.mcache[k * 5] = self.ob(o).shape;
        self.mcache[k * 5 + 1] = self.chain_epoch as i32;
        self.mcache[k * 5 + 2] = h as i32;
        self.mcache[k * 5 + 3] = self.ob(h).shape;
        self.mcache[k * 5 + 4] = slot;
        self.rcode[site as usize].c = (MC_BASE - k as int) as i32;
    }

    #[inline(never)]
    fn r_get_method_slow(&mut self, bp: int, rb: int, fi: usize, pc: int, w0: int, w1: int, v: Val, w3: int) {
        self.frames[fi].pc = pc + 1;
        let pi = self.frames[fi].proto as usize;
        let atom = self.protos[pi].code[pc as usize].a as int;
        let mut f = Val::Undef();
        let mut done = false;
        if let Some(o) = (&v).as_obj() {
            let o = o;
            let slot = self.find(o, atom);
            if slot >= 0 && (self.attr_at(o, slot) & P_ACCESSOR) == 0 {
                f = self.objs[o as usize].get_slot(slot as usize).clone();
                done = true;
                let nc = self.ic_of(o, slot);
                if nc >= 65536 {
                    self.rcode[(rb + pc) as usize].c = nc as i32;
                }
            } else if slot < 0 {
                let h = self.pic_get(rb + pc, o, atom);
                if h != -1 && (h < 0 || self.pic[(self.pic_way + 4) as usize] == 0) {
                    f = if h >= 0 { self.objs[h as usize].get_slot(self.pic[(self.pic_way + 3) as usize] as usize) } else { Val::Undef() };
                    done = true;
                    if h >= 0 && (w3 == 0 || w3 <= MC_BASE) && self.ob(o).proto == h as i32 {
                        self.mc_learn(rb + pc, o, h, self.pic[(self.pic_way + 3) as usize], w3, &f);
                    }
                }
            }
        }
        if !done {
            if v.is_str() || (v.is_num() && self.number_proto >= 0) {
                if atom != A_LENGTH {
                    // String.prototype's (Number.prototype's) own method:
                    // r_get_method's primitive path next time
                    let sp = if v.is_num() { self.number_proto } else { self.string_proto };
                    let slot = self.find(sp, atom);
                    if slot >= 0 && slot < 65536 && (self.attr_at(sp, slot) & P_ACCESSOR) == 0 && self.is_callable(&self.objs[sp as usize].get_slot(slot as usize)) {
                        self.rcode[(rb + pc) as usize].c = (-16 - slot) as i32;
                    }
                }
            }
            f = self.get(&v, atom);
        }
        if !self.throwing && ((w0 >> 8) & 255) == 0 && !self.is_callable(&f) {
            let name = self.atom_str(atom);
            self.throw_type(format!("{} is not a function", name).as_str());
        }
        self.stack[(bp + w1) as usize] = f;
        self.stack[(bp + w1 + 1) as usize] = v;
    }

    /// R_CALL of what is not a plain JS function: true when the frames
    /// changed (the caller goes on through 'frames); else the result is in
    /// its slot and the stack is the frame's again.
    #[inline(never)]
    pub fn r_call_slow(&mut self, fo: int, fpos: int, argc: int, bp: int, w3: int, want: usize) -> bool {
        let dst = if w3 > 0 { bp + w3 - 1 } else { fpos };
        // a hot native (Math, hasOwnProperty, push, Map get...) in place:
        // its result to dst, its operands' slots emptied as the
        // truncation below would
        if fo >= 0 && self.ob(fo).class == C_NATIVE {
            let id = self.ob(fo).func as int;
            if id != crate::builtins::NF_CALL && id != crate::builtins::NF_APPLY && self.native_fast(id, fpos, argc) {
                if self.throwing {
                    return false;
                }
                let v = self.stack[fpos as usize];
                let mut i = fpos;
                while i < fpos + argc + 2 {
                    self.stack[i as usize] = Val::Undef();
                    i += 1;
                }
                self.stack[dst as usize] = v;
                return false;
            }
            if id != crate::builtins::NF_CALL && id != crate::builtins::NF_APPLY && id != crate::typed::NF_FAST_WRAP && !self.throwing {
                // the native's full call, as call_op makes it (native_fast
                // not tried a second time); its result to dst
                self.stack.truncate((fpos + argc + 2) as usize);
                let mut args: Vec<Val> = take_args(&mut self.arg_pool);
                let mut i = 0;
                while i < argc {
                    args.push(self.stack[(fpos + 2 + i) as usize]);
                    i += 1;
                }
                let this = self.stack[(fpos + 1) as usize];
                self.stack.truncate(fpos as usize);
                let ff = self.native_depth == self.gc_free_depth;
                self.native_depth += 1;
                // a String.prototype / Number.prototype method of primitive
                // operands: call_native's checks (array, proxy, typed...)
                // are not its, call_native2 answers it
                let mut direct = (id >= crate::builtins::NF_SP_CHARAT && id <= crate::builtins::NF_SP_ITERATOR) || (id >= crate::builtins::NF_NP_TOSTRING && id <= crate::builtins::NF_NP_TOEXPONENTIAL);
                let mut k = 0;
                while direct && k < args.len() {
                    if obj_of(&args[k]) >= 0 {
                        direct = false;
                    }
                    k += 1;
                }
                let r = if direct {
                    self.call_native2(id, fo, this, &args, false, Val::Undef())
                } else {
                    self.nat_ff = ff;
                    self.call_native(id, fo, this, &args, false, Val::Undef())
                };
                self.native_depth -= 1;
                give_args(&mut self.arg_pool, args);
                self.stack.push(r);
                if self.throwing {
                    return false;
                }
                if self.stack.len() < want {
                    grow_stack(&mut self.stack, want);
                }
                if dst != fpos {
                    self.stack[dst as usize] = r;
                }
                return false;
            }
        }
        let nf = self.frames.len();
        self.stack.truncate((fpos + argc + 2) as usize);
        let mut fo = fo;
        let mut fpos = fpos;
        let mut argc = argc;
        if fo >= 0 && self.ob(fo).class == C_NATIVE && (self.ob(fo).func as int) == crate::typed::NF_FAST_WRAP && (self.ob(fo).env as int) >= 0 {
            // a __fastWrap method's other cases: its prelude function, entered here
            fo = self.ob(fo).env as int;
            self.stack[fpos as usize] = Val::Obj(fo);
        }
        while fo >= 0 && self.ob(fo).class == C_NATIVE && (self.ob(fo).func as int) == crate::builtins::NF_CALL {
            // f.call(this, a…): [call, f, this, a…] is already [f, this, a…]
            // one slot on, so f is called there (its result still goes to dst)
            if argc == 0 {
                self.stack.push(Val::Undef());
                argc = 1;
            }
            fo = obj_of(&self.stack[(fpos + 1) as usize]);
            fpos += 1;
            argc -= 1;
        }
        if fo >= 0 && self.ob(fo).class == C_NATIVE && (self.ob(fo).func as int) == crate::builtins::NF_APPLY {
            // f.apply(this, arr) of a plain JS f: [apply, f, this, arr] as
            // [f, this, a…] one slot on, so f is entered in place below
            let g = obj_of(&self.stack[(fpos + 1) as usize]);
            if g >= 0 && self.ob(g).class == C_FUNCTION && fpos + 1 != dst {
                let arr = if argc >= 2 { self.stack[(fpos + 3) as usize] } else { Val::Undef() };
                if argc < 1 {
                    self.stack.push(Val::Undef());
                }
                if !self.apply_list_ok(&arr) {
                    return false;
                }
                let items = self.array_like_to_vec(&arr);
                if self.throwing {
                    return false;
                }
                self.stack.truncate((fpos + 3) as usize);
                let n = items.len() as int;
                for x in items {
                    self.stack.push(x);
                }
                fo = g;
                fpos += 1;
                argc = n;
            }
        }
        if fo >= 0 && self.ob(fo).class == C_FUNCTION && fpos != dst {
            let tp = self.ob(fo).func as usize;
            let plain = {
                let p = &self.protos[tp];
                p.rest < 0 && !p.class_ctor && !p.generator && !p.is_async
            };
            if plain {
                self.renter(fo, fpos, argc, dst);
                return true;
            }
        }
        if fo >= 0 && self.ob(fo).class == C_FUNCTION {
            self.enter_function(fo, argc, false, Val::Undef());
            self.call_result(nf, fpos, dst, want);
            return true;
        }
        if self.call_op(argc) {
            self.call_result(nf, fpos, dst, want);
            return true;
        }
        if self.throwing {
            return false;
        }
        if self.stack.len() < want {
            grow_stack(&mut self.stack, want);
        }
        if dst != fpos {
            let v = self.stack[fpos as usize];
            self.stack[dst as usize] = v;
        }
        false
    }

    /// A constructor's return of a non-object: true when it threw (a
    /// derived constructor's); otherwise the caller takes `this`.
    #[inline(never)]
    fn r_ret_construct(&mut self, v: &Val, fi: usize, pc: int) -> bool {
        if !(*v).is_undef() && self.protos[self.frames[fi].proto as usize].derived {
            self.frames[fi].pc = pc + 1;
            self.throw_type("Derived constructors may only return object or undefined");
            return true;
        }
        false
    }

    /// R_NEW_ARRAY: the n items from slot w1 on into a new array, which
    /// goes to slot w1.
    #[inline(never)]
    pub fn r_new_array(&mut self, bp: int, w1: int, n: int) {
        let p = self.array_proto;
        let a = self.alloc(C_ARRAY, p);
        let e = self.elems_id(a);
        reserve_vals(&mut self.evecs[e].v, n as usize);
        let from = bp + w1;
        let mut i = from;
        while i < from + n {
            let v = self.stack[i as usize];
            // push_elem without looking up the vector each time
            self.inc(&v);
            self.evecs[e].v.push(v);
            i += 1;
        }
        self.rset(from as usize, Val::Obj(a));
    }

    /// R_NEW of a class: its constructor (or the one Vm::ctor_target gives)
    /// entered as a frame of this loop, `this` made from the class and a
    /// base class's fields set as enter_function sets them. true when the
    /// frames changed or it threw (r_win's caller goes on through 'frames);
    /// false for a constructor with a rest parameter, which Vm::new_op
    /// enters.
    pub fn r_new_class(&mut self, fo: int, fpos: int, argc: int, fi: usize, next: int, want: usize) -> bool {
        let tfo = if self.protos[self.ob(fo).func as usize].fwd_atom == -2 { self.ctor_target(fo) } else { fo };
        let (ok, base_cls) = {
            let q = &self.protos[self.ob(tfo).func as usize];
            (q.rest < 0 && (q.class_ctor || q.constructible()), q.class_ctor && !q.derived)
        };
        if !ok {
            return false;
        }
        self.frames[fi].pc = next;
        if self.gc_due() {
            self.rgc(want);
        }
        let top = (fpos + argc + 2) as usize;
        if self.stack.len() < top {
            grow_stack(&mut self.stack, top);
        }
        let mut k = argc;
        while k > 0 {
            self.stack[(fpos + 1 + k) as usize] = self.stack[(fpos + k) as usize];
            k -= 1;
        }
        let f = self.stack[fpos as usize];
        let this = self.make_this(&f);
        self.stack[(fpos + 1) as usize] = this;
        if tfo != fo {
            self.stack[fpos as usize] = Val::Obj(tfo);
        }
        if !self.renter(tfo, fpos, argc, fpos) {
            return true;
        }
        let nf = self.frames.len() - 1;
        self.frames[nf].construct = true;
        self.frames[nf].new_target = f;
        if base_cls && !self.r_fields_frame(tfo, this) {
            self.run_fields(tfo, &this);
        }
        true
    }

    /// A base class's field initializer entered as a frame of rrun's loop
    /// above the constructor's just entered (frames' top), so that it runs
    /// first, as run_fields would before the body; its result goes to the
    /// initializer's own slot of f, past the constructor's frame. true when
    /// done or there are no fields; false for an initializer that is not a
    /// plain function (run_fields then).
    #[inline(never)]
    fn r_fields_frame(&mut self, ctor: int, this: Val) -> bool {
        let c = self.objs[ctor as usize].cold as usize;
        if self.colds[c].elems2.is_empty() {
            return true;
        }
        let f = self.colds[c].elems2[0];
        if self.fields_fast(&f, &this) {
            return true;
        }
        let fo = obj_of(&f);
        if fo < 0 || self.objs[fo as usize].class != C_FUNCTION {
            return false;
        }
        {
            let p = &self.protos[self.objs[fo as usize].func as usize];
            if p.rest >= 0 || p.class_ctor || p.generator || p.is_async {
                return false;
            }
        }
        let nf = self.frames.len() - 1;
        let fpos = self.frames[nf].bp + self.protos[self.frames[nf].proto as usize].fsize;
        while (self.stack.len() as int) < fpos + 2 {
            self.stack.push(Val::Undef());
        }
        self.stack[fpos as usize] = f;
        self.stack[(fpos + 1) as usize] = this;
        self.renter(fo, fpos, 0, fpos);
        true
    }

    /// `super.name` (OP_GET_SUPER under R_STEP_PUSH) read here when the
    /// home object's prototypes are plain objects: 1 with a data property's
    /// value in slot w1, 2 when a getter that is a plain function was
    /// entered as a frame of this loop (as r_get_prop_slow enters one), 0
    /// for anything else, which Vm::step does.
    #[inline(never)]
    pub fn r_get_super(&mut self, pi: usize, bp: int, fi: usize, pc: int, w0: int, w1: int) -> int {
        let op = self.protos[pi].code[pc as usize];
        if (op.code as int) != OP_GET_SUPER {
            return 0;
        }
        let atom = op.a as int;
        if self.atom_kind(atom) == 3 {
            return 0;
        }
        let fobj = self.frames[fi].fobj;
        let home = self.colds[self.objs[fobj as usize].cold as usize].home;
        if home < 0 {
            return 0;
        }
        let mut cur = self.objs[home as usize].proto as int;
        while cur >= 0 {
            if self.objs[cur as usize].class != C_OBJECT {
                return 0;
            }
            let slot = self.find(cur, atom);
            if slot >= 0 {
                let attr = self.attr_at(cur, slot);
                let v = self.objs[cur as usize].get_slot(slot as usize);
                if (attr & (P_ACCESSOR | P_MAPPED)) == 0 {
                    self.stack[(bp + w1) as usize] = v;
                    return 1;
                }
                if (attr & P_MAPPED) != 0 {
                    return 0;
                }
                let g = self.evecs[self.objs[obj_of(&v) as usize].elems as usize].v[0];
                let go = obj_of(&g);
                if go < 0 || self.objs[go as usize].class != C_FUNCTION {
                    return 0;
                }
                {
                    let p = &self.protos[self.objs[go as usize].func as usize];
                    if p.rest >= 0 || p.class_ctor || p.generator || p.is_async {
                        return 0;
                    }
                }
                let recv = self.frames[fi].this_val;
                self.frames[fi].pc = pc + 1 + (w0 >> 16);
                let fpos = bp + self.protos[pi].fsize;
                while (self.stack.len() as int) < fpos + 2 {
                    self.stack.push(Val::Undef());
                }
                self.stack[fpos as usize] = g;
                self.stack[(fpos + 1) as usize] = recv;
                return if self.renter(go, fpos, 0, bp + w1) { 2 } else { 1 };
            }
            cur = self.objs[cur as usize].proto as int;
        }
        0
    }

    #[inline(never)]
    pub fn r_step_push(&mut self, pi: usize, bp: int, fi: usize, pc: int, w1: int) {
        let op = self.protos[pi].code[pc as usize];
        let mut p2 = pc + 1;
        self.frames[fi].pc = p2;
        self.step(op, pi, bp, fi, &mut p2);
        if !self.throwing {
            let v = self.stack.pop().unwrap();
            self.stack[(bp + w1) as usize] = v;
        }
    }

    #[inline(never)]
    pub fn r_step_k(&mut self, pi: usize, bp: int, fi: usize, pc: int, w0: int, w1: int, w2: int, w3: int) {
        let k = (w0 >> 8) & 255;
        if k == 1 && (self.protos[pi].code[pc as usize].code as int) == OP_TO_ARRAY {
            // destructuring a plain array: read in place (OP_TO_ARRAY's case)
            let v = *self.rget(bp, w2);
            if let Some(o) = v.as_obj() {
                if self.array_iter_plain(o) {
                    self.stack[(bp + w1) as usize] = v;
                    return;
                }
            }
        }
        if k == 2 && (self.protos[pi].code[pc as usize].code as int) == OP_INSTANCEOF {
            let a = *self.rget(bp, w2);
            let b = *self.rget(bp, w3);
            let r = self.instanceof_fast(&a, &b);
            if r >= 0 {
                self.stack[(bp + w1) as usize] = Val::Bool(r == 1);
                return;
            }
        }
        if k == 2 && (self.protos[pi].code[pc as usize].code as int) == OP_IN && self.protos[pi].code[pc as usize].a == 0 {
            // `i in arr` for an element of a plain array: no stack trip
            let ov = self.rget(bp, w3).clone();
            let nv = self.rget(bp, w2).clone();
            if let Some(o) = ov.as_obj() {
                if let Some(n) = nv.as_num() {
                    let i = n as int;
                    if (i as double) == n && i >= 0 && self.objs[o as usize].class == C_ARRAY && i < self.evecs[self.objs[o as usize].elems as usize].v.len() as int && !self.is_hole(o, i) {
                        self.stack[(bp + w1) as usize] = Val::Bool(true);
                        return;
                    }
                }
            }
        }
        if k >= 1 {
            let x = self.rget(bp, w2).clone();
            self.stack.push(x);
        }
        if k >= 2 {
            let y = self.rget(bp, w3).clone();
            self.stack.push(y);
        }
        let op = self.protos[pi].code[pc as usize];
        let mut p2 = pc + 1;
        self.frames[fi].pc = p2;
        self.step(op, pi, bp, fi, &mut p2);
        if !self.throwing {
            let v = self.stack.pop().unwrap();
            self.stack[(bp + w1) as usize] = v;
        }
    }

    /// The next value of the iterator in slot w1 into slot w3; false when
    /// it is done (or threw).
    #[inline(never)]
    pub fn r_iter_next(&mut self, bp: int, fi: usize, pc: int, w1: int, w3: int) -> bool {
        let it = self.stack[(bp + w1) as usize].clone();
        let o = obj_of(&it);
        if o >= 0 && self.objs[o as usize].class == C_ITER && (self.objs[o as usize].pos & 32) != 0 && (self.objs[o as usize].pos & 3) != 3 && self.objs[o as usize].env >= 0 {
            // a Map / Set iterator (coll_next)
            self.frames[fi].pc = pc + 1;
            let (m, i, k) = (self.objs[o as usize].env as int, self.objs[o as usize].func as int, self.objs[o as usize].pos as int);
            return match self.coll_next(o, m, i, k) {
                Some(v) => {
                    self.stack[(bp + w3) as usize] = v;
                    true
                }
                None => false,
            };
        }
        let src_obj = if o >= 0 { self.colds[self.objs[o as usize].cold as usize].home } else { -1 };
        self.frames[fi].pc = pc + 1;
        let safe = self.native_depth == self.gc_free_depth;
        loop {
            match self.iter_next_s(&it, safe) {
                Some(v) => {
                    if src_obj >= 0 && self.objs[o as usize].class == C_ITER && self.for_in_recheck(o) {
                        // a key deleted since the loop began is skipped
                        if !self.has_property(src_obj, &v) {
                            continue;
                        }
                    }
                    self.stack[(bp + w3) as usize] = v;
                    return true;
                }
                None => {
                    return false;
                }
            }
        }
    }

    /// A stack op on the frame's window: where to go on, -1 when the
    /// frames changed.
    #[inline(never)]
    pub fn r_win(&mut self, pi: usize, bp: int, fi: usize, pc: int, w1: int, want: usize) -> int {
        let op = self.protos[pi].code[pc as usize];
        let code = op.code as int;
        if code == OP_TRY || code == OP_END_TRY {
            // the handler's stack height is the window's top (what the
            // truncation below would leave); the registers stay as they are
            if code == OP_TRY {
                let env = self.frames[fi].env;
                self.handlers.push(Handler { frame: fi as int, catch_pc: (op.a as int), sp: bp + w1, env: env });
            } else {
                self.handlers.pop();
            }
            self.frames[fi].pc = pc + 1;
            return pc + 1;
        }
        if code == OP_NEW {
            // a class's constructor as a frame of rrun's loop
            let argc = op.a as int;
            let fpos = bp + w1 - argc - 1;
            let fo = obj_of(&self.stack[fpos as usize]);
            if fo >= 0 && self.ob(fo).class == C_FUNCTION && self.protos[self.ob(fo).func as usize].class_ctor && self.r_new_class(fo, fpos, argc, fi, pc + 1, want) {
                return -1;
            }
        }
        if code == OP_ARRAY_SPREAD && w1 >= 2 {
            // [arr, iterable] with a plain array to spread: its elements
            // appended in place (step's first case), no window
            let t = bp + w1;
            let a = obj_of(val_at(&self.stack, (t - 2) as usize));
            let so = obj_of(val_at(&self.stack, (t - 1) as usize));
            if a >= 0 && so >= 0 && self.array_iter_plain(so) {
                let total = evec_at(&self.evecs, self.ob(a).elems as usize).v.len() + evec_at(&self.evecs, self.ob(so).elems as usize).v.len();
                if (total as int) <= MAX_ELEMS {
                    self.inc_elems(so);
                    let de = self.elems_id(a);
                    let se = self.ob(so).elems as usize;
                    evecs_append(&mut self.evecs, de, se);
                    self.frames[fi].pc = pc + 1;
                    return pc + 1;
                }
            }
        }
        if code == OP_CALL_SPREAD && w1 >= 3 {
            // [f, this, array] with f a JS function: the array's items as
            // the arguments of a call as R_CALL makes it (step's way:
            // the items as they are)
            let t = bp + w1;
            let fpos = t - 3;
            let fo = obj_of(val_at(&self.stack, fpos as usize));
            let arr = obj_of(val_at(&self.stack, (t - 1) as usize));
            if fo >= 0 && arr >= 0 && self.ob(fo).class == C_FUNCTION && self.ob(arr).class == C_ARRAY && !proto_at(&self.protos, self.ob(fo).func as usize).class_ctor {
                let ev = self.ob(arr).elems as usize;
                let n = evec_at(&self.evecs, ev).v.len();
                let end = (fpos + 2) as usize + n;
                if self.stack.len() < end {
                    grow_stack(&mut self.stack, end);
                }
                let mut k: usize = 0;
                while k < n {
                    let x = *val_at(&evec_at(&self.evecs, ev).v, k);
                    self.rset((fpos + 2) as usize + k, x);
                    k += 1;
                }
                self.frames[fi].pc = pc + 1;
                let fp = self.ob(fo).func as usize;
                let co = proto_at(&self.protos, fp).generator || proto_at(&self.protos, fp).is_async;
                self.renter(fo, fpos, n as int, if co { -1 } else { fpos });
                return -1;
            }
        }
        self.stack.truncate((bp + w1) as usize);
        let mut p2 = pc + 1;
        self.frames[fi].pc = p2;
        let mut changed = false;
        // a small BigInt literal: its text (on the window's top) read in place
        let mut done = false;
        if code == OP_GET_PRIVATE && op.b != -2 && w1 > 0 {
            // obj.#x as an own data property (Vm::priv_get's first case)
            let top = (bp + w1 - 1) as usize;
            if let Some(o) = self.stack[top].as_obj() {
                let s = self.find(o, op.a as int);
                if s >= 0 && (self.attr_at(o, s) & P_ACCESSOR) == 0 {
                    self.stack[top] = self.objs[o as usize].get_slot(s as usize);
                    done = true;
                }
            }
        } else if code == OP_SET_PRIVATE && op.c != 1 && w1 > 1 {
            // obj.#x = v for an own data property (Vm::priv_set's case)
            let top = (bp + w1 - 1) as usize;
            if let Some(o) = (self.stack[top - 1]).as_obj() {
                let s = self.find(o, op.a as int);
                if s >= 0 && (self.attr_at(o, s) & P_ACCESSOR) == 0 {
                    let val = self.stack[top];
                    self.put_slot(o, s, val);
                    self.stack.truncate(top);
                    self.stack[top - 1] = val;
                    done = true;
                }
            }
        }
        if done {
        } else if code == OP_TOSTR && w1 > 0 && !(self.stack[(bp + w1 - 1) as usize]).is_obj() {
            // a template's primitive substitution: as is (Vm::quick_op)
            done = true;
        } else if code == OP_BIGINT && w1 > 0 {
            let top = (bp + w1 - 1) as usize;
            if let Some(h) = self.stack[top].as_str() {
                let n = crate::bigint::small_big_of(self.sref(h));
                if n < crate::bigint::small_big_limit() {
                    self.stack[top] = self.bigint_small(n);
                    done = true;
                }
            }
        }
        if !done {
            changed = self.win_op(op, pi, bp, fi, &mut p2);
        }
        if self.throwing {
            return 0;
        }
        if changed {
            return -1;
        }
        while self.stack.len() < want {
            self.stack.push(Val::Undef());
        }
        if self.stack.len() > want {
            self.stack.truncate(want);
        }
        p2
    }

    /// A call of a JS function without `arguments`, a rest parameter or a
    /// class constructor's checks, from register code: [f, this, args…] at
    /// fpos. The callee's frame starts after `this` and the stack ends
    /// where the frame does.
    /// The arguments from `rest` on, as the array of a rest parameter.
    fn rest_array(&mut self, bp: int, rest: int, argc: int) -> int {
        let mut items: Vec<Val> = Vec::new();
        if argc > rest {
            reserve_vals(&mut items, (argc - rest) as usize);
        }
        let mut i = rest;
        while i < argc {
            items.push(*val_at(&self.stack, (bp + i) as usize));
            i += 1;
        }
        self.new_array(items)
    }

    /// renter for a function of rstate 2 (its row of ctab is set; translated, nothing special to
    /// set up) whose frame fits the stack: locals past the arguments
    /// cleared, this, env, the frame pushed.
    #[inline(always)]
    fn renter_plain(&mut self, fo: int, pi: usize, fpos: int, argc: int, ret: int) {
        let ct = pi * CT_W;
        let nparams = i32_at(&self.ctab, ct + 1) as int;
        let nslots = i32_at(&self.ctab, ct + 2) as int;
        let env_size = i32_at(&self.ctab, ct + 3) as int;
        let strict = i32_at(&self.ctab, ct + 4) == 1;
        let entry = i32_at(&self.ctab, ct + 5) as int;
        let bp = fpos + 2;
        let mut i = bp + if argc < nparams { argc } else { nparams };
        let upto = bp + nslots;
        while i < upto {
            self.rset(i as usize, Val::Undef());
            i += 1;
        }
        let t = *val_at(&self.stack, (bp - 1) as usize);
        let this_val = if strict || is_obj(&t) {
            t
        } else if t.is_undef() {
            Val::Obj(self.global)
        } else {
            self.sloppy_this(t)
        };
        let mut env = self.ob(fo).env as int;
        if env_size > 0 {
            env = self.renter_env(env, env_size);
        }
        self.frames.push(Frame {
            proto: pi as int,
            fobj: fo,
            pc: entry,
            bp: bp,
            env: env,
            this_val: this_val,
            new_target: Val::Undef(),
            args_obj: -1,
            construct: false,
            gen: -1,
            ret: ret,
            mv_from: -1,
            mv_to: -1,
        });
    }

    pub fn renter(&mut self, fo: int, fpos: int, argc: int, ret: int) -> bool {
        let pi = self.ob(fo).func as usize;
        if proto_at(&self.protos, pi).lazy != 0 && !self.lazy_compile(pi) {
            return false;
        }
        if proto_at(&self.protos, pi).rstate == 0 && !self.renter_translate(pi) {
            return false;
        }
        let nparams = proto_at(&self.protos, pi).nparams;
        let nslots = proto_at(&self.protos, pi).nslots;
        let fsize = proto_at(&self.protos, pi).fsize;
        let env_size = proto_at(&self.protos, pi).env_size;
        let arrow = proto_at(&self.protos, pi).arrow;
        let strict = proto_at(&self.protos, pi).strict;
        let entry = proto_at(&self.protos, pi).rentry;
        let uses_args = proto_at(&self.protos, pi).uses_args;
        let bp = fpos + 2;
        // `arguments`: made from the arguments as they came, before the
        // locals past the parameters are cleared
        let args_obj = if uses_args { self.make_args(fo, bp, argc, strict) } else { -1 };
        // a rest parameter: the arguments from its place on as an array
        // (enter_function's), written to its slot once the others are
        // cleared
        let rest = proto_at(&self.protos, pi).rest;
        let mut np = nparams;
        let mut rest_arr: int = -1;
        if rest >= 0 {
            np = rest;
            rest_arr = self.rest_array(bp, rest, argc);
        }
        let end = (bp + fsize) as usize;
        // the parameters that came stay and the other locals start
        // undefined; the slots after them are written before they are read.
        // What lies past the frame's end is left (a frame's return does not
        // shorten the stack); a collection cuts it first (rgc)
        let keep = bp + if argc < np { argc } else { np };
        let mut i = keep;
        let have = self.stack.len() as int;
        let upto = if bp + nslots < have { bp + nslots } else { have };
        while i < upto {
            self.rset(i as usize, Val::Undef());
            i += 1;
        }
        if self.stack.len() < end {
            // the stack only grows past its high-water mark here, so a
            // deep recursion is caught here at no cost to other calls
            if self.too_deep() {
                return false;
            }
            grow_stack(&mut self.stack, end);
        }
        if rest_arr >= 0 {
            self.rset((bp + rest) as usize, Val::Obj(rest_arr));
        }
        let mut nt = Val::Undef();
        let this_val = if arrow {
            let c = self.ob(fo).cold as usize;
            if !self.colds[c].elems2.is_empty() {
                nt = self.colds[c].elems2[0];
            }
            self.colds[c].prim
        } else {
            let t = *val_at(&self.stack, (bp - 1) as usize);
            if strict || is_obj(&t) {
                t
            } else if t.is_undef() {
                // a plain call f(): the global object, no call out
                Val::Obj(self.global)
            } else {
                self.sloppy_this(t)
            }
        };
        let mut env = self.ob(fo).env as int;
        if env_size > 0 {
            env = self.renter_env(env, env_size);
        }
        // translated code is unpacked already (renter_translate): only a
        // new function's code is packed (pack_code), before it first runs
        self.frames.push(Frame {
            proto: pi as int,
            fobj: fo,
            pc: entry,
            bp: bp,
            env: env,
            this_val: this_val,
            new_target: nt,
            args_obj: args_obj,
            construct: false,
            gen: -1,
            ret: ret,
            mv_from: -1,
            mv_to: -1,
        });
        true
    }

    #[inline(never)]
    /// Every function not yet in register code translated now, as its
    /// first call would (a host that forks each page's realm from one set
    /// up: the children then skip it). Functions still to be compiled
    /// lazily stay as they are. The count translated.
    pub fn translate_all(&mut self) -> int {
        let mut n: int = 0;
        let mut pi: usize = 0;
        while pi < self.protos.len() {
            if self.protos[pi].rstate == 0 && self.protos[pi].lazy == 0 {
                if self.renter_translate(pi) {
                    n += 1;
                } else {
                    self.throwing = false;
                }
            }
            pi += 1;
        }
        n
    }

    fn renter_translate(&mut self, pi: usize) -> bool {
        unpack_code(&mut self.protos[pi]);
        let e = translate(&mut self.protos[pi], &mut self.rcode, &mut self.kvals, &mut self.rtab);
        if !e.is_empty() {
            self.throw_type(e.as_str());
            return false;
        }
        let at = pi * CT_W;
        while self.ctab.len() < at + CT_W {
            self.ctab.push(0);
        }
        let p = proto_at(&self.protos, pi);
        let row: [int; 8] = [p.rstate, p.nparams, p.nslots, p.env_size, if p.strict { 1 } else { 0 }, p.rentry, p.fsize, p.rbase];
        let mut k: usize = 0;
        while k < CT_W {
            self.ctab[at + k] = row[k] as i32;
            k += 1;
        }
        true
    }

    /// A sloppy function's `this`: the global object for null and
    /// undefined, a wrapper for a primitive.
    #[inline(never)]
    fn sloppy_this(&mut self, t: Val) -> Val {
        if t.is_undef() || t.is_null() {
            return Val::Obj(self.global);
        }
        let bo = self.to_object(&t);
        Val::Obj(bo)
    }

    /// A new scope of `n` undefined slots inside `outer`.
    #[inline(never)]
    fn renter_env(&mut self, outer: int, n: int) -> int {
        let e = self.alloc(C_ENV, outer);
        let mut k = 0;
        while k < n {
            self.push_elem(e, Val::Undef());
            k += 1;
        }
        e
    }

    /// After a call that may have pushed the callee's frame (nf is the
    /// frame count before it): its result goes to dst, by the frame's
    /// return or here when it is in the slot of f already.
    pub fn call_result(&mut self, nf: usize, fpos: int, dst: int, want: usize) {
        if self.throwing || dst == fpos {
            return;
        }
        if self.frames.len() > nf {
            let p = &self.protos[self.frames[nf].proto as usize];
            if self.frames[nf].gen < 0 && !p.generator && !p.is_async {
                self.frames[nf].ret = dst;
                return;
            }
            // a coroutine's frame leaves its result in the slot of f
            // without a return: it moves when the caller goes on
            self.frames[nf - 1].mv_from = fpos;
            self.frames[nf - 1].mv_to = dst;
            return;
        }
        while self.stack.len() < want {
            self.stack.push(Val::Undef());
        }
        let v = self.stack[fpos as usize].clone();
        self.stack[dst as usize] = v;
    }

    /// A collection at a safe point of register code: the stack past the
    /// running frame's end holds only what returned frames left, so it goes
    /// first and keeps nothing alive.
    pub fn rgc(&mut self, end: usize) {
        if self.stack.len() > end {
            self.stack.truncate(end);
        }
        self.gc();
    }

    /// A comparison decided by the values' kinds alone: 1 true, 0 false, -1 when
    /// it needs rcompare. Strict equality always decides; loose equality when
    /// one side is null or undefined.
    #[inline(always)]
    fn fast_cmp(&self, code: int, a: &Val, b: &Val) -> int {
        let eq: int = if code == OP_SEQ || code == OP_SNE {
            let q = crate::value::seq_quick(a, b);
            if q != 2 {
                q
            } else {
                // (2: both are strings)
                if self.hsame(a.strh(), b.strh()) { 1 } else { 0 }
            }
        } else if code == OP_EQ || code == OP_NE {
            if a.is_nullish() || b.is_nullish() {
                if a.is_nullish() && b.is_nullish() {
                    1
                } else if a.is_big() || b.is_big() {
                    -1
                } else {
                    0
                }
            } else if a.is_str() && b.is_str() { let x = a.strh(); let y = b.strh();
                if self.hsame(x, y) { 1 } else { 0 }
            } else {
                -1
            }
        } else {
            -1
        };
        if eq < 0 {
            return -1;
        }
        if code == OP_SEQ || code == OP_EQ {
            eq
        } else {
            1 - eq
        }
    }

    /// A comparison of two registers: strict and null equality here, the
    /// rest by rcompare.
    #[inline(always)]
    /// R_CASES (regs.rs case_run): the pc the tests at rtab[at] send
    /// value x to.
    pub fn r_cases(&mut self, fi: usize, bp: int, x: int, at: usize) -> int {
        let n = self.rtab[at] as usize;
        let cap = self.rtab[at + 1];
        let first = at + CASES_HEAD as usize;
        let d = *self.rget(bp, x);
        let mut kd: int = -1;
        if cap > 0 {
            kd = case_key(&d);
            if kd >= 0 {
                // the cache: the test d matched last time, checked again
                // (so a stale entry is only a miss); the scope's consts
                // are the same ones while it is the same scope
                let dp = self.rtab[at + 2];
                let env = if dp >= 0 { self.env_of(fi, dp) } else { -1 };
                let keys = first + n * (CASES_W as usize) + 1;
                if env != self.rtab[at + 3] {
                    let mut m: usize = 0;
                    while m < cap as usize {
                        self.rtab[keys + m] = -1;
                        m += 1;
                    }
                    self.rtab[at + 3] = env;
                    self.rtab[at + 4] = 0;
                }
                let mask = cap - 1;
                let mut h = (kd ^ (kd >> 9)) & mask;
                let mut probes: int = 0;
                while probes < cap {
                    let kk = self.rtab[keys + h as usize];
                    if kk == -1 {
                        break;
                    }
                    if kk == kd {
                        let k = self.rtab[keys + cap as usize + h as usize] as usize;
                        let q = first + k * (CASES_W as usize);
                        if self.case_hit(fi, bp, q, &d) {
                            return self.rtab[q + 3];
                        }
                        break;
                    }
                    h = (h + 1) & mask;
                    probes += 1;
                }
            }
        }
        let dn = d.as_num();
        let mut depth: int = -1;
        let mut env: int = -1;
        let mut k: usize = 0;
        while k < n {
            let q = first + k * (CASES_W as usize);
            let kind = self.rtab[q];
            if kind == CK_INT {
                if let Some(x) = dn {
                    if x == (self.rtab[q + 1] as double) {
                        return self.cases_found(at, kd, k, q);
                    }
                }
                k += 1;
                continue;
            }
            let v = if kind == CK_ENV {
                let dp = self.rtab[q + 1];
                if dp != depth {
                    env = self.env_of(fi, dp);
                    depth = dp;
                }
                self.env_slot(env, self.rtab[q + 2])
            } else {
                *self.rget(bp, self.rtab[q + 1])
            };
            let sq = seq_quick(&d, &v);
            let hit = if sq == 2 { self.hsame(d.strh(), v.strh()) } else { sq == 1 };
            if hit {
                return self.cases_found(at, kd, k, q);
            }
            if self.rtab[q + 4] >= 0 {
                let tdz = if let Some(o) = v.as_obj() { o == self.tdz_obj } else { false };
                if tdz {
                    // its check throws, as it would have
                    if kind == CK_ENV {
                        self.rset((bp + self.rtab[q + 5]) as usize, v);
                    }
                    return self.rtab[q + 4];
                }
            }
            k += 1;
        }
        self.rtab[first + n * (CASES_W as usize)]
    }

    /// Test q (an R_CASES table's) matches d.
    fn case_hit(&self, fi: usize, bp: int, q: usize, d: &Val) -> bool {
        let kind = self.rtab[q];
        if kind == CK_INT {
            if let Some(x) = d.as_num() {
                return x == (self.rtab[q + 1] as double);
            }
            return false;
        }
        let v = if kind == CK_ENV { self.env_slot(self.env_of(fi, self.rtab[q + 1]), self.rtab[q + 2]) } else { *self.rget(bp, self.rtab[q + 1]) };
        let sq = seq_quick(d, &v);
        if sq == 2 { self.hsame(d.strh(), v.strh()) } else { sq == 1 }
    }

    /// Test k (at q) of the R_CASES table at matched the value of key kd:
    /// remembered while the cache is at most half full; its target.
    fn cases_found(&mut self, at: usize, kd: int, k: usize, q: usize) -> int {
        let cap = self.rtab[at + 1];
        if kd >= 0 && cap > 0 && self.rtab[at + 4] * 2 < cap {
            let n = self.rtab[at] as usize;
            let keys = at + CASES_HEAD as usize + n * (CASES_W as usize) + 1;
            let mask = cap - 1;
            let mut h = (kd ^ (kd >> 9)) & mask;
            while self.rtab[keys + h as usize] != -1 && self.rtab[keys + h as usize] != kd {
                h = (h + 1) & mask;
            }
            if self.rtab[keys + h as usize] == -1 {
                self.rtab[keys + h as usize] = kd;
                self.rtab[keys + cap as usize + h as usize] = k as int;
                self.rtab[at + 4] += 1;
            }
        }
        self.rtab[q + 3]
    }

    pub fn rcmp(&mut self, code: int, pi: usize, bp: int, x: int, y: int, fi: usize, pc: int) -> bool {
        let q = self.fast_cmp(code, self.rget(bp, x), self.rget(bp, y));
        if q >= 0 {
            return q == 1;
        }
        self.rcompare(code, pi, bp, x, y, fi, pc)
    }

    /// A comparison of two registers (OP_LT … OP_SNE).
    #[inline]
    pub fn rcompare(&mut self, code: int, _pi: usize, bp: int, x: int, y: int, fi: usize, pc: int) -> bool {
        let mut num = false;
        let mut r = false;
        let va_ = *self.rget(bp, x); let vb_ = *self.rget(bp, y);
        if va_.is_num() && vb_.is_num() { let a = va_.num(); let b = vb_.num();
            num = true;
            r = match code {
                OP_LT => a < b,
                OP_GT => a > b,
                OP_LE => a <= b,
                OP_GE => a >= b,
                OP_SEQ | OP_EQ => a == b,
                _ => a != b,
            };
        }
        if num {
            return r;
        }
        let strict = code == OP_SEQ || code == OP_SNE;
        if strict {
            let (oa, ob) = (is_obj(self.rget(bp, x)), is_obj(self.rget(bp, y)));
            if !oa || !ob {
                let same = !oa && !ob && self.strict_equals(self.rget(bp, x), self.rget(bp, y));
                return same == (code == OP_SEQ);
            }
        }
        let q = if strict || code == OP_EQ || code == OP_NE { quick_eq(self.rget(bp, x), self.rget(bp, y), strict) } else { -1 };
        if q >= 0 {
            return (q == 1) == (code == OP_SEQ || code == OP_EQ);
        }
        let a = self.rget(bp, x).clone();
        let b = self.rget(bp, y).clone();
        self.frames[fi].pc = pc + 1;
        self.compare(code, &a, &b)
    }
}


// ---- the VM core's unchecked access (Rust): the callers keep indices in
// range, debug builds check them. The other targets index as usual.

/// `v[i]`.
/// Property slot `i` of `o` (an inline cache's slot: in range).
#[ranger::target(rust)]
#[inline(always)]
pub fn slot_at(o: &JsObj, i: usize) -> Val {
    if i == 0 {
        o.inl0
    } else if i == 1 {
        o.inl1
    } else {
        crate::value::slots_at(&o.vals, i - 2)
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn slot_at(o: &JsObj, i: usize) -> Val {
    o.get_slot(i)
}

#[ranger::target(rust)]
#[inline(always)]
pub fn val_at(v: &Vec<Val>, i: usize) -> &Val {
    debug_assert!(i < v.len(), "value index past its vector");
    // SAFETY: the callers' invariants (rget, env_slot, inline caches)
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn val_at(v: &Vec<Val>, i: usize) -> &Val {
    &v[i]
}

/// `v[i] = x`.
#[ranger::target(rust)]
#[inline(always)]
pub fn val_put(v: &mut Vec<Val>, i: usize, x: Val) {
    debug_assert!(i < v.len(), "value index past its vector");
    // SAFETY: as val_at; Val is Copy, so the old value needs no drop
    unsafe {
        *v.get_unchecked_mut(i) = x;
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn val_put(v: &mut Vec<Val>, i: usize, x: Val) {
    v[i] = x;
}

/// `v[i]` of the register code.
#[ranger::target(rust)]
#[inline(always)]
pub fn op_at(v: &Vec<Op>, i: usize) -> Op {
    debug_assert!(i < v.len(), "pc past the register code");
    // SAFETY: pc stays inside the running function's translated code
    unsafe { *v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn op_at(v: &Vec<Op>, i: usize) -> Op {
    v[i]
}

/// Where a function's register code starts (rrun's `cp`): Rust and C++ keep
/// the address, so an op is one indexed load without rcode's pointer or the
/// function's base; the other targets keep the base.
#[ranger::target(rust)]
#[derive(Clone, Copy)]
pub struct CodeP {
    pub p: *const Op,
}

/// (C++: the address in a double's bits, as Val keeps its; a field of it
/// that is a number keeps CodeP a plain value)
#[ranger::target(cpp)]
#[derive(Clone, Copy)]
pub struct CodeP {
    pub p: double,
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
#[derive(Clone, Copy)]
pub struct CodeP {
    pub p: int,
}

/// The code of the function whose base is `rb`. rrun takes it again after
/// anything that may translate a function (a call, compiled code), since
/// that can move rcode.
#[ranger::target(rust)]
#[inline(always)]
pub fn code_at(v: &Vec<Op>, rb: int) -> CodeP {
    debug_assert!((rb as usize) <= v.len(), "code base past the register code");
    // SAFETY: rb is a translated function's base in v
    CodeP { p: unsafe { v.as_ptr().add(rb as usize) } }
}

#[ranger::target(cpp)]
#[inline(always)]
pub fn code_at(v: &Vec<Op>, rb: int) -> CodeP {
    let p: double = ranger::native!(
        rust: 0.0,
        cpp: "r_code_at({v}, {rb})",
        cpp_polyfill: r#"#include <cstdint>
#include <cstring>
template <class V> inline double r_code_at(const V& v, int rb) { uint64_t b = (uint64_t)(uintptr_t)(v.data() + rb); double d; std::memcpy(&d, &b, 8); return d; }
template <class V> inline typename V::value_type r_code_op(const V&, double p, int pc) { uint64_t b; std::memcpy(&b, &p, 8); return ((const typename V::value_type*)(uintptr_t)b)[pc]; }
"#
    );
    CodeP { p: p }
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn code_at(_v: &Vec<Op>, rb: int) -> CodeP {
    CodeP { p: rb }
}

/// Op `pc` of the function at `cp`.
#[ranger::target(rust)]
#[inline(always)]
pub fn code_op(_v: &Vec<Op>, cp: CodeP, pc: int) -> Op {
    debug_assert!(_v.as_ptr() <= cp.p && (cp.p as usize) + (pc as usize) * 16 < (_v.as_ptr() as usize) + _v.len() * 16, "stale code pointer");
    // SAFETY: pc stays inside the function's translated code, and cp was
    // taken (code_at) after the last thing that could move rcode
    unsafe { *cp.p.add(pc as usize) }
}

#[ranger::target(cpp)]
#[inline(always)]
pub fn code_op(v: &Vec<Op>, cp: CodeP, pc: int) -> Op {
    let p = cp.p;
    let r: Op = ranger::native!(rust: v[pc as usize], cpp: "r_code_op({v}, {p}, {pc})");
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn code_op(v: &Vec<Op>, cp: CodeP, pc: int) -> Op {
    v[(cp.p + pc) as usize]
}

/// `v[i]` of the frames.
#[ranger::target(rust)]
#[inline(always)]
pub fn frame_at(v: &Vec<Frame>, i: usize) -> &Frame {
    debug_assert!(i < v.len(), "frame index past frames");
    // SAFETY: rrun's fi is frames.len() - 1, refreshed whenever a frame
    // comes or goes
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn frame_at(v: &Vec<Frame>, i: usize) -> &Frame {
    &v[i]
}

/// `v[i]` of the frames, to write.
#[ranger::target(rust)]
#[inline(always)]
pub fn frame_mut(v: &mut Vec<Frame>, i: usize) -> &mut Frame {
    debug_assert!(i < v.len(), "frame index past frames");
    // SAFETY: as frame_at
    unsafe { v.get_unchecked_mut(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn frame_mut(v: &mut Vec<Frame>, i: usize) -> &mut Frame {
    &mut v[i]
}

/// `v[i]` of the functions.
#[ranger::target(rust)]
#[inline(always)]
pub fn proto_at(v: &Vec<Proto>, i: usize) -> &Proto {
    debug_assert!(i < v.len(), "function index past protos");
    // SAFETY: a frame's proto and a function object's func name compiled
    // functions, which are never removed
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn proto_at(v: &Vec<Proto>, i: usize) -> &Proto {
    &v[i]
}

/// `v[i]` of the shapes.
#[ranger::target(rust)]
#[inline(always)]
pub fn shape_at(v: &Vec<Shape>, i: usize) -> &Shape {
    debug_assert!(i < v.len(), "shape id past shapes");
    // SAFETY: an object's shape and a shape's kref name live shapes
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn shape_at(v: &Vec<Shape>, i: usize) -> &Shape {
    &v[i]
}

/// `v[i]` of an int vector (a shape's keys or attributes).
#[ranger::target(rust)]
#[inline(always)]
pub fn int_at(v: &Vec<int>, i: usize) -> &int {
    debug_assert!(i < v.len(), "index past an int vector");
    // SAFETY: callers check i against the shape's key count, which the
    // holder's keys and attrs cover
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn int_at(v: &Vec<int>, i: usize) -> &int {
    &v[i]
}

/// `v[i]` of a cache table (pic, rpic, mcache).
#[ranger::target(rust)]
#[inline(always)]
pub fn i32_at(v: &Vec<i32>, i: usize) -> i32 {
    debug_assert!(i < v.len(), "index past a cache table");
    // SAFETY: a site names whole entries only: pic_learn and mc_learn
    // push every int of an entry before the site (rpic, the op's c) gets
    // its index, and the tables never shrink while register code lives
    unsafe { *v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn i32_at(v: &Vec<i32>, i: usize) -> i32 {
    v[i]
}

/// `v[i]` of the objects.
#[ranger::target(rust)]
#[inline(always)]
pub fn obj_at(v: &Vec<JsObj>, i: usize) -> &JsObj {
    debug_assert!(i < v.len(), "object id past objs");
    // SAFETY: ids in live values name allocated slots
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn obj_at(v: &Vec<JsObj>, i: usize) -> &JsObj {
    &v[i]
}

/// `v[i]` of the objects, to write.
#[ranger::target(rust)]
#[inline(always)]
pub fn obj_mut(v: &mut Vec<JsObj>, i: usize) -> &mut JsObj {
    debug_assert!(i < v.len(), "object id past objs");
    // SAFETY: as obj_at
    unsafe { v.get_unchecked_mut(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn obj_mut(v: &mut Vec<JsObj>, i: usize) -> &mut JsObj {
    &mut v[i]
}

/// `v[i]` of the Colds.
#[ranger::target(rust)]
#[inline(always)]
pub fn cold_at(v: &Vec<Cold>, i: usize) -> &Cold {
    debug_assert!(i < v.len(), "cold past colds");
    // SAFETY: an object's cold index names an allocated Cold (0: the empty one)
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn cold_at(v: &Vec<Cold>, i: usize) -> &Cold {
    &v[i]
}

/// `v[i]` of the Colds, to write.
#[ranger::target(rust)]
#[inline(always)]
pub fn cold_mut(v: &mut Vec<Cold>, i: usize) -> &mut Cold {
    debug_assert!(i < v.len(), "cold past colds");
    // SAFETY: as cold_at
    unsafe { v.get_unchecked_mut(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn cold_mut(v: &mut Vec<Cold>, i: usize) -> &mut Cold {
    &mut v[i]
}

/// `v[i]` of the element vectors.
#[ranger::target(rust)]
#[inline(always)]
pub fn evec_at(v: &Vec<Elems>, i: usize) -> &Elems {
    debug_assert!(i < v.len(), "element vector past evecs");
    // SAFETY: an object's elems index names a live element vector
    unsafe { v.get_unchecked(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn evec_at(v: &Vec<Elems>, i: usize) -> &Elems {
    &v[i]
}

/// `v[i]` of the element vectors, to write.
#[ranger::target(rust)]
#[inline(always)]
pub fn evec_mut(v: &mut Vec<Elems>, i: usize) -> &mut Elems {
    debug_assert!(i < v.len(), "element vector past evecs");
    // SAFETY: as evec_at
    unsafe { v.get_unchecked_mut(i) }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn evec_mut(v: &mut Vec<Elems>, i: usize) -> &mut Elems {
    &mut v[i]
}

/// Whether a value vector has no room left (Rust: grow_vals sizes it).
#[ranger::target(rust)]
#[inline(always)]
pub fn vals_full(v: &crate::value::Slots) -> bool {
    v.v.len() == v.v.capacity()
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn vals_full(_v: &crate::value::Slots) -> bool {
    false
}

/// rrun met an op translate() does not write: never in Rust (debug builds
/// stop); the other targets throw after it.
#[ranger::target(rust)]
#[inline(always)]
pub fn unknown_op() {
    debug_assert!(false, "register code: unknown instruction");
    // SAFETY: translate() writes only the ops rrun matches
    unsafe { std::hint::unreachable_unchecked() }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn unknown_op() {}

/// Runs the function's compiled code from pc (wjit.rs); the pc to go on at,
/// or -1 - pc when its budget ran out. Only Rust compiles; elsewhere the
/// interpreter goes on at pc.
#[ranger::target(rust)]
pub fn jit_enter(vm: &mut Vm, pi: usize, bp: int, pc: int, budget: int, head: bool) -> int {
    crate::wjit::enter(vm, pi, bp, pc, budget as i32, head)
}

/// Whether function pi has compiled code (wjit.rs jit_fn), or is waiting
/// for its batch to be compiled.
#[ranger::target(rust)]
pub fn jit_compiled(vm: &Vm, pi: usize) -> bool {
    pi < vm.jit_fn.len() && (vm.jit_fn[pi] >= 0 || vm.jit_fn[pi] == crate::wjit::PENDING)
}

/// C++ (njit.rs): every call goes to njit, which counts calls itself
#[ranger::target(cpp, es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn jit_compiled(_vm: &Vm, _pi: usize) -> bool {
    true
}

/// Whether a call enters the callee's compiled code at its start (njit.rs:
/// a function without a loop is compiled too).
#[ranger::target(cpp)]
pub fn jit_at_call() -> bool {
    true
}

/// wjit.rs (WebAssembly): a callee's compiled code is entered at its
/// start too, so a function the interpreter calls (from a native's
/// callback, a constructor, a function without a loop) runs compiled once
/// hot. Native Rust has no JIT.
#[ranger::target(rust)]
pub fn jit_at_call() -> bool {
    cfg!(all(target_arch = "wasm32", feature = "wjit"))
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn jit_at_call() -> bool {
    false
}

/// Whether a frame the interpreter starts (a getter, a proxy trap, a
/// callback of a native, a call from compiled code) enters its compiled
/// code too: wjit.rs only.
#[ranger::target(rust)]
pub fn jit_at_start() -> bool {
    cfg!(all(target_arch = "wasm32", feature = "wjit"))
}

#[ranger::target(cpp, es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn jit_at_start() -> bool {
    false
}

/// C++: the native JIT (njit.rs)
#[ranger::target(cpp)]
pub fn jit_enter(vm: &mut Vm, pi: usize, bp: int, pc: int, budget: int, _head: bool) -> int {
    crate::njit::enter(vm, pi, bp, pc, budget)
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn jit_enter(_vm: &mut Vm, _pi: usize, _bp: int, pc: int, _budget: int, _head: bool) -> int {
    pc
}

/// Vm::note_nonnum's mark, kept by the JIT (wjit.rs note_nonnum, which
/// also sends code that speculated on the site back). Only Rust compiles.
#[ranger::target(rust)]
pub fn jit_note_nonnum(vm: &mut Vm, pi: usize, ri: int) {
    crate::wjit::note_nonnum(vm, pi, ri as usize);
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn jit_note_nonnum(_vm: &mut Vm, _pi: usize, _ri: int) {}

/// The machine has run to its end (no frames left): functions compiled
/// and waiting for their batch go to the host now (wjit.rs). Only Rust
/// compiles.
#[ranger::target(rust)]
pub fn jit_flush(vm: &mut Vm) {
    crate::wjit::flush_pending(vm);
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn jit_flush(_vm: &mut Vm) {}

/// A loop head whose compiled code went back to the interpreter before a
/// back edge this often (4 per such entry, 1 back per good one) is no
/// longer entered.
pub const JIT_MISS_MAX: int = 1024;

/// `a` (in int32 range, checked by the caller) truncated toward zero.
#[ranger::target(rust)]
#[inline(always)]
pub fn trunc_i32(a: double) -> int {
    debug_assert!(a >= -2147483648.0 && a <= 2147483647.0);
    // SAFETY: the caller checks that a is in int32 range (NaN fails it)
    unsafe { a.to_int_unchecked::<i32>() as int }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn trunc_i32(a: double) -> int {
    a as int
}

/// A number that is a whole index below 2^31 as an int, else -1.
#[ranger::target(rust)]
#[inline(always)]
pub fn index_int(n: double) -> int {
    if n >= 0.0 && n < 2147483648.0 {
        // SAFETY: n is inside i32 range (checked above; NaN fails it)
        let i = unsafe { n.to_int_unchecked::<i32>() };
        if (i as double) == n {
            return i as int;
        }
    }
    -1
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn index_int(n: double) -> int {
    if n >= 0.0 && n < 2147483648.0 {
        let i = n as int;
        if (i as double) == n {
            return i;
        }
    }
    -1
}

/// A bit operation on two numbers: below 2^53 in magnitude ToInt32 is the
/// truncation's low 32 bits, so both become int32s at once (uint32s too,
/// `>>> 0` results); otherwise bit_num.
#[ranger::target(rust)]
#[inline(always)]
pub fn bit_fast(code: int, a: double, b: double) -> double {
    if a.abs() < 9007199254740992.0 && b.abs() < 9007199254740992.0 {
        // SAFETY: both are finite and inside i64 range (checked above)
        let p = unsafe { a.to_int_unchecked::<i64>() } as i32;
        let q = unsafe { b.to_int_unchecked::<i64>() } as i32;
        return match code {
            OP_BAND => (p & q) as double,
            OP_BOR => (p | q) as double,
            OP_BXOR => (p ^ q) as double,
            OP_SHL => p.wrapping_shl(q as u32) as double,
            OP_SHR => p.wrapping_shr(q as u32) as double,
            // >>>: the int32's bits as a uint32
            _ => (p as u32).wrapping_shr(q as u32) as double,
        };
    }
    bit_num(code, a, b)
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
#[inline(always)]
pub fn bit_fast(code: int, a: double, b: double) -> double {
    if a >= -2147483648.0 && a <= 2147483647.0 && b >= -2147483648.0 && b <= 2147483647.0 {
        let p = a as int;
        let q = b as int;
        return match code {
            OP_BAND => (p & q) as double,
            OP_BOR => (p | q) as double,
            OP_BXOR => (p ^ q) as double,
            OP_SHL => wrap32(p << (q & 31)) as double,
            OP_SHR => (p >> (q & 31)) as double,
            _ => ushr32(p, q & 31),
        };
    }
    bit_num(code, a, b)
}

/// A bit operation on two numbers outside rrun's int32 fast path (`>>>`,
/// uint32s): below 2^53 ToInt32 truncates and keeps the low 32 bits.
#[inline(never)]
pub fn bit_num(code: int, a: double, b: double) -> double {
    if !(a > -9007199254740992.0 && a < 9007199254740992.0 && b > -9007199254740992.0 && b < 9007199254740992.0) {
        return arith_num(code, a, b);
    }
    let (p, q) = (wrap32(a as int), wrap32(b as int));
    match code {
        OP_BAND => (p & q) as double,
        OP_BOR => (p | q) as double,
        OP_BXOR => (p ^ q) as double,
        OP_SHL => wrap32(p << (q & 31)) as double,
        OP_SHR => (p >> (q & 31)) as double,
        _ => ushr32(p, q & 31),
    }
}

/// `>>>`: an int32's bits as a uint32, shifted right by s (0..31). Where a
/// target's int is 32 bits (C++, Java, ...), `p & 4294967295` kept the sign
/// and `>>` shifted it in: 0xF0000000 >>> 0 came out -268435456, which broke
/// the protobuf decoder of Google Maps (a field number read as a varint).
/// Shifted once by one with the sign bit dropped, the rest is in int32 range.
pub fn ushr32(p: int, s: int) -> double {
    if s == 0 {
        if p < 0 {
            return (p as double) + 4294967296.0;
        }
        return p as double;
    }
    (((p >> 1) & 2147483647) >> (s - 1)) as double
}

/// An R_CASES cache key of a value (one per object, string handle, whole
/// number, boolean, null and undefined), -1 for the others.
pub fn case_key(v: &Val) -> int {
    if let Some(o) = v.as_obj() {
        return o * 8 + 1;
    }
    if let Some(h) = v.as_str() {
        return h * 8 + 2;
    }
    if let Some(x) = v.as_num() {
        if x > -1000000000.0 && x < 1000000000.0 && x == ((x as int) as double) {
            return ((x as int) + 1000000000) * 8 + 3;
        }
        return -1;
    }
    if v.is_bool() {
        return if v.boolv() { 4 } else { 12 };
    }
    if v.is_null() {
        return 5;
    }
    if v.is_undef() {
        return 6;
    }
    -1
}

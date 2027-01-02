// SPDX-License-Identifier: AGPL-3.0-or-later
// WebAssembly in CEr: the binary decoder, the compiler of a function body
// to the interpreter's code, the interpreter, and the natives the
// prelude's `WebAssembly` namespace calls. Rust and C++ only (lib.rs).
//
// A value is a double holding its 64 bits (wasm_num.rs): an i32 or f32
// zero-extended, an i64 or f64 as it is, a reference as its index + 1 (0
// null). So one stack of doubles holds every type, and the C++ build,
// whose Ranger `int` is 32 bits, moves i64 values as they are.
//
// The code is a register machine over a frame: slot 0.. are the locals
// (the params first), above them the operand stack, whose height at every
// instruction is known when compiling. An instruction names its slots,
// so `local.get` writes no code (its slot is used where the value is
// read), and a result is written straight into the local a following
// `local.set` names. Branches are jumps; values a branch carries are moved
// to its label's slots first. Functions are compiled on their first call.
//
// A function's code starts with a header: params, locals (params
// included), frame size (slots), results; its body follows.

use ranger::prelude::*;

use crate::typed::*;
use crate::value::*;
use crate::vm::*;
use crate::wasm::*;
use crate::wasm_num::*;

// ---------------------------------------------------------------- code

const X_UNREACH: int = 0;
const X_MOV: int = 1;
const X_CONST: int = 2;
const X_JMP: int = 3;
const X_JZ: int = 4;
const X_JNZ: int = 5;
const X_BRTAB: int = 6;
const X_CALL: int = 7;
const X_CALLX: int = 8;
const X_CALLIND: int = 9;
const X_RET: int = 10;
const X_SELECT: int = 11;
const X_GGET: int = 12;
const X_GSET: int = 13;
const X_LOOP: int = 14;
const X_LD32: int = 20;
const X_LD64: int = 21;
const X_LD8U: int = 22;
const X_LD16U: int = 23;
const X_LD8S32: int = 24;
const X_LD16S32: int = 25;
const X_LD8S64: int = 26;
const X_LD16S64: int = 27;
const X_LD32S64: int = 28;
const X_ST8: int = 30;
const X_ST16: int = 31;
const X_ST32: int = 32;
const X_ST64: int = 33;
const X_MSIZE: int = 40;
const X_MGROW: int = 41;
const X_MFILL: int = 42;
const X_MCOPY: int = 43;
const X_MINIT: int = 44;
const X_DDROP: int = 45;
const X_TGET: int = 50;
const X_TSET: int = 51;
const X_TSIZE: int = 52;
const X_TGROW: int = 53;
const X_TFILL: int = 54;
const X_TCOPY: int = 55;
const X_TINIT: int = 56;
const X_EDROP: int = 57;
const X_ISNULL: int = 58;
const X_REFFUNC: int = 59;
/// numeric instructions: 256 + the wasm opcode; 0xFC 0..7 (trunc_sat): 600 +
const X_NUM: int = 256;
const X_SAT: int = 600;

const T_I32: int = 0x7F;
const T_I64: int = 0x7E;
const T_F32: int = 0x7D;
const T_F64: int = 0x7C;
const T_V128: int = 0x7B;
const T_FUNCREF: int = 0x70;
const T_EXTERNREF: int = 0x6F;

const PAGE: int = 65536;
/// the most pages a memory may have here (the ArrayBuffer limit, 1e9 bytes)
const MAX_PAGES: int = 15258;
/// call frames before "Maximum call stack size exceeded"
const MAX_FRAMES: int = 30000;
/// value slots before the same
const MAX_SLOTS: int = 8000000;

// ---------------------------------------------------------------- helpers

/// `v`'s contents, `v` left empty: moved where the target can.
#[ranger::target(rust)]
fn take_i(v: &mut Vec<int>) -> Vec<int> {
    std::mem::take(v)
}
#[ranger::target(cpp)]
fn take_i(v: &mut Vec<int>) -> Vec<int> {
    let out: Vec<int> = ranger::native!(rust: Vec::new(), cpp: "wx_take({v})");
    out
}
#[ranger::target(rust)]
fn take_d(v: &mut Vec<double>) -> Vec<double> {
    std::mem::take(v)
}
#[ranger::target(cpp)]
fn take_d(v: &mut Vec<double>) -> Vec<double> {
    let out: Vec<double> = ranger::native!(rust: Vec::new(), cpp: "wx_take({v})");
    out
}
#[ranger::target(rust)]
fn take_b(v: &mut Vec<u8>) -> Vec<u8> {
    std::mem::take(v)
}
#[ranger::target(cpp)]
fn take_b(v: &mut Vec<u8>) -> Vec<u8> {
    let out: Vec<u8> = ranger::native!(rust: Vec::new(), cpp: "wx_take({v})");
    out
}

/// `v` made `n` long (new slots zero)
#[ranger::target(rust)]
fn resize_d(v: &mut Vec<double>, n: int) -> bool {
    v.resize(n as usize, 0.0);
    true
}
#[ranger::target(cpp)]
fn resize_d(v: &mut Vec<double>, n: int) -> bool {
    let r: bool = ranger::native!(rust: true, cpp: "({v}.resize((size_t){n}, 0.0), true)");
    r
}
#[ranger::target(rust)]
fn resize_b(v: &mut Vec<u8>, n: int) -> bool {
    v.resize(n as usize, 0);
    true
}
#[ranger::target(cpp)]
fn resize_b(v: &mut Vec<u8>, n: int) -> bool {
    let r: bool = ranger::native!(rust: true, cpp: "({v}.resize((size_t){n}, 0), true)");
    r
}

/// The C++ runtime of this file (memory reads and writes, LEB128).
#[ranger::target(cpp)]
pub fn wxm_rt() -> int {
    let r: int = ranger::native!(
        rust: 0,
        cpp: "0",
        cpp_polyfill: r#"#include <cstdint>
#include <cstring>
#include <vector>
#include <string>
template <class T> static std::vector<T> wx_take(std::vector<T>& v) { std::vector<T> out; out.swap(v); return out; }
static inline uint64_t wxb(double d) { uint64_t b; std::memcpy(&b, &d, 8); return b; }
static inline double wxd(uint64_t b) { double d; std::memcpy(&d, &b, 8); return d; }
static inline int wx_ea(double a, int off, int size, int len) { uint64_t e = (uint64_t)(uint32_t)wxb(a) + (uint64_t)(uint32_t)off; return e + (uint64_t)size > (uint64_t)(uint32_t)len ? -1 : (int)e; }
static inline double wx_ld32(const std::vector<uint8_t>& m, int e) { uint32_t v; std::memcpy(&v, m.data() + e, 4); return wxd((uint64_t)v); }
static inline double wx_ld64(const std::vector<uint8_t>& m, int e) { double v; std::memcpy(&v, m.data() + e, 8); return v; }
static inline double wx_ld8u(const std::vector<uint8_t>& m, int e) { return wxd((uint64_t)m[e]); }
static inline double wx_ld16u(const std::vector<uint8_t>& m, int e) { uint16_t v; std::memcpy(&v, m.data() + e, 2); return wxd((uint64_t)v); }
static inline double wx_ld8s32(const std::vector<uint8_t>& m, int e) { return wxd((uint64_t)(uint32_t)(int32_t)(int8_t)m[e]); }
static inline double wx_ld16s32(const std::vector<uint8_t>& m, int e) { int16_t v; std::memcpy(&v, m.data() + e, 2); return wxd((uint64_t)(uint32_t)(int32_t)v); }
static inline double wx_ld8s64(const std::vector<uint8_t>& m, int e) { return wxd((uint64_t)(int64_t)(int8_t)m[e]); }
static inline double wx_ld16s64(const std::vector<uint8_t>& m, int e) { int16_t v; std::memcpy(&v, m.data() + e, 2); return wxd((uint64_t)(int64_t)v); }
static inline double wx_ld32s64(const std::vector<uint8_t>& m, int e) { int32_t v; std::memcpy(&v, m.data() + e, 4); return wxd((uint64_t)(int64_t)v); }
static inline bool wx_st8(std::vector<uint8_t>& m, int e, double v) { m[e] = (uint8_t)wxb(v); return true; }
static inline bool wx_st16(std::vector<uint8_t>& m, int e, double v) { uint16_t x = (uint16_t)wxb(v); std::memcpy(m.data() + e, &x, 2); return true; }
static inline bool wx_st32(std::vector<uint8_t>& m, int e, double v) { uint32_t x = (uint32_t)wxb(v); std::memcpy(m.data() + e, &x, 4); return true; }
static inline bool wx_st64(std::vector<uint8_t>& m, int e, double v) { std::memcpy(m.data() + e, &v, 8); return true; }
static inline bool wx_nz(double v) { return wxb(v) != 0; }
static inline int wx_i(double v) { return (int)(uint32_t)wxb(v); }
static inline double wx_of(int i) { return wxd((uint64_t)(uint32_t)i); }
static inline int wx_u32lt(int a, int b) { return (uint32_t)a < (uint32_t)b ? 1 : 0; }
static inline bool wx_fill(std::vector<uint8_t>& m, int d, int v, int n) { std::memset(m.data() + d, v, (size_t)(uint32_t)n); return true; }
static inline bool wx_copy(std::vector<uint8_t>& m, int d, int s, int n) { std::memmove(m.data() + d, m.data() + s, (size_t)(uint32_t)n); return true; }
static inline bool wx_copy_in(std::vector<uint8_t>& m, int d, const std::vector<uint8_t>& src, int s, int n) { std::memcpy(m.data() + d, src.data() + s, (size_t)(uint32_t)n); return true; }
static inline int wx_range(int d, int n, int len) { uint64_t e = (uint64_t)(uint32_t)d + (uint64_t)(uint32_t)n; return e > (uint64_t)(uint32_t)len ? 0 : 1; }
static inline double wx_sleb64(const std::vector<uint8_t>& b, int p) { uint64_t r = 0; unsigned sh = 0; uint8_t c; do { c = b[p++]; if (sh < 64) { r |= (uint64_t)(c & 0x7f) << sh; } sh += 7; } while (c & 0x80); if (sh < 64 && (c & 0x40)) { r |= ~(uint64_t)0 << sh; } return wxd(r); }
static inline double wx_raw32(const std::vector<uint8_t>& b, int p) { uint32_t v; std::memcpy(&v, b.data() + p, 4); return wxd((uint64_t)v); }
static inline double wx_raw64(const std::vector<uint8_t>& b, int p) { double v; std::memcpy(&v, b.data() + p, 8); return v; }
static inline int wx_wrap(double d) { return (int)(uint32_t)(uint64_t)(int64_t)d; }
static inline double wx_num_i32(double b) { return (double)(int32_t)(uint32_t)wxb(b); }
static inline double wx_num_f32(double b) { uint32_t u = (uint32_t)wxb(b); float f; std::memcpy(&f, &u, 4); return (double)f; }
static inline double wx_f32_of(double x) { float f = (float)x; uint32_t u; std::memcpy(&u, &f, 4); return wxd((uint64_t)u); }
static inline std::string wx_i64_text(double b) { return std::to_string((long long)(int64_t)wxb(b)); }
static inline double wx_i64_parse(const std::string& s) { return wxd((uint64_t)std::stoll(s)); }
static inline double wx_i32_bits(int i) { return wxd((uint64_t)(uint32_t)i); }
static inline double wx_zero() { return wxd(0); }
static inline int wx_trunc_bad(int op, double a) {
  double x = a;
  if (op == 0xa8 || op == 0xa9 || op == 0xae || op == 0xaf) { uint32_t u = (uint32_t)wxb(a); float f; std::memcpy(&f, &u, 4); x = (double)f; }
  if (x != x) { return 1; }
  double t = x < 0 ? -std::floor(-x) : std::floor(x);
  bool ok;
  if (op == 0xa8 || op == 0xaa) { ok = t >= -2147483648.0 && t <= 2147483647.0; }
  else if (op == 0xa9 || op == 0xab) { ok = t >= 0.0 && t <= 4294967295.0; }
  else if (op == 0xae || op == 0xb0) { ok = t >= -9223372036854775808.0 && t < 9223372036854775808.0; }
  else { ok = t >= 0.0 && t < 18446744073709551616.0; }
  return ok ? 0 : 2;
}
static inline int wx_div_bad(int op, double a, double b) {
  uint64_t y = wxb(b);
  if (y == 0) { return 1; }
  if (op == 0x6d && (uint32_t)wxb(a) == 0x80000000u && (uint32_t)y == 0xffffffffu) { return 2; }
  if (op == 0x7f && wxb(a) == 0x8000000000000000ull && y == 0xffffffffffffffffull) { return 2; }
  return 0;
}
"#
    );
    r
}

/// The effective address of an access of `size` bytes at slot value `a`
/// + `off`, -1 out of bounds of `len` bytes.
#[ranger::target(rust)]
#[inline(always)]
fn ea(a: double, off: int, size: int, len: int) -> int {
    let e = (a.to_bits() as u32 as i64) + (off as u32 as i64);
    if e + size > len {
        -1
    } else {
        e
    }
}
#[ranger::target(cpp)]
#[inline(always)]
fn ea(a: double, off: int, size: int, len: int) -> int {
    let r: int = ranger::native!(rust: 0, cpp: "wx_ea({a}, {off}, {size}, {len})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
fn ldn(m: &Vec<u8>, e: int, n: usize) -> u64 {
    let mut v: u64 = 0;
    let mut i = 0;
    while i < n {
        v |= (m[e as usize + i] as u64) << (8 * i);
        i += 1;
    }
    v
}
#[ranger::target(rust)]
#[inline(always)]
fn stn(m: &mut Vec<u8>, e: int, n: usize, v: u64) {
    let mut i = 0;
    while i < n {
        m[e as usize + i] = (v >> (8 * i)) as u8;
        i += 1;
    }
}

#[ranger::target(rust)]
#[inline(always)]
fn ld32(m: &Vec<u8>, e: int) -> double {
    let a = e as usize;
    f64::from_bits(u32::from_le_bytes([m[a], m[a + 1], m[a + 2], m[a + 3]]) as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
fn ld32(m: &Vec<u8>, e: int) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_ld32({m}, {e})");
    r
}
#[ranger::target(rust)]
#[inline(always)]
fn ld64(m: &Vec<u8>, e: int) -> double {
    let a = e as usize;
    f64::from_bits(u64::from_le_bytes([m[a], m[a + 1], m[a + 2], m[a + 3], m[a + 4], m[a + 5], m[a + 6], m[a + 7]]))
}
#[ranger::target(cpp)]
#[inline(always)]
fn ld64(m: &Vec<u8>, e: int) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_ld64({m}, {e})");
    r
}
#[ranger::target(rust)]
#[inline(always)]
fn ld_small(m: &Vec<u8>, e: int, kind: int) -> double {
    let v = match kind {
        X_LD8U => ldn(m, e, 1),
        X_LD16U => ldn(m, e, 2),
        X_LD8S32 => ldn(m, e, 1) as u8 as i8 as i32 as u32 as u64,
        X_LD16S32 => ldn(m, e, 2) as u16 as i16 as i32 as u32 as u64,
        X_LD8S64 => ldn(m, e, 1) as u8 as i8 as i64 as u64,
        X_LD16S64 => ldn(m, e, 2) as u16 as i16 as i64 as u64,
        _ => ldn(m, e, 4) as u32 as i32 as i64 as u64,
    };
    f64::from_bits(v)
}
#[ranger::target(cpp)]
#[inline(always)]
fn ld_small(m: &Vec<u8>, e: int, kind: int) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "({kind} == 22 ? wx_ld8u({m}, {e}) : {kind} == 23 ? wx_ld16u({m}, {e}) : {kind} == 24 ? wx_ld8s32({m}, {e}) : {kind} == 25 ? wx_ld16s32({m}, {e}) : {kind} == 26 ? wx_ld8s64({m}, {e}) : {kind} == 27 ? wx_ld16s64({m}, {e}) : wx_ld32s64({m}, {e}))");
    r
}
#[ranger::target(rust)]
#[inline(always)]
fn stm(m: &mut Vec<u8>, e: int, v: double, n: int) -> bool {
    stn(m, e, n as usize, v.to_bits());
    true
}
#[ranger::target(cpp)]
#[inline(always)]
fn stm(m: &mut Vec<u8>, e: int, v: double, n: int) -> bool {
    let r: bool = ranger::native!(rust: true, cpp: "({n} == 4 ? wx_st32({m}, {e}, {v}) : {n} == 8 ? wx_st64({m}, {e}, {v}) : {n} == 1 ? wx_st8({m}, {e}, {v}) : wx_st16({m}, {e}, {v}))");
    r
}

/// A value's bits are not all zero (an i32 / i64 true, a reference not null).
#[ranger::target(rust)]
#[inline(always)]
fn nz(v: double) -> bool {
    v.to_bits() != 0
}
#[ranger::target(cpp)]
#[inline(always)]
fn nz(v: double) -> bool {
    let r: bool = ranger::native!(rust: false, cpp: "wx_nz({v})");
    r
}
/// An i32 slot value as an int (its 32 bits: wrapped to a signed 32-bit int)
#[ranger::target(rust)]
#[inline(always)]
fn iv(v: double) -> int {
    v.to_bits() as u32 as i32 as i64
}
#[ranger::target(cpp)]
#[inline(always)]
fn iv(v: double) -> int {
    let r: int = ranger::native!(rust: 0, cpp: "wx_i({v})");
    r
}
/// An int (32 bits) as an i32 slot value
#[ranger::target(rust)]
#[inline(always)]
fn of_i(i: int) -> double {
    f64::from_bits(i as u32 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
fn of_i(i: int) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_of({i})");
    r
}
/// The zero slot value (bits all zero)
fn zero() -> double {
    of_i(0)
}
/// i32 unsigned a < b
#[ranger::target(rust)]
fn u32lt(a: int, b: int) -> bool {
    (a as u32) < (b as u32)
}
#[ranger::target(cpp)]
fn u32lt(a: int, b: int) -> bool {
    let r: int = ranger::native!(rust: 0, cpp: "wx_u32lt({a}, {b})");
    r == 1
}
/// `d` + `n` (both unsigned 32-bit) is within `len`
#[ranger::target(rust)]
fn in_range(d: int, n: int, len: int) -> bool {
    (d as u32 as i64) + (n as u32 as i64) <= len
}
#[ranger::target(cpp)]
fn in_range(d: int, n: int, len: int) -> bool {
    let r: int = ranger::native!(rust: 0, cpp: "wx_range({d}, {n}, {len})");
    r == 1
}
#[ranger::target(rust)]
fn mfill(m: &mut Vec<u8>, d: int, v: int, n: int) -> bool {
    let a = d as u32 as usize;
    let b = a + n as u32 as usize;
    m[a..b].fill(v as u8);
    true
}
#[ranger::target(cpp)]
fn mfill(m: &mut Vec<u8>, d: int, v: int, n: int) -> bool {
    let r: bool = ranger::native!(rust: true, cpp: "wx_fill({m}, {d}, {v}, {n})");
    r
}
#[ranger::target(rust)]
fn mcopy(m: &mut Vec<u8>, d: int, s: int, n: int) -> bool {
    let a = s as u32 as usize;
    m.copy_within(a..a + n as u32 as usize, d as u32 as usize);
    true
}
#[ranger::target(cpp)]
fn mcopy(m: &mut Vec<u8>, d: int, s: int, n: int) -> bool {
    let r: bool = ranger::native!(rust: true, cpp: "wx_copy({m}, {d}, {s}, {n})");
    r
}
#[ranger::target(rust)]
fn mcopy_in(m: &mut Vec<u8>, d: int, src: &Vec<u8>, s: int, n: int) -> bool {
    let a = d as u32 as usize;
    let b = s as u32 as usize;
    let k = n as u32 as usize;
    m[a..a + k].copy_from_slice(&src[b..b + k]);
    true
}
#[ranger::target(cpp)]
fn mcopy_in(m: &mut Vec<u8>, d: int, src: &Vec<u8>, s: int, n: int) -> bool {
    let r: bool = ranger::native!(rust: true, cpp: "wx_copy_in({m}, {d}, {src}, {s}, {n})");
    r
}
/// A signed LEB128 i64 at `p` of `b`, as its bits
#[ranger::target(rust)]
fn sleb64(b: &Vec<u8>, p: int) -> double {
    let mut r: u64 = 0;
    let mut sh: u32 = 0;
    let mut i = p as usize;
    let mut c: u8;
    loop {
        c = b[i];
        i += 1;
        if sh < 64 {
            r |= ((c & 0x7f) as u64) << sh;
        }
        sh += 7;
        if c & 0x80 == 0 {
            break;
        }
    }
    if sh < 64 && (c & 0x40) != 0 {
        r |= !0u64 << sh;
    }
    f64::from_bits(r)
}
#[ranger::target(cpp)]
fn sleb64(b: &Vec<u8>, p: int) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_sleb64({b}, {p})");
    r
}
#[ranger::target(rust)]
fn raw32(b: &Vec<u8>, p: int) -> double {
    ld32(b, p)
}
#[ranger::target(cpp)]
fn raw32(b: &Vec<u8>, p: int) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_raw32({b}, {p})");
    r
}
#[ranger::target(rust)]
fn raw64(b: &Vec<u8>, p: int) -> double {
    ld64(b, p)
}
#[ranger::target(cpp)]
fn raw64(b: &Vec<u8>, p: int) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_raw64({b}, {p})");
    r
}
/// A whole number 0 .. 2^32 - 1 (a double) as the int holding its 32 bits
#[ranger::target(rust)]
fn wrap(d: double) -> int {
    d as i64 as u32 as i32 as i64
}
#[ranger::target(cpp)]
fn wrap(d: double) -> int {
    let r: int = ranger::native!(rust: 0, cpp: "wx_wrap({d})");
    r
}
/// An i32 slot value as a JS number (signed)
#[ranger::target(rust)]
fn num_i32(b: double) -> double {
    b.to_bits() as u32 as i32 as f64
}
#[ranger::target(cpp)]
fn num_i32(b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_num_i32({b})");
    r
}
#[ranger::target(rust)]
fn num_f32(b: double) -> double {
    f32::from_bits(b.to_bits() as u32) as f64
}
#[ranger::target(cpp)]
fn num_f32(b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_num_f32({b})");
    r
}
/// A JS number rounded to f32, as an f32 slot value
#[ranger::target(rust)]
fn f32_of(x: double) -> double {
    f64::from_bits((x as f32).to_bits() as u64)
}
#[ranger::target(cpp)]
fn f32_of(x: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_f32_of({x})");
    r
}
#[ranger::target(rust)]
fn i64_text(b: double) -> String {
    format!("{}", b.to_bits() as i64)
}
#[ranger::target(cpp)]
fn i64_text(b: double) -> String {
    let r: String = ranger::native!(rust: String::new(), cpp: "wx_i64_text({b})");
    r
}
#[ranger::target(rust)]
fn i64_parse(s: &String) -> double {
    let v: i64 = s.parse().unwrap_or(0);
    f64::from_bits(v as u64)
}
#[ranger::target(cpp)]
fn i64_parse(s: &String) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wx_i64_parse({s})");
    r
}
/// 0 fine, 1 NaN, 2 out of range: a trapping float-to-int truncation
#[ranger::target(rust)]
fn trunc_bad(op: int, a: double) -> int {
    let x = if op == 0xa8 || op == 0xa9 || op == 0xae || op == 0xaf { f32::from_bits(a.to_bits() as u32) as f64 } else { a };
    if x != x {
        return 1;
    }
    let t = x.trunc();
    let ok = if op == 0xa8 || op == 0xaa {
        t >= -2147483648.0 && t <= 2147483647.0
    } else if op == 0xa9 || op == 0xab {
        t >= 0.0 && t <= 4294967295.0
    } else if op == 0xae || op == 0xb0 {
        t >= -9223372036854775808.0 && t < 9223372036854775808.0
    } else {
        t >= 0.0 && t < 18446744073709551616.0
    };
    if ok {
        0
    } else {
        2
    }
}
#[ranger::target(cpp)]
fn trunc_bad(op: int, a: double) -> int {
    let r: int = ranger::native!(rust: 0, cpp: "wx_trunc_bad({op}, {a})");
    r
}
/// 0 fine, 1 division by zero, 2 overflow (div_s of the least by -1)
#[ranger::target(rust)]
fn div_bad(op: int, a: double, b: double) -> int {
    let y = b.to_bits();
    if y == 0 {
        return 1;
    }
    if op == 0x6d && a.to_bits() as u32 == 0x80000000 && y as u32 == 0xffffffff {
        return 2;
    }
    if op == 0x7f && a.to_bits() == 0x8000000000000000 && y == 0xffffffffffffffff {
        return 2;
    }
    0
}
#[ranger::target(cpp)]
fn div_bad(op: int, a: double, b: double) -> int {
    let r: int = ranger::native!(rust: 0, cpp: "wx_div_bad({op}, {a}, {b})");
    r
}

// ---------------------------------------------------------------- reading

/// A cursor over a module's bytes; `bad` once something did not decode.
pub struct Rd {
    pub p: int,
    pub end: int,
    pub bad: bool,
}

impl Rd {
    fn byte(&mut self, b: &Vec<u8>) -> int {
        if self.p >= self.end {
            self.bad = true;
            return 0;
        }
        let v = b[self.p as usize] as int;
        self.p += 1;
        v
    }

    /// An unsigned LEB128 of at most 32 bits, as the int holding its bits
    fn u32(&mut self, b: &Vec<u8>) -> int {
        let mut v: double = 0.0;
        let mut m: double = 1.0;
        let mut n = 0;
        loop {
            let c = self.byte(b);
            if self.bad {
                return 0;
            }
            v += ((c & 127) as double) * m;
            m *= 128.0;
            n += 1;
            if c < 128 {
                break;
            }
            if n >= 5 {
                self.bad = true;
                return 0;
            }
        }
        if v > 4294967295.0 {
            self.bad = true;
            return 0;
        }
        wrap(v)
    }

    /// A signed LEB128 of at most 33 bits (an i32, a block type)
    fn s33(&mut self, b: &Vec<u8>) -> double {
        let mut v: double = 0.0;
        let mut m: double = 1.0;
        let mut n = 0;
        loop {
            let c = self.byte(b);
            if self.bad {
                return 0.0;
            }
            v += ((c & 127) as double) * m;
            m *= 128.0;
            n += 1;
            if c < 128 {
                if (c & 64) != 0 {
                    v -= m;
                }
                break;
            }
            if n >= 5 {
                self.bad = true;
                return 0.0;
            }
        }
        v
    }

    fn s32(&mut self, b: &Vec<u8>) -> int {
        let v = self.s33(b);
        if v < -2147483648.0 || v > 2147483647.0 {
            self.bad = true;
            return 0;
        }
        wrap(if v < 0.0 { v + 4294967296.0 } else { v })
    }

    /// A signed LEB128 i64, as its bits
    fn s64(&mut self, b: &Vec<u8>) -> double {
        let start = self.p;
        let mut n = 0;
        loop {
            let c = self.byte(b);
            if self.bad {
                return 0.0;
            }
            n += 1;
            if c < 128 {
                // the 10th byte only carries the sign
                if n == 10 && c != 0 && c != 0x7F {
                    self.bad = true;
                    return 0.0;
                }
                break;
            }
            if n >= 10 {
                self.bad = true;
                return 0.0;
            }
        }
        sleb64(b, start)
    }

    fn f32(&mut self, b: &Vec<u8>) -> double {
        if self.p + 4 > self.end {
            self.bad = true;
            return 0.0;
        }
        let v = raw32(b, self.p);
        self.p += 4;
        v
    }

    fn f64(&mut self, b: &Vec<u8>) -> double {
        if self.p + 8 > self.end {
            self.bad = true;
            return 0.0;
        }
        let v = raw64(b, self.p);
        self.p += 8;
        v
    }

    fn name(&mut self, b: &Vec<u8>) -> String {
        let n = self.u32(b);
        if self.bad || n < 0 || self.p + n > self.end {
            self.bad = true;
            return String::new();
        }
        let mut v: Vec<u8> = vec![0u8; n as usize];
        let mut i: int = 0;
        while i < n {
            v[i as usize] = b[(self.p + i) as usize];
            i += 1;
        }
        self.p += n;
        String::from_utf8_lossy(&v).to_string()
    }

    fn valtype(&mut self, b: &Vec<u8>) -> int {
        let t = self.byte(b);
        if t == T_I32 || t == T_I64 || t == T_F32 || t == T_F64 || t == T_FUNCREF || t == T_EXTERNREF {
            return t;
        }
        self.bad = true;
        0
    }

    /// Limits: (min, max or -1), and whether shared; false when memory64
    fn limits(&mut self, b: &Vec<u8>, lim: &mut Vec<int>) -> bool {
        let flag = self.byte(b);
        if flag > 3 {
            self.bad = true;
            return false;
        }
        let min = self.u32(b);
        let max = if (flag & 1) != 0 { self.u32(b) } else { -1 };
        if (flag & 1) != 0 && u32lt(max, min) {
            // size minimum must not be greater than maximum
            self.bad = true;
        }
        lim.push(min);
        lim.push(max);
        lim.push(if (flag & 2) != 0 { 1 } else { 0 });
        lim.push(flag & 1);
        !self.bad
    }
}

/// Skips a constant expression (to its `end`), answering where it starts.
fn skip_expr(r: &mut Rd, b: &Vec<u8>) -> int {
    let at = r.p;
    loop {
        let op = r.byte(b);
        if r.bad {
            return at;
        }
        if op == 0x0B {
            break;
        }
        if op == 0x41 {
            r.s32(b);
        } else if op == 0x42 {
            r.s64(b);
        } else if op == 0x43 {
            r.f32(b);
        } else if op == 0x44 {
            r.f64(b);
        } else if op == 0x23 || op == 0xD2 {
            r.u32(b);
        } else if op == 0xD0 {
            r.byte(b);
        } else if op == 0x6A || op == 0x6B || op == 0x6C || op == 0x7C || op == 0x7D || op == 0x7E {
            // extended constant expressions
        } else {
            r.bad = true;
            return at;
        }
    }
    at
}

// ---------------------------------------------------------------- decoding

fn sig_key(params: &Vec<int>, results: &Vec<int>) -> String {
    let mut s = String::new();
    for p in params.iter() {
        s.push_str(&format!("{},", p));
    }
    s.push_str(":");
    for p in results.iter() {
        s.push_str(&format!("{},", p));
    }
    s
}

fn sig_of(store: &mut WStore, params: &Vec<int>, results: &Vec<int>) -> int {
    let k = sig_key(params, results);
    if let Some(i) = store.sig_ids.get(&k) {
        return *i;
    }
    let id = store.sig_params.len() as int;
    store.sig_ids.insert(k, id);
    store.sig_params.push(params.clone());
    store.sig_results.push(results.clone());
    id
}

fn new_module(bytes: Vec<u8>) -> WModule {
    WModule {
        bytes: bytes,
        types: Vec::new(),
        sigs: Vec::new(),
        imports: Vec::new(),
        ftypes: Vec::new(),
        nfimp: 0,
        body_at: Vec::new(),
        body_end: Vec::new(),
        ttypes: Vec::new(),
        tmin: Vec::new(),
        tmax: Vec::new(),
        ntimp: 0,
        mem_kind: -1,
        mem_min: 0,
        mem_max: -1,
        gtypes: Vec::new(),
        gmut: Vec::new(),
        ginit: Vec::new(),
        ngimp: 0,
        exports: Vec::new(),
        start: -1,
        elems: Vec::new(),
        datas: Vec::new(),
        cnames: Vec::new(),
        cat: Vec::new(),
        clen: Vec::new(),
        declared: Vec::new(),
    }
}

/// Decodes a module into the store: its index, or -1 with the reason in
/// store.trap.
pub fn decode(store: &mut WStore, bytes: Vec<u8>) -> int {
    let mut m = new_module(bytes);
    let err = decode_into(store, &mut m);
    if !err.is_empty() {
        store.trap = err;
        return -1;
    }
    store.modules.push(m);
    (store.modules.len() as int) - 1
}

fn decode_into(store: &mut WStore, m: &mut WModule) -> String {
    let n = m.bytes.len() as int;
    if n < 8 || m.bytes[0] != 0 || m.bytes[1] != 0x61 || m.bytes[2] != 0x73 || m.bytes[3] != 0x6D {
        return "expected magic word 00 61 73 6d".to_string();
    }
    if m.bytes[4] != 1 || m.bytes[5] != 0 || m.bytes[6] != 0 || m.bytes[7] != 0 {
        return "expected version 01 00 00 00".to_string();
    }
    let mut r = Rd { p: 8, end: n, bad: false };
    let mut nfuncs_decl: int = -1;
    let mut last_id = 0;
    let mut data_count: int = -1;
    while r.p < n {
        let id = r.byte(&m.bytes);
        let size = r.u32(&m.bytes);
        if r.bad || size < 0 || r.p + size > n {
            return "section out of bounds".to_string();
        }
        let sec_end = r.p + size;
        if id != 0 {
            // the order of the known sections (data count 12 goes before code 10)
            let ord = if id == 12 { 95 } else if id == 10 || id == 11 { id * 10 } else { id * 10 - 5 };
            if ord <= last_id {
                return format!("unexpected section {}", id);
            }
            last_id = ord;
        }
        let mut s = Rd { p: r.p, end: sec_end, bad: false };
        let b = &m.bytes;
        if id == 0 {
            let name = s.name(b);
            if s.bad {
                return "bad custom section name".to_string();
            }
            m.cnames.push(name);
            m.cat.push(s.p);
            m.clen.push(sec_end - s.p);
            s.p = sec_end;
        } else if id == 1 {
            let cnt = s.u32(b);
            let mut i = 0;
            while i < cnt && !s.bad {
                let form = s.byte(b);
                if form != 0x60 {
                    return format!("unsupported type form 0x{:x}", form);
                }
                let np = s.u32(b);
                let mut params: Vec<int> = Vec::new();
                let mut k = 0;
                while k < np && !s.bad {
                    params.push(s.valtype(b));
                    k += 1;
                }
                let nr = s.u32(b);
                let mut results: Vec<int> = Vec::new();
                k = 0;
                while k < nr && !s.bad {
                    results.push(s.valtype(b));
                    k += 1;
                }
                let sg = sig_of(store, &params, &results);
                m.sigs.push(sg);
                m.types.push(WType { params: params, results: results });
                i += 1;
            }
        } else if id == 2 {
            let cnt = s.u32(b);
            let mut i = 0;
            while i < cnt && !s.bad {
                let module = s.name(b);
                let name = s.name(b);
                let kind = s.byte(b);
                let mut imp = WImport { module: module, name: name, kind: kind, idx: 0, min: 0, max: -1, mutable: false };
                if kind == 0 {
                    imp.idx = s.u32(b);
                    if imp.idx < 0 || imp.idx >= m.types.len() as int {
                        return "import: bad type index".to_string();
                    }
                    m.ftypes.push(imp.idx);
                    m.nfimp += 1;
                } else if kind == 1 {
                    imp.idx = s.valtype(b);
                    let mut lim: Vec<int> = Vec::new();
                    s.limits(b, &mut lim);
                    if s.bad {
                        return "import: bad table limits".to_string();
                    }
                    imp.min = lim[0];
                    imp.max = lim[1];
                    m.ttypes.push(imp.idx);
                    m.tmin.push(imp.min);
                    m.tmax.push(imp.max);
                    m.ntimp += 1;
                } else if kind == 2 {
                    let mut lim: Vec<int> = Vec::new();
                    if !s.limits(b, &mut lim) {
                        return "import: memory64 or bad memory limits".to_string();
                    }
                    if m.mem_kind >= 0 {
                        return "multiple memories".to_string();
                    }
                    if lim[0] < 0 || lim[0] > 65536 || (lim[3] == 1 && (lim[1] < 0 || lim[1] > 65536)) {
                        return "memory size must be at most 65536 pages (4GiB)".to_string();
                    }
                    imp.min = lim[0];
                    imp.max = lim[1];
                    imp.mutable = lim[2] == 1;
                    m.mem_kind = 1;
                    m.mem_min = imp.min;
                    m.mem_max = imp.max;
                } else if kind == 3 {
                    imp.idx = s.valtype(b);
                    let mu = s.byte(b);
                    if mu > 1 {
                        return "malformed mutability".to_string();
                    }
                    imp.mutable = mu == 1;
                    m.gtypes.push(imp.idx);
                    m.gmut.push(imp.mutable);
                    m.ginit.push(-1);
                    m.ngimp += 1;
                } else {
                    return format!("unsupported import kind {}", kind);
                }
                m.imports.push(imp);
                i += 1;
            }
        } else if id == 3 {
            let cnt = s.u32(b);
            nfuncs_decl = cnt;
            let mut i = 0;
            while i < cnt && !s.bad {
                let t = s.u32(b);
                if t < 0 || t >= m.types.len() as int {
                    return "function: bad type index".to_string();
                }
                m.ftypes.push(t);
                i += 1;
            }
        } else if id == 4 {
            let cnt = s.u32(b);
            let mut i = 0;
            while i < cnt && !s.bad {
                let t = s.valtype(b);
                let mut lim: Vec<int> = Vec::new();
                s.limits(b, &mut lim);
                if s.bad {
                    return "bad table".to_string();
                }
                m.ttypes.push(t);
                m.tmin.push(lim[0]);
                m.tmax.push(lim[1]);
                i += 1;
            }
        } else if id == 5 {
            let cnt = s.u32(b);
            if cnt > 1 || (cnt == 1 && m.mem_kind >= 0) {
                return "multiple memories".to_string();
            }
            if cnt == 1 {
                let mut lim: Vec<int> = Vec::new();
                if !s.limits(b, &mut lim) {
                    return "memory64 or bad memory limits".to_string();
                }
                m.mem_kind = 0;
                m.mem_min = lim[0];
                m.mem_max = lim[1];
                if lim[0] < 0 || lim[0] > 65536 || (lim[3] == 1 && (lim[1] < 0 || lim[1] > 65536)) {
                    return "memory size must be at most 65536 pages (4GiB)".to_string();
                }
            }
        } else if id == 6 {
            let cnt = s.u32(b);
            let mut i = 0;
            while i < cnt && !s.bad {
                let t = s.valtype(b);
                let mu = s.byte(b);
                if mu > 1 {
                    return "malformed mutability".to_string();
                }
                let at = skip_expr(&mut s, b);
                m.gtypes.push(t);
                m.gmut.push(mu == 1);
                m.ginit.push(at);
                i += 1;
            }
        } else if id == 7 {
            let cnt = s.u32(b);
            let mut i = 0;
            while i < cnt && !s.bad {
                let name = s.name(b);
                let kind = s.byte(b);
                let idx = s.u32(b);
                if kind > 3 {
                    return format!("unsupported export kind {}", kind);
                }
                let mut j: usize = 0;
                while j < m.exports.len() {
                    if m.exports[j].name == name {
                        return format!("duplicate export name \"{}\"", name);
                    }
                    j += 1;
                }
                m.exports.push(WExport { name: name, kind: kind, idx: idx });
                i += 1;
            }
        } else if id == 8 {
            m.start = s.u32(b);
        } else if id == 9 {
            let cnt = s.u32(b);
            let mut i = 0;
            while i < cnt && !s.bad {
                let flags = s.u32(b);
                if flags < 0 || flags > 7 {
                    return "bad element segment".to_string();
                }
                let mut el = WElem { mode: 0, table: 0, offset: -1, funcs: Vec::new(), exprs: Vec::new(), reftype: T_FUNCREF };
                if (flags & 1) != 0 {
                    el.mode = if (flags & 2) != 0 { 2 } else { 1 };
                } else {
                    if (flags & 2) != 0 {
                        el.table = s.u32(b);
                    }
                    el.offset = skip_expr(&mut s, b);
                }
                let uses_exprs = (flags & 4) != 0;
                if (flags & 3) != 0 {
                    if uses_exprs {
                        el.reftype = s.valtype(b);
                    } else {
                        let kind = s.byte(b);
                        if kind != 0 {
                            return "bad element kind".to_string();
                        }
                    }
                }
                let ne = s.u32(b);
                let mut k = 0;
                while k < ne && !s.bad {
                    if uses_exprs {
                        let at = skip_expr(&mut s, b);
                        el.exprs.push(at);
                    } else {
                        el.funcs.push(s.u32(b));
                    }
                    k += 1;
                }
                m.elems.push(el);
                i += 1;
            }
        } else if id == 10 {
            let cnt = s.u32(b);
            if cnt != (m.ftypes.len() as int) - m.nfimp {
                return "function and code section have inconsistent lengths".to_string();
            }
            let mut i = 0;
            while i < cnt && !s.bad {
                let sz = s.u32(b);
                if sz < 0 || s.p + sz > sec_end {
                    return "function body out of bounds".to_string();
                }
                m.body_at.push(s.p);
                m.body_end.push(s.p + sz);
                s.p += sz;
                i += 1;
            }
        } else if id == 11 {
            let cnt = s.u32(b);
            if data_count >= 0 && cnt != data_count {
                return "data count and data section have inconsistent lengths".to_string();
            }
            let mut i = 0;
            while i < cnt && !s.bad {
                let flags = s.u32(b);
                let mut d = WData { mode: 0, offset: -1, start: 0, len: 0 };
                if flags == 1 {
                    d.mode = 1;
                } else if flags == 0 || flags == 2 {
                    if flags == 2 {
                        let mi = s.u32(b);
                        if mi != 0 {
                            return "multiple memories".to_string();
                        }
                    }
                    d.offset = skip_expr(&mut s, b);
                } else {
                    return "bad data segment".to_string();
                }
                d.len = s.u32(b);
                d.start = s.p;
                if d.len < 0 || s.p + d.len > sec_end {
                    return "data segment out of bounds".to_string();
                }
                s.p += d.len;
                m.datas.push(d);
                i += 1;
            }
        } else if id == 12 {
            data_count = s.u32(b);
        } else if id == 13 {
            return "exception handling is not supported".to_string();
        } else {
            return format!("unknown section {}", id);
        }
        if s.bad {
            return format!("malformed section {}", id);
        }
        if s.p != sec_end {
            return format!("section {} size mismatch", id);
        }
        r.p = sec_end;
    }
    if nfuncs_decl > 0 && m.body_at.len() as int != nfuncs_decl {
        return "function and code section have inconsistent lengths".to_string();
    }
    if m.start >= m.ftypes.len() as int {
        return "bad start function".to_string();
    }
    let mut i: usize = 0;
    while i < m.exports.len() {
        let e = &m.exports[i];
        let lim = if e.kind == 0 { m.ftypes.len() as int } else if e.kind == 1 { m.ttypes.len() as int } else if e.kind == 2 { if m.mem_kind >= 0 { 1 } else { 0 } } else { m.gtypes.len() as int };
        if e.idx < 0 || e.idx >= lim {
            return format!("export \"{}\": index out of range", e.name);
        }
        i += 1;
    }
    let nf = m.ftypes.len();
    m.declared = vec![false; nf];
    i = 0;
    while i < m.elems.len() {
        let mut k: usize = 0;
        while k < m.elems[i].funcs.len() {
            let f = m.elems[i].funcs[k];
            if f < 0 || f >= nf as int {
                return "element: bad function index".to_string();
            }
            m.declared[f as usize] = true;
            k += 1;
        }
        i += 1;
    }
    validate_module(m)
}

// ---------------------------------------------------------------- compiling

/// A label being compiled: its kind (0 block, 1 loop, 2 if, 3 else, 4 the
/// function), the operand stack height under its params, param and result
/// counts, a loop's start, the jumps to patch with its end.
struct Ctl {
    kind: int,
    height: int,
    np: int,
    nr: int,
    start: int,
    patches: Vec<int>,
    else_at: int,
    dead: bool,
}

/// The compiler of one function body.
struct Fc {
    code: Vec<int>,
    /// the operand stack: each entry's slot (a local's slot while it is
    /// a local.get not yet copied)
    vs: Vec<int>,
    ctl: Vec<Ctl>,
    nl: int,
    max: int,
    /// where the last instruction's result slot is written, -1 none
    last_dst: int,
    err: String,
}

impl Fc {
    fn emit(&mut self, x: int) {
        self.code.push(x);
    }

    fn op(&mut self, x: int) {
        self.last_dst = -1;
        self.code.push(x);
    }

    fn canon(&self, i: int) -> int {
        self.nl + i
    }

    fn push(&mut self) -> int {
        let h = self.vs.len() as int;
        let d = self.nl + h;
        self.vs.push(d);
        if h + 1 > self.max {
            self.max = h + 1;
        }
        d
    }

    fn pop(&mut self) -> int {
        if self.ctl.is_empty() {
            self.err = "operand stack underflow".to_string();
            return 0;
        }
        let h = self.ctl[self.ctl.len() - 1].height;
        if (self.vs.len() as int) <= h {
            if self.ctl[self.ctl.len() - 1].dead {
                return self.nl;
            }
            self.err = "type mismatch: operand stack underflow".to_string();
            return 0;
        }
        self.vs.pop().unwrap()
    }

    fn mat(&mut self, i: usize) {
        let c = self.nl + i as int;
        if self.vs[i] != c {
            let s = self.vs[i];
            self.op(X_MOV);
            self.emit(c);
            self.emit(s);
            self.vs[i] = c;
        }
    }

    fn mat_all(&mut self) {
        let mut i: usize = 0;
        while i < self.vs.len() {
            self.mat(i);
            i += 1;
        }
    }

    fn mat_refs(&mut self, x: int) {
        let mut i: usize = 0;
        while i < self.vs.len() {
            if self.vs[i] == x {
                self.mat(i);
            }
            i += 1;
        }
    }

    /// The result of the instruction just written is slot `d` (its
    /// operand at `at`)
    fn produced(&mut self, at: int) {
        self.last_dst = at;
    }

    fn local_set(&mut self, x: int, keep: bool) {
        let s = self.pop();
        let n = self.vs.len();
        let mut others = false;
        let mut i: usize = 0;
        while i < n {
            if self.vs[i] == x {
                others = true;
            }
            i += 1;
        }
        if s == x {
            if keep {
                self.vs.push(x);
            }
            return;
        }
        if !others && self.last_dst >= 0 && s == self.nl + n as int && self.code[self.last_dst as usize] == s {
            self.code[self.last_dst as usize] = x;
            self.last_dst = -1;
        } else {
            self.mat_refs(x);
            self.op(X_MOV);
            self.emit(x);
            self.emit(s);
        }
        if keep {
            self.vs.push(x);
        }
    }

    /// Moves the top `arity` values to label `l`'s slots; false when no
    /// move was needed
    fn moves(&mut self, l: usize, arity: int) -> bool {
        let base = self.ctl[l].height;
        let n = self.vs.len() as int;
        let mut any = false;
        let mut i: int = 0;
        while i < arity {
            let s = self.vs[(n - arity + i) as usize];
            let d = self.nl + base + i;
            if s != d {
                self.op(X_MOV);
                self.emit(d);
                self.emit(s);
                any = true;
            }
            i += 1;
        }
        any
    }

    fn needs_moves(&self, l: usize, arity: int) -> bool {
        let base = self.ctl[l].height;
        let n = self.vs.len() as int;
        let mut i: int = 0;
        while i < arity {
            if self.vs[(n - arity + i) as usize] != self.nl + base + i {
                return true;
            }
            i += 1;
        }
        false
    }

    fn arity(&self, l: usize) -> int {
        if self.ctl[l].kind == 1 {
            self.ctl[l].np
        } else {
            self.ctl[l].nr
        }
    }

    /// A jump to label `l`: its target, or a patch for it.
    fn jump_to(&mut self, l: usize) {
        if self.ctl[l].kind == 1 {
            let t = self.ctl[l].start;
            self.emit(t);
        } else {
            let at = self.code.len() as int;
            self.ctl[l].patches.push(at);
            self.emit(-1);
        }
    }

    fn set_dead(&mut self) {
        let k = self.ctl.len() - 1;
        self.ctl[k].dead = true;
        let h = self.ctl[k].height as usize;
        self.vs.truncate(h);
    }

    fn ret(&mut self, nres: int) {
        let n = self.vs.len() as int;
        if n - nres < self.ctl[self.ctl.len() - 1].height && !self.ctl[self.ctl.len() - 1].dead {
            self.err = "type mismatch: return".to_string();
            return;
        }
        self.op(X_RET);
        self.emit(nres);
        let mut i: int = 0;
        while i < nres {
            let s = if n - nres + i >= 0 { self.vs[(n - nres + i) as usize] } else { self.nl };
            self.emit(s);
            i += 1;
        }
    }
}

/// (params, results) counts of a block type
fn block_type(m: &WModule, r: &mut Rd, b: &Vec<u8>, out: &mut Vec<int>) {
    let t = r.s33(b);
    if t == -64.0 {
        out.push(0);
        out.push(0);
    } else if t < 0.0 {
        out.push(0);
        out.push(1);
    } else {
        let i = t as int;
        if i >= m.types.len() as int {
            r.bad = true;
            out.push(0);
            out.push(0);
            return;
        }
        out.push(m.types[i as usize].params.len() as int);
        out.push(m.types[i as usize].results.len() as int);
    }
}

/// Compiles defined function `f` (index among the defined ones) of
/// instance `ii` onto `code`: its entry, or -1 with the reason in err.
fn compile_fn(store: &WStore, ii: int, f: int, code: &mut Vec<int>, kpool: &mut Vec<double>, err: &mut Vec<String>) -> int {
    let inst = &store.insts[ii as usize];
    let m = &store.modules[inst.module as usize];
    let b = &m.bytes;
    let fi = (m.nfimp + f) as usize;
    let ty = &m.types[m.ftypes[fi] as usize];
    let np = ty.params.len() as int;
    let mut r = Rd { p: m.body_at[f as usize], end: m.body_end[f as usize], bad: false };
    let mut nl = np;
    let ngroups = r.u32(b);
    let mut g = 0;
    while g < ngroups && !r.bad {
        let c = r.u32(b);
        r.valtype(b);
        if c < 0 || nl + c > 50000 {
            err.push("too many locals".to_string());
            return -1;
        }
        nl += c;
        g += 1;
    }
    let entry = code.len() as int;
    let mut fc = Fc { code: take_i(code), vs: Vec::new(), ctl: Vec::new(), nl: nl, max: 0, last_dst: -1, err: String::new() };
    fc.emit(np);
    fc.emit(nl);
    fc.emit(0);
    fc.emit(ty.results.len() as int);
    fc.ctl.push(Ctl { kind: 4, height: 0, np: 0, nr: ty.results.len() as int, start: 0, patches: Vec::new(), else_at: -1, dead: false });
    let mut bt: Vec<int> = Vec::new();
    while !r.bad && fc.err.is_empty() && !fc.ctl.is_empty() {
        let op = r.byte(b);
        if r.bad {
            break;
        }
        let dead = fc.ctl[fc.ctl.len() - 1].dead;
        match op {
            0x00 => {
                if !dead {
                    fc.op(X_UNREACH);
                    fc.set_dead();
                }
            }
            0x01 => {}
            0x02 | 0x03 => {
                bt.clear();
                block_type(m, &mut r, b, &mut bt);
                if !dead {
                    fc.mat_all();
                }
                let h = (fc.vs.len() as int) - bt[0];
                let start = fc.code.len() as int;
                if op == 0x03 && !dead {
                    fc.op(X_LOOP);
                }
                fc.last_dst = -1;
                fc.ctl.push(Ctl { kind: if op == 0x02 { 0 } else { 1 }, height: if h < 0 { 0 } else { h }, np: bt[0], nr: bt[1], start: start, patches: Vec::new(), else_at: -1, dead: dead });
            }
            0x04 => {
                bt.clear();
                block_type(m, &mut r, b, &mut bt);
                let mut at = -1;
                if !dead {
                    let c = fc.pop();
                    fc.mat_all();
                    fc.op(X_JZ);
                    fc.emit(c);
                    at = fc.code.len() as int;
                    fc.emit(-1);
                }
                let h = (fc.vs.len() as int) - bt[0];
                fc.ctl.push(Ctl { kind: 2, height: if h < 0 { 0 } else { h }, np: bt[0], nr: bt[1], start: 0, patches: Vec::new(), else_at: at, dead: dead });
            }
            0x05 => {
                let k = fc.ctl.len() - 1;
                if fc.ctl[k].kind != 2 {
                    fc.err = "else without if".to_string();
                    break;
                }
                if !fc.ctl[k].dead {
                    let nr = fc.ctl[k].nr;
                    let n = fc.vs.len() as int;
                    if n - nr != fc.ctl[k].height {
                        fc.err = "type mismatch in if".to_string();
                        break;
                    }
                    fc.mat_all();
                    fc.op(X_JMP);
                    fc.jump_to(k);
                }
                // the else branch starts from the if's params
                let h = fc.ctl[k].height;
                let npar = fc.ctl[k].np;
                fc.vs.truncate(h as usize);
                let mut i: int = 0;
                while i < npar {
                    fc.push();
                    i += 1;
                }
                let ea = fc.ctl[k].else_at;
                let here = fc.code.len() as int;
                if ea >= 0 {
                    fc.code[ea as usize] = here;
                }
                fc.ctl[k].else_at = -1;
                fc.ctl[k].kind = 3;
                // reachable when the if itself was
                fc.ctl[k].dead = if fc.ctl.len() >= 2 { fc.ctl[k - 1].dead && ea < 0 } else { false };
                if ea < 0 {
                    fc.ctl[k].dead = true;
                }
                fc.last_dst = -1;
            }
            0x0B => {
                let k = fc.ctl.len() - 1;
                let nr = fc.ctl[k].nr;
                if !fc.ctl[k].dead {
                    let n = fc.vs.len() as int;
                    if n - nr != fc.ctl[k].height {
                        fc.err = "type mismatch at end of block".to_string();
                        break;
                    }
                    if fc.ctl[k].kind == 4 {
                        fc.ret(nr);
                    } else {
                        fc.mat_all();
                    }
                }
                if fc.ctl[k].kind == 4 {
                    let c = fc.ctl.pop().unwrap();
                    let here = fc.code.len() as int;
                    // a branch to the function's label returns
                    for p in c.patches.iter() {
                        fc.code[*p as usize] = here;
                    }
                    if !c.patches.is_empty() {
                        fc.vs.truncate(0);
                        let mut i: int = 0;
                        while i < nr {
                            fc.push();
                            i += 1;
                        }
                        fc.ret(nr);
                    }
                    break;
                }
                let c = fc.ctl.pop().unwrap();
                let here = fc.code.len() as int;
                if c.else_at >= 0 {
                    fc.code[c.else_at as usize] = here;
                }
                for p in c.patches.iter() {
                    fc.code[*p as usize] = here;
                }
                fc.vs.truncate(c.height as usize);
                let mut i: int = 0;
                while i < c.nr {
                    fc.push();
                    i += 1;
                }
                fc.last_dst = -1;
            }
            0x0C | 0x0D => {
                let l = r.u32(b);
                if l < 0 || l as usize >= fc.ctl.len() {
                    fc.err = "bad label".to_string();
                    break;
                }
                if dead {
                    if op == 0x0D {
                        fc.pop();
                    }
                    continue;
                }
                let li = fc.ctl.len() - 1 - l as usize;
                if op == 0x0C {
                    let ar = fc.arity(li);
                    if (fc.vs.len() as int) - ar < fc.ctl[fc.ctl.len() - 1].height {
                        fc.err = "type mismatch: br".to_string();
                        break;
                    }
                    if fc.ctl[li].kind == 4 {
                        fc.ret(ar);
                    } else {
                        fc.moves(li, ar);
                        fc.op(X_JMP);
                        fc.jump_to(li);
                    }
                    fc.set_dead();
                } else {
                    let c = fc.pop();
                    let ar = fc.arity(li);
                    if (fc.vs.len() as int) - ar < fc.ctl[fc.ctl.len() - 1].height {
                        fc.err = "type mismatch: br_if".to_string();
                        break;
                    }
                    if fc.ctl[li].kind == 4 {
                        fc.op(X_JZ);
                        fc.emit(c);
                        let skip = fc.code.len();
                        fc.emit(-1);
                        fc.ret(ar);
                        let here = fc.code.len() as int;
                        fc.code[skip] = here;
                    } else if !fc.needs_moves(li, ar) {
                        fc.op(X_JNZ);
                        fc.emit(c);
                        fc.jump_to(li);
                    } else {
                        fc.op(X_JZ);
                        fc.emit(c);
                        let skip = fc.code.len();
                        fc.emit(-1);
                        fc.moves(li, ar);
                        fc.op(X_JMP);
                        fc.jump_to(li);
                        let here = fc.code.len() as int;
                        fc.code[skip] = here;
                    }
                    fc.last_dst = -1;
                }
            }
            0x0E => {
                let cnt = r.u32(b);
                if cnt < 0 || cnt > 1000000 {
                    fc.err = "bad br_table".to_string();
                    break;
                }
                let mut labels: Vec<int> = Vec::new();
                let mut i = 0;
                while i <= cnt && !r.bad {
                    let l = r.u32(b);
                    if l < 0 || l as usize >= fc.ctl.len() {
                        fc.err = "bad label".to_string();
                        break;
                    }
                    labels.push((fc.ctl.len() - 1 - l as usize) as int);
                    i += 1;
                }
                if !fc.err.is_empty() {
                    break;
                }
                if dead {
                    fc.pop();
                    continue;
                }
                let c = fc.pop();
                let mut any = false;
                for l in labels.iter() {
                    let li = *l as usize;
                    let ar = fc.arity(li);
                    if fc.ctl[li].kind == 4 || fc.needs_moves(li, ar) {
                        any = true;
                    }
                }
                fc.op(X_BRTAB);
                fc.emit(c);
                fc.emit(cnt);
                let tab = fc.code.len();
                i = 0;
                while i <= cnt {
                    fc.emit(-1);
                    i += 1;
                }
                if !any {
                    i = 0;
                    while i <= cnt {
                        let li = labels[i as usize] as usize;
                        if fc.ctl[li].kind == 1 {
                            fc.code[tab + i as usize] = fc.ctl[li].start;
                        } else {
                            fc.ctl[li].patches.push(tab as int + i);
                        }
                        i += 1;
                    }
                } else {
                    i = 0;
                    while i <= cnt {
                        let li = labels[i as usize] as usize;
                        let here = fc.code.len() as int;
                        fc.code[tab + i as usize] = here;
                        let ar = fc.arity(li);
                        if fc.ctl[li].kind == 4 {
                            fc.ret(ar);
                        } else {
                            fc.moves(li, ar);
                            fc.op(X_JMP);
                            fc.jump_to(li);
                        }
                        i += 1;
                    }
                }
                fc.set_dead();
            }
            0x0F => {
                if !dead {
                    let nr = fc.ctl[0].nr;
                    fc.ret(nr);
                    fc.set_dead();
                }
            }
            0x10 => {
                let fx = r.u32(b);
                if fx < 0 || fx >= m.ftypes.len() as int {
                    fc.err = "bad function index".to_string();
                    break;
                }
                let t = &m.types[m.ftypes[fx as usize] as usize];
                let cnp = t.params.len() as int;
                let cnr = t.results.len() as int;
                if dead {
                    continue;
                }
                let n = fc.vs.len() as int;
                if n - cnp < fc.ctl[fc.ctl.len() - 1].height {
                    fc.err = "type mismatch: call".to_string();
                    break;
                }
                fc.mat_all();
                let base = fc.nl + n - cnp;
                if fx >= m.nfimp {
                    fc.op(X_CALL);
                    fc.emit(fx - m.nfimp);
                    fc.emit(base);
                } else {
                    fc.op(X_CALLX);
                    fc.emit(inst.fmap[fx as usize]);
                    fc.emit(base);
                }
                fc.vs.truncate((n - cnp) as usize);
                let mut i: int = 0;
                while i < cnr {
                    fc.push();
                    i += 1;
                }
                if n - cnp + 1 > fc.max {
                    fc.max = n - cnp + 1;
                }
            }
            0x11 => {
                let tyi = r.u32(b);
                let tab = r.u32(b);
                if tyi < 0 || tyi >= m.types.len() as int || tab < 0 || tab >= m.ttypes.len() as int {
                    fc.err = "bad call_indirect".to_string();
                    break;
                }
                let t = &m.types[tyi as usize];
                let cnp = t.params.len() as int;
                let cnr = t.results.len() as int;
                if dead {
                    fc.pop();
                    continue;
                }
                let c = fc.pop();
                let n = fc.vs.len() as int;
                if n - cnp < fc.ctl[fc.ctl.len() - 1].height {
                    fc.err = "type mismatch: call_indirect".to_string();
                    break;
                }
                fc.mat_all();
                let base = fc.nl + n - cnp;
                fc.op(X_CALLIND);
                fc.emit(c);
                fc.emit(inst.tmap[tab as usize]);
                fc.emit(m.sigs[tyi as usize]);
                fc.emit(base);
                fc.vs.truncate((n - cnp) as usize);
                let mut i: int = 0;
                while i < cnr {
                    fc.push();
                    i += 1;
                }
                if n - cnp + 1 > fc.max {
                    fc.max = n - cnp + 1;
                }
            }
            0x1A => {
                if !dead {
                    fc.pop();
                }
            }
            0x1B | 0x1C => {
                if op == 0x1C {
                    let k = r.u32(b);
                    let mut i = 0;
                    while i < k {
                        r.valtype(b);
                        i += 1;
                    }
                }
                if !dead {
                    let c = fc.pop();
                    let y = fc.pop();
                    let x = fc.pop();
                    let d = fc.push();
                    fc.op(X_SELECT);
                    fc.emit(d);
                    let at = fc.code.len() as int - 1;
                    fc.emit(x);
                    fc.emit(y);
                    fc.emit(c);
                    fc.produced(at);
                }
            }
            0x20 => {
                let x = r.u32(b);
                if x < 0 || x >= nl {
                    fc.err = "bad local index".to_string();
                    break;
                }
                if !dead {
                    let h = fc.vs.len() as int;
                    fc.vs.push(x);
                    if h + 1 > fc.max {
                        fc.max = h + 1;
                    }
                    fc.last_dst = -1;
                }
            }
            0x21 | 0x22 => {
                let x = r.u32(b);
                if x < 0 || x >= nl {
                    fc.err = "bad local index".to_string();
                    break;
                }
                if !dead {
                    fc.local_set(x, op == 0x22);
                    fc.last_dst = -1;
                }
            }
            0x23 => {
                let x = r.u32(b);
                if x < 0 || x >= inst.gmap.len() as int {
                    fc.err = "bad global index".to_string();
                    break;
                }
                if !dead {
                    let d = fc.push();
                    fc.op(X_GGET);
                    fc.emit(d);
                    let at = fc.code.len() as int - 1;
                    fc.emit(inst.gmap[x as usize]);
                    fc.produced(at);
                }
            }
            0x24 => {
                let x = r.u32(b);
                if x < 0 || x >= inst.gmap.len() as int {
                    fc.err = "bad global index".to_string();
                    break;
                }
                if !dead {
                    let s = fc.pop();
                    fc.op(X_GSET);
                    fc.emit(inst.gmap[x as usize]);
                    fc.emit(s);
                }
            }
            0x25 | 0x26 => {
                let t = r.u32(b);
                if t < 0 || t >= inst.tmap.len() as int {
                    fc.err = "bad table index".to_string();
                    break;
                }
                if !dead {
                    if op == 0x25 {
                        let i = fc.pop();
                        let d = fc.push();
                        fc.op(X_TGET);
                        fc.emit(d);
                        fc.emit(inst.tmap[t as usize]);
                        fc.emit(i);
                    } else {
                        let v = fc.pop();
                        let i = fc.pop();
                        fc.op(X_TSET);
                        fc.emit(inst.tmap[t as usize]);
                        fc.emit(i);
                        fc.emit(v);
                    }
                }
            }
            0x28..=0x3E => {
                let align = r.u32(b);
                let off = r.u32(b);
                if (align & 64) != 0 {
                    fc.err = "multiple memories are not supported".to_string();
                    break;
                }
                if m.mem_kind < 0 {
                    fc.err = "memory instruction with no memory".to_string();
                    break;
                }
                if dead {
                    continue;
                }
                if op <= 0x35 {
                    let x = match op {
                        0x28 | 0x2A | 0x35 => X_LD32,
                        0x29 | 0x2B => X_LD64,
                        0x2C => X_LD8S32,
                        0x2D | 0x31 => X_LD8U,
                        0x2E => X_LD16S32,
                        0x2F | 0x33 => X_LD16U,
                        0x30 => X_LD8S64,
                        0x32 => X_LD16S64,
                        _ => X_LD32S64,
                    };
                    let a = fc.pop();
                    let d = fc.push();
                    fc.op(x);
                    fc.emit(d);
                    let at = fc.code.len() as int - 1;
                    fc.emit(a);
                    fc.emit(off);
                    fc.produced(at);
                } else {
                    let x = match op {
                        0x36 | 0x38 | 0x3E => X_ST32,
                        0x37 | 0x39 => X_ST64,
                        0x3A | 0x3C => X_ST8,
                        _ => X_ST16,
                    };
                    let v = fc.pop();
                    let a = fc.pop();
                    fc.op(x);
                    fc.emit(a);
                    fc.emit(v);
                    fc.emit(off);
                }
            }
            0x3F | 0x40 => {
                let mi = r.byte(b);
                if mi != 0 || m.mem_kind < 0 {
                    fc.err = "bad memory index".to_string();
                    break;
                }
                if dead {
                    continue;
                }
                if op == 0x3F {
                    let d = fc.push();
                    fc.op(X_MSIZE);
                    fc.emit(d);
                } else {
                    let s = fc.pop();
                    let d = fc.push();
                    fc.op(X_MGROW);
                    fc.emit(d);
                    fc.emit(s);
                }
            }
            0x41 | 0x42 | 0x43 | 0x44 => {
                let v = if op == 0x41 {
                    let x = r.s32(b);
                    of_i(x)
                } else if op == 0x42 {
                    r.s64(b)
                } else if op == 0x43 {
                    r.f32(b)
                } else {
                    r.f64(b)
                };
                if !dead {
                    let k = kpool.len() as int;
                    kpool.push(v);
                    let d = fc.push();
                    fc.op(X_CONST);
                    fc.emit(d);
                    let at = fc.code.len() as int - 1;
                    fc.emit(k);
                    fc.produced(at);
                }
            }
            0x45..=0xC4 => {
                if dead {
                    continue;
                }
                if op >= 0xBC && op <= 0xBF {
                    // reinterpret: the same bits
                    continue;
                }
                let unary = op == 0x45 || op == 0x50 || (op >= 0x67 && op <= 0x69) || (op >= 0x79 && op <= 0x7B) || (op >= 0x8B && op <= 0x91) || (op >= 0x99 && op <= 0x9F) || op >= 0xA7;
                if unary {
                    let a = fc.pop();
                    let d = fc.push();
                    fc.op(X_NUM + op);
                    fc.emit(d);
                    let at = fc.code.len() as int - 1;
                    fc.emit(a);
                    fc.produced(at);
                } else {
                    let y = fc.pop();
                    let x = fc.pop();
                    let d = fc.push();
                    fc.op(X_NUM + op);
                    fc.emit(d);
                    let at = fc.code.len() as int - 1;
                    fc.emit(x);
                    fc.emit(y);
                    fc.produced(at);
                }
            }
            0xD0 => {
                r.byte(b);
                if !dead {
                    let k = kpool.len() as int;
                    kpool.push(zero());
                    let d = fc.push();
                    fc.op(X_CONST);
                    fc.emit(d);
                    fc.emit(k);
                }
            }
            0xD1 => {
                if !dead {
                    let a = fc.pop();
                    let d = fc.push();
                    fc.op(X_ISNULL);
                    fc.emit(d);
                    fc.emit(a);
                }
            }
            0xD2 => {
                let fx = r.u32(b);
                if fx < 0 || fx >= inst.fmap.len() as int {
                    fc.err = "bad function index".to_string();
                    break;
                }
                if !dead {
                    let d = fc.push();
                    fc.op(X_REFFUNC);
                    fc.emit(d);
                    fc.emit(inst.fmap[fx as usize]);
                }
            }
            0xFC => {
                let sub = r.u32(b);
                if sub >= 0 && sub <= 7 {
                    if !dead {
                        let a = fc.pop();
                        let d = fc.push();
                        fc.op(X_SAT + sub);
                        fc.emit(d);
                        fc.emit(a);
                    }
                } else if sub == 8 {
                    let seg = r.u32(b);
                    r.byte(b);
                    if seg < 0 || seg >= m.datas.len() as int {
                        fc.err = "bad data segment".to_string();
                        break;
                    }
                    if !dead {
                        let n = fc.pop();
                        let s = fc.pop();
                        let d = fc.pop();
                        fc.op(X_MINIT);
                        fc.emit(seg);
                        fc.emit(d);
                        fc.emit(s);
                        fc.emit(n);
                    }
                } else if sub == 9 {
                    let seg = r.u32(b);
                    if seg < 0 || seg >= m.datas.len() as int {
                        fc.err = "bad data segment".to_string();
                        break;
                    }
                    if !dead {
                        fc.op(X_DDROP);
                        fc.emit(seg);
                    }
                } else if sub == 10 || sub == 11 {
                    r.byte(b);
                    if sub == 10 {
                        r.byte(b);
                    }
                    if !dead {
                        let n = fc.pop();
                        let s = fc.pop();
                        let d = fc.pop();
                        fc.op(if sub == 10 { X_MCOPY } else { X_MFILL });
                        fc.emit(d);
                        fc.emit(s);
                        fc.emit(n);
                    }
                } else if sub == 12 {
                    let seg = r.u32(b);
                    let t = r.u32(b);
                    if seg < 0 || seg >= m.elems.len() as int || t < 0 || t >= inst.tmap.len() as int {
                        fc.err = "bad table.init".to_string();
                        break;
                    }
                    if !dead {
                        let n = fc.pop();
                        let s = fc.pop();
                        let d = fc.pop();
                        fc.op(X_TINIT);
                        fc.emit(seg);
                        fc.emit(inst.tmap[t as usize]);
                        fc.emit(d);
                        fc.emit(s);
                        fc.emit(n);
                    }
                } else if sub == 13 {
                    let seg = r.u32(b);
                    if !dead {
                        fc.op(X_EDROP);
                        fc.emit(seg);
                    }
                } else if sub == 14 {
                    let t1 = r.u32(b);
                    let t2 = r.u32(b);
                    if t1 < 0 || t1 >= inst.tmap.len() as int || t2 < 0 || t2 >= inst.tmap.len() as int {
                        fc.err = "bad table.copy".to_string();
                        break;
                    }
                    if !dead {
                        let n = fc.pop();
                        let s = fc.pop();
                        let d = fc.pop();
                        fc.op(X_TCOPY);
                        fc.emit(inst.tmap[t1 as usize]);
                        fc.emit(inst.tmap[t2 as usize]);
                        fc.emit(d);
                        fc.emit(s);
                        fc.emit(n);
                    }
                } else if sub >= 15 && sub <= 17 {
                    let t = r.u32(b);
                    if t < 0 || t >= inst.tmap.len() as int {
                        fc.err = "bad table index".to_string();
                        break;
                    }
                    if !dead {
                        let tt = inst.tmap[t as usize];
                        if sub == 15 {
                            let n = fc.pop();
                            let v = fc.pop();
                            let d = fc.push();
                            fc.op(X_TGROW);
                            fc.emit(d);
                            fc.emit(tt);
                            fc.emit(v);
                            fc.emit(n);
                        } else if sub == 16 {
                            let d = fc.push();
                            fc.op(X_TSIZE);
                            fc.emit(d);
                            fc.emit(tt);
                        } else {
                            let n = fc.pop();
                            let v = fc.pop();
                            let d = fc.pop();
                            fc.op(X_TFILL);
                            fc.emit(tt);
                            fc.emit(d);
                            fc.emit(v);
                            fc.emit(n);
                        }
                    }
                } else {
                    fc.err = format!("unsupported instruction 0xfc {}", sub);
                    break;
                }
            }
            0xFD => {
                fc.err = "SIMD (v128) is not supported".to_string();
                break;
            }
            _ => {
                fc.err = format!("unsupported instruction 0x{:x}", op);
                break;
            }
        }
    }
    if fc.err.is_empty() && r.bad {
        fc.err = "malformed function body".to_string();
    }
    if fc.err.is_empty() && (!fc.ctl.is_empty() || r.p != r.end) {
        fc.err = "function body must end with end".to_string();
    }
    let nslots = fc.nl + fc.max + 1;
    fc.code[(entry + 2) as usize] = nslots;
    let e = fc.err.clone();
    *code = take_i(&mut fc.code);
    if !e.is_empty() {
        code.truncate(entry as usize);
        err.push(e);
        return -1;
    }
    entry
}

// ---------------------------------------------------------------- running

/// The outcome of a run: 0 returned, 1 trapped (store.trap), 2 a script
/// exception (vm.throwing), 3 a function did not compile (store.trap)
const RUN_OK: int = 0;
const RUN_TRAP: int = 1;
const RUN_THROW: int = 2;
const RUN_COMPILE: int = 3;

/// The ArrayBuffer of memory `mi`.
fn mem_buf(vm: &mut Vm, mi: int) -> int {
    let slot = vm.wasm.mems[mi as usize].buf_slot;
    keep_get(vm, slot)
}

fn keep_get(vm: &mut Vm, slot: int) -> int {
    let k = vm.wasm.keep;
    let v = vm.evecs[vm.objs[k as usize].elems as usize].v[slot as usize].clone();
    obj_of(&v)
}

fn keep_val(vm: &mut Vm, slot: int) -> Val {
    let k = vm.wasm.keep;
    vm.evecs[vm.objs[k as usize].elems as usize].v[slot as usize].clone()
}

fn keep_put(vm: &mut Vm, v: Val) -> int {
    let k = vm.wasm.keep;
    let slot = vm.wasm.nkeep;
    vm.push_elem(k, v);
    vm.wasm.nkeep += 1;
    slot
}

fn keep_set(vm: &mut Vm, slot: int, v: Val) {
    let k = vm.wasm.keep;
    vm.put_elem(k, slot, v);
}

/// A new ArrayBuffer of `n` zero bytes holding them as bytes.
fn new_buffer(vm: &mut Vm, bytes: Vec<u8>) -> int {
    let p = vm.wasm_ab_proto;
    let b = vm.alloc(C_ARRAYBUFFER, p);
    let n = bytes.len() as int;
    vm.note_buf_bytes(n);
    let cid = vm.cold_id(b) as usize;
    vm.colds[cid].bytes = bytes;
    vm.colds[cid].home = TK_BYTES;
    b
}

/// Takes memory `mi`'s bytes out of its ArrayBuffer for a run.
fn mem_take(vm: &mut Vm, mi: int) -> Vec<u8> {
    if mi < 0 {
        return Vec::new();
    }
    let b = mem_buf(vm, mi);
    vm.buf_to_bytes(b);
    let c = vm.objs[b as usize].cold as usize;
    take_b(&mut vm.colds[c].bytes)
}

/// Puts memory `mi`'s bytes back; when they grew, into a new ArrayBuffer,
/// the old one detached.
fn mem_put(vm: &mut Vm, mi: int, bytes: &mut Vec<u8>, grown: bool) {
    if mi < 0 {
        return;
    }
    let old = mem_buf(vm, mi);
    if grown {
        let nb = new_buffer(vm, take_b(bytes));
        let slot = vm.wasm.mems[mi as usize].buf_slot;
        keep_set(vm, slot, Val::Obj(nb));
        let c = vm.objs[old as usize].cold as usize;
        vm.colds[c].bytes = Vec::new();
        vm.objs[old as usize].pos |= 1;
        return;
    }
    let c = vm.objs[old as usize].cold as usize;
    vm.colds[c].bytes = take_b(bytes);
}

/// Calls store function `g` with its args at `at` of store.stack (the
/// results are written there): a host function through the script, a
/// wasm one by running it.
fn invoke(vm: &mut Vm, g: int, at: int) -> int {
    let f = vm.wasm.funcs[g as usize].clone();
    if f.inst < 0 {
        return call_host(vm, g, at);
    }
    let m = vm.wasm.insts[f.inst as usize].module;
    let nfimp = vm.wasm.modules[m as usize].nfimp;
    if f.idx < nfimp {
        // an import re-exported: what it was bound to
        let g2 = vm.wasm.insts[f.inst as usize].fmap[f.idx as usize];
        return invoke(vm, g2, at);
    }
    run(vm, f.inst, f.idx - nfimp, at)
}

fn call_host(vm: &mut Vm, g: int, at: int) -> int {
    let sig = vm.wasm.funcs[g as usize].sig;
    let params = vm.wasm.sig_params[sig as usize].clone();
    let results = vm.wasm.sig_results[sig as usize].clone();
    let fv = keep_val(vm, vm.wasm.funcs[g as usize].host);
    let mut args: Vec<Val> = Vec::new();
    let mut i: usize = 0;
    while i < params.len() {
        let bits = vm.wasm.stack[at as usize + i];
        let v = to_js(vm, bits, params[i]);
        args.push(v);
        i += 1;
    }
    let nr = vm.temp_roots.len();
    for a in args.iter() {
        vm.temp_roots.push(*a);
    }
    let r = vm.call_value(fv, Val::Undef(), args);
    vm.temp_roots.truncate(nr);
    if vm.throwing {
        return RUN_THROW;
    }
    if results.is_empty() {
        return RUN_OK;
    }
    if results.len() == 1 {
        let b = from_js(vm, &r, results[0]);
        if vm.throwing {
            return RUN_THROW;
        }
        vm.wasm.stack[at as usize] = b;
        return RUN_OK;
    }
    // several results: an iterable
    vm.temp_roots.push(r);
    let list = iter_list(vm, &r);
    vm.temp_roots.pop();
    if vm.throwing {
        return RUN_THROW;
    }
    if list.len() != results.len() {
        vm.throw_type("multi-value host function returned the wrong number of values");
        return RUN_THROW;
    }
    let mut bits: Vec<double> = Vec::new();
    i = 0;
    while i < results.len() {
        let b = from_js(vm, &list[i], results[i]);
        if vm.throwing {
            return RUN_THROW;
        }
        bits.push(b);
        i += 1;
    }
    i = 0;
    while i < bits.len() {
        vm.wasm.stack[at as usize + i] = bits[i];
        i += 1;
    }
    RUN_OK
}

/// The values of an iterable (an array's elements; anything else by its
/// length and indexes)
fn iter_list(vm: &mut Vm, v: &Val) -> Vec<Val> {
    let mut out: Vec<Val> = Vec::new();
    let o = obj_of(v);
    if o < 0 {
        vm.throw_type("multi-value host function must return an iterable");
        return out;
    }
    let a = vm.intern("length");
    let lv = vm.get_obj(o, a, v);
    if vm.throwing {
        return out;
    }
    let n = vm.to_number(&lv) as int;
    let mut i: int = 0;
    while i < n {
        let x = vm.get_index(v, i);
        if vm.throwing {
            return out;
        }
        out.push(x);
        i += 1;
    }
    out
}

/// Makes sure store.stack has `n` slots.
fn grow_stack(st: &mut Vec<double>, n: int) {
    if (st.len() as int) < n {
        let mut k = st.len() as int;
        let want = if n > k * 2 { n } else { k * 2 };
        resize_d(st, want);
        k = want;
        let _ = k;
    }
}

/// Runs defined function `f` of instance `ii`, its args at `at` of
/// store.stack; its results go there.
fn run(vm: &mut Vm, ii: int, f: int, at: int) -> int {
    let i = ii as usize;
    let mi = vm.wasm.insts[i].mem;
    let mut code = take_i(&mut vm.wasm.insts[i].code);
    let mut kp = take_d(&mut vm.wasm.insts[i].kpool);
    let mut fe = take_i(&mut vm.wasm.insts[i].fentry);
    let mut st = take_d(&mut vm.wasm.stack);
    let mut fr = take_i(&mut vm.wasm.frames);
    let mut gv = take_d(&mut vm.wasm.gvals);
    let mut mem = mem_take(vm, mi);
    let mut grown = false;
    let mut status = RUN_OK;
    let fr_base = fr.len();
    let mut budget: int = 100000;
    let mut cerr: Vec<String> = Vec::new();

    // enter f
    let mut e = fe[f as usize];
    if e < 0 {
        e = compile_fn(&vm.wasm, ii, f, &mut code, &mut kp, &mut cerr);
        if e < 0 {
            status = RUN_COMPILE;
        } else {
            fe[f as usize] = e;
        }
    }
    let mut fp: usize = at as usize;
    let mut pc: usize = 0;
    let mut cur = e;
    if status == RUN_OK {
        let nslots = code[(e + 2) as usize];
        grow_stack(&mut st, at + nslots + 16);
        let mut k = code[e as usize];
        let nloc = code[(e + 1) as usize];
        while k < nloc {
            st[fp + k as usize] = zero();
            k += 1;
        }
        pc = (e + 4) as usize;
        if (fr.len() as int) > MAX_FRAMES * 3 || (st.len() as int) > MAX_SLOTS {
            status = RUN_TRAP;
            vm.wasm.trap = "Maximum call stack size exceeded".to_string();
        }
    }
    let mut mlen = mem.len() as int;
    while status == RUN_OK {
        let op = code[pc];
        match op {
            X_MOV => {
                st[fp + code[pc + 1] as usize] = st[fp + code[pc + 2] as usize];
                pc += 3;
            }
            X_CONST => {
                st[fp + code[pc + 1] as usize] = kp[code[pc + 2] as usize];
                pc += 3;
            }
            X_JMP => {
                pc = code[pc + 1] as usize;
            }
            X_JZ => {
                if nz(st[fp + code[pc + 1] as usize]) {
                    pc += 3;
                } else {
                    pc = code[pc + 2] as usize;
                }
            }
            X_JNZ => {
                if nz(st[fp + code[pc + 1] as usize]) {
                    pc = code[pc + 2] as usize;
                } else {
                    pc += 3;
                }
            }
            X_LOOP => {
                budget -= 1;
                if budget <= 0 {
                    budget = 100000;
                    if vm.check_expired() {
                        status = RUN_THROW;
                        if !vm.throwing {
                            vm.throw_range("script terminated");
                        }
                    }
                }
                pc += 1;
            }
            X_BRTAB => {
                let x = iv(st[fp + code[pc + 1] as usize]);
                let n = code[pc + 2];
                let k = if u32lt(x, n) { x } else { n };
                pc = code[pc + 3 + k as usize] as usize;
            }
            X_SELECT => {
                let c = nz(st[fp + code[pc + 4] as usize]);
                st[fp + code[pc + 1] as usize] = if c { st[fp + code[pc + 2] as usize] } else { st[fp + code[pc + 3] as usize] };
                pc += 5;
            }
            X_GGET => {
                st[fp + code[pc + 1] as usize] = gv[code[pc + 2] as usize];
                pc += 3;
            }
            X_GSET => {
                gv[code[pc + 1] as usize] = st[fp + code[pc + 2] as usize];
                pc += 3;
            }
            X_LD32 | X_LD64 | X_LD8U | X_LD16U | X_LD8S32 | X_LD16S32 | X_LD8S64 | X_LD16S64 | X_LD32S64 => {
                let size = if op == X_LD64 { 8 } else if op == X_LD32 || op == X_LD32S64 { 4 } else if op == X_LD8U || op == X_LD8S32 || op == X_LD8S64 { 1 } else { 2 };
                let a = ea(st[fp + code[pc + 2] as usize], code[pc + 3], size, mlen);
                if a < 0 {
                    vm.wasm.trap = "memory access out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                st[fp + code[pc + 1] as usize] = if op == X_LD32 { ld32(&mem, a) } else if op == X_LD64 { ld64(&mem, a) } else { ld_small(&mem, a, op) };
                pc += 4;
            }
            X_ST8 | X_ST16 | X_ST32 | X_ST64 => {
                let size = if op == X_ST32 { 4 } else if op == X_ST64 { 8 } else if op == X_ST8 { 1 } else { 2 };
                let a = ea(st[fp + code[pc + 1] as usize], code[pc + 3], size, mlen);
                if a < 0 {
                    vm.wasm.trap = "memory access out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                stm(&mut mem, a, st[fp + code[pc + 2] as usize], size);
                pc += 4;
            }
            X_CALL => {
                let f2 = code[pc + 1];
                let base = fp + code[pc + 2] as usize;
                let mut e2 = fe[f2 as usize];
                if e2 < 0 {
                    e2 = compile_fn(&vm.wasm, ii, f2, &mut code, &mut kp, &mut cerr);
                    if e2 < 0 {
                        status = RUN_COMPILE;
                        break;
                    }
                    fe[f2 as usize] = e2;
                }
                let nslots = code[(e2 + 2) as usize];
                if (fr.len() - fr_base) as int > MAX_FRAMES * 3 {
                    vm.wasm.trap = "Maximum call stack size exceeded".to_string();
                    status = RUN_TRAP;
                    break;
                }
                if base + (nslots as usize) + 16 > st.len() {
                    if (base as int) + nslots > MAX_SLOTS {
                        vm.wasm.trap = "Maximum call stack size exceeded".to_string();
                        status = RUN_TRAP;
                        break;
                    }
                    grow_stack(&mut st, (base as int) + nslots + 16);
                }
                let mut k = code[e2 as usize];
                let nloc = code[(e2 + 1) as usize];
                while k < nloc {
                    st[base + k as usize] = zero();
                    k += 1;
                }
                fr.push((pc + 3) as int);
                fr.push(fp as int);
                fr.push(cur);
                fp = base;
                cur = e2;
                pc = (e2 + 4) as usize;
            }
            X_RET => {
                let k = code[pc + 1];
                if k == 1 {
                    st[fp] = st[fp + code[pc + 2] as usize];
                } else if k > 1 {
                    let mut tmp: Vec<double> = Vec::new();
                    let mut j: int = 0;
                    while j < k {
                        tmp.push(st[fp + code[pc + 2 + j as usize] as usize]);
                        j += 1;
                    }
                    j = 0;
                    while j < k {
                        st[fp + j as usize] = tmp[j as usize];
                        j += 1;
                    }
                }
                if fr.len() == fr_base {
                    break;
                }
                cur = fr.pop().unwrap();
                fp = fr.pop().unwrap() as usize;
                pc = fr.pop().unwrap() as usize;
            }
            X_CALLX | X_CALLIND => {
                let mut g: int;
                let base: int;
                let next: usize;
                if op == X_CALLX {
                    g = code[pc + 1];
                    base = fp as int + code[pc + 2];
                    next = pc + 3;
                } else {
                    let x = iv(st[fp + code[pc + 1] as usize]);
                    let t = code[pc + 2] as usize;
                    let sig = code[pc + 3];
                    base = fp as int + code[pc + 4];
                    next = pc + 5;
                    let tn = vm.wasm.tables[t].elems.len() as int;
                    if !u32lt(x, tn) {
                        vm.wasm.trap = "table index is out of bounds".to_string();
                        status = RUN_TRAP;
                        break;
                    }
                    g = vm.wasm.tables[t].elems[x as usize] - 1;
                    if g < 0 {
                        vm.wasm.trap = "null function or function signature mismatch".to_string();
                        status = RUN_TRAP;
                        break;
                    }
                    if vm.wasm.funcs[g as usize].sig != sig {
                        vm.wasm.trap = "null function or function signature mismatch".to_string();
                        status = RUN_TRAP;
                        break;
                    }
                }
                // an import bound to an export of the same instance, or a
                // call_indirect to one of its own functions: a call here
                let mut fg = vm.wasm.funcs[g as usize].clone();
                while fg.inst >= 0 && vm.wasm.funcs[g as usize].idx < vm.wasm.modules[vm.wasm.insts[fg.inst as usize].module as usize].nfimp {
                    g = vm.wasm.insts[fg.inst as usize].fmap[fg.idx as usize];
                    fg = vm.wasm.funcs[g as usize].clone();
                }
                if fg.inst == ii {
                    let f2 = fg.idx - vm.wasm.modules[vm.wasm.insts[i].module as usize].nfimp;
                    let mut e2 = fe[f2 as usize];
                    if e2 < 0 {
                        e2 = compile_fn(&vm.wasm, ii, f2, &mut code, &mut kp, &mut cerr);
                        if e2 < 0 {
                            status = RUN_COMPILE;
                            break;
                        }
                        fe[f2 as usize] = e2;
                    }
                    let nslots = code[(e2 + 2) as usize];
                    if (fr.len() - fr_base) as int > MAX_FRAMES * 3 || base + nslots > MAX_SLOTS {
                        vm.wasm.trap = "Maximum call stack size exceeded".to_string();
                        status = RUN_TRAP;
                        break;
                    }
                    grow_stack(&mut st, base + nslots + 16);
                    let mut k = code[e2 as usize];
                    let nloc = code[(e2 + 1) as usize];
                    while k < nloc {
                        st[base as usize + k as usize] = zero();
                        k += 1;
                    }
                    fr.push(next as int);
                    fr.push(fp as int);
                    fr.push(cur);
                    fp = base as usize;
                    cur = e2;
                    pc = (e2 + 4) as usize;
                    continue;
                }
                // elsewhere: put everything back, call, take it again
                let nslots = code[(cur + 2) as usize];
                let top = fp as int + nslots;
                vm.wasm.insts[i].code = take_i(&mut code);
                vm.wasm.insts[i].kpool = take_d(&mut kp);
                vm.wasm.insts[i].fentry = take_i(&mut fe);
                // the callee's args go above this frame
                let sig = fg.sig;
                let np = vm.wasm.sig_params[sig as usize].len() as int;
                let nr = vm.wasm.sig_results[sig as usize].len() as int;
                let mut j: int = 0;
                grow_stack(&mut st, top + np + nr + 16);
                while j < np {
                    st[(top + j) as usize] = st[(base + j) as usize];
                    j += 1;
                }
                vm.wasm.stack = take_d(&mut st);
                vm.wasm.frames = take_i(&mut fr);
                vm.wasm.gvals = take_d(&mut gv);
                mem_put(vm, mi, &mut mem, grown);
                grown = false;
                let saved = vm.wasm.depth;
                vm.wasm.depth = top + np + nr + 1;
                let s = invoke(vm, g, top);
                vm.wasm.depth = saved;
                code = take_i(&mut vm.wasm.insts[i].code);
                kp = take_d(&mut vm.wasm.insts[i].kpool);
                fe = take_i(&mut vm.wasm.insts[i].fentry);
                st = take_d(&mut vm.wasm.stack);
                fr = take_i(&mut vm.wasm.frames);
                gv = take_d(&mut vm.wasm.gvals);
                mem = mem_take(vm, mi);
                mlen = mem.len() as int;
                if s != RUN_OK {
                    status = s;
                    break;
                }
                j = 0;
                while j < nr {
                    st[(base + j) as usize] = st[(top + j) as usize];
                    j += 1;
                }
                pc = next;
            }
            X_UNREACH => {
                vm.wasm.trap = "unreachable".to_string();
                status = RUN_TRAP;
                break;
            }
            X_MSIZE => {
                st[fp + code[pc + 1] as usize] = of_i(mlen / PAGE);
                pc += 2;
            }
            X_MGROW => {
                let delta = iv(st[fp + code[pc + 2] as usize]);
                let old = mlen / PAGE;
                let mx = vm.wasm.mems[mi as usize].max;
                let lim = if mx >= 0 && mx < MAX_PAGES { mx } else { MAX_PAGES };
                if delta < 0 || old + delta > lim {
                    st[fp + code[pc + 1] as usize] = of_i(-1);
                } else {
                    if delta > 0 {
                        resize_b(&mut mem, (old + delta) * PAGE);
                        mlen = mem.len() as int;
                        grown = true;
                    }
                    st[fp + code[pc + 1] as usize] = of_i(old);
                }
                pc += 3;
            }
            X_MFILL | X_MCOPY => {
                let d = iv(st[fp + code[pc + 1] as usize]);
                let s = iv(st[fp + code[pc + 2] as usize]);
                let n = iv(st[fp + code[pc + 3] as usize]);
                if !in_range(d, n, mlen) || (op == X_MCOPY && !in_range(s, n, mlen)) {
                    vm.wasm.trap = "memory access out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                if n != 0 {
                    if op == X_MFILL {
                        mfill(&mut mem, d, s & 255, n);
                    } else {
                        mcopy(&mut mem, d, s, n);
                    }
                }
                pc += 4;
            }
            X_MINIT => {
                let seg = code[pc + 1] as usize;
                let d = iv(st[fp + code[pc + 2] as usize]);
                let s = iv(st[fp + code[pc + 3] as usize]);
                let n = iv(st[fp + code[pc + 4] as usize]);
                let mdx = vm.wasm.insts[i].module as usize;
                let dl = if vm.wasm.insts[i].data_dropped[seg] { 0 } else { vm.wasm.modules[mdx].datas[seg].len };
                if !in_range(d, n, mlen) || !in_range(s, n, dl) {
                    vm.wasm.trap = "memory access out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                if n != 0 {
                    let from = vm.wasm.modules[mdx].datas[seg].start + s;
                    mcopy_in(&mut mem, d, &vm.wasm.modules[mdx].bytes, from, n);
                }
                pc += 5;
            }
            X_DDROP => {
                let seg = code[pc + 1] as usize;
                vm.wasm.insts[i].data_dropped[seg] = true;
                pc += 2;
            }
            X_TGET => {
                let t = code[pc + 2] as usize;
                let x = iv(st[fp + code[pc + 3] as usize]);
                if !u32lt(x, vm.wasm.tables[t].elems.len() as int) {
                    vm.wasm.trap = "table index is out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                st[fp + code[pc + 1] as usize] = of_i(vm.wasm.tables[t].elems[x as usize]);
                pc += 4;
            }
            X_TSET => {
                let t = code[pc + 1] as usize;
                let x = iv(st[fp + code[pc + 2] as usize]);
                if !u32lt(x, vm.wasm.tables[t].elems.len() as int) {
                    vm.wasm.trap = "table index is out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                vm.wasm.tables[t].elems[x as usize] = iv(st[fp + code[pc + 3] as usize]);
                pc += 4;
            }
            X_TSIZE => {
                let t = code[pc + 2] as usize;
                st[fp + code[pc + 1] as usize] = of_i(vm.wasm.tables[t].elems.len() as int);
                pc += 3;
            }
            X_TGROW => {
                let t = code[pc + 2] as usize;
                let v = iv(st[fp + code[pc + 3] as usize]);
                let n = iv(st[fp + code[pc + 4] as usize]);
                let r = table_grow(&mut vm.wasm, t as int, n, v);
                st[fp + code[pc + 1] as usize] = of_i(r);
                pc += 5;
            }
            X_TFILL => {
                let t = code[pc + 1] as usize;
                let d = iv(st[fp + code[pc + 2] as usize]);
                let v = iv(st[fp + code[pc + 3] as usize]);
                let n = iv(st[fp + code[pc + 4] as usize]);
                if !in_range(d, n, vm.wasm.tables[t].elems.len() as int) {
                    vm.wasm.trap = "table index is out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                let mut k: int = 0;
                while k < n {
                    vm.wasm.tables[t].elems[(d + k) as usize] = v;
                    k += 1;
                }
                pc += 5;
            }
            X_TCOPY => {
                let t1 = code[pc + 1] as usize;
                let t2 = code[pc + 2] as usize;
                let d = iv(st[fp + code[pc + 3] as usize]);
                let s = iv(st[fp + code[pc + 4] as usize]);
                let n = iv(st[fp + code[pc + 5] as usize]);
                if !in_range(d, n, vm.wasm.tables[t1].elems.len() as int) || !in_range(s, n, vm.wasm.tables[t2].elems.len() as int) {
                    vm.wasm.trap = "table index is out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                let mut tmp: Vec<int> = Vec::new();
                let mut k: int = 0;
                while k < n {
                    tmp.push(vm.wasm.tables[t2].elems[(s + k) as usize]);
                    k += 1;
                }
                k = 0;
                while k < n {
                    vm.wasm.tables[t1].elems[(d + k) as usize] = tmp[k as usize];
                    k += 1;
                }
                pc += 6;
            }
            X_TINIT => {
                let seg = code[pc + 1] as usize;
                let t = code[pc + 2] as usize;
                let d = iv(st[fp + code[pc + 3] as usize]);
                let s = iv(st[fp + code[pc + 4] as usize]);
                let n = iv(st[fp + code[pc + 5] as usize]);
                let sl = vm.wasm.insts[i].elems[seg].len() as int;
                if !in_range(d, n, vm.wasm.tables[t].elems.len() as int) || !in_range(s, n, sl) {
                    vm.wasm.trap = "table index is out of bounds".to_string();
                    status = RUN_TRAP;
                    break;
                }
                let mut k: int = 0;
                while k < n {
                    let v = vm.wasm.insts[i].elems[seg][(s + k) as usize] + 1;
                    vm.wasm.tables[t].elems[(d + k) as usize] = v;
                    k += 1;
                }
                pc += 6;
            }
            X_EDROP => {
                let seg = code[pc + 1] as usize;
                vm.wasm.insts[i].elems[seg] = Vec::new();
                pc += 2;
            }
            X_ISNULL => {
                let v = nz(st[fp + code[pc + 2] as usize]);
                st[fp + code[pc + 1] as usize] = of_i(if v { 0 } else { 1 });
                pc += 3;
            }
            X_REFFUNC => {
                st[fp + code[pc + 1] as usize] = of_i(code[pc + 2] + 1);
                pc += 3;
            }
            // the numeric instructions that trap
            365 | 366 | 367 | 368 | 383 | 384 | 385 | 386 => {
                let a = st[fp + code[pc + 2] as usize];
                let b = st[fp + code[pc + 3] as usize];
                let w = op - X_NUM;
                let bad = div_bad(w, a, b);
                if bad != 0 {
                    if bad == 1 {
                        vm.wasm.trap = "divide by zero".to_string();
                    } else {
                        vm.wasm.trap = "divide result unrepresentable".to_string();
                    }
                    status = RUN_TRAP;
                    break;
                }
                let r = match w {
                    0x6D => wx_i32_div_s(a, b),
                    0x6E => wx_i32_div_u(a, b),
                    0x6F => wx_i32_rem_s(a, b),
                    0x70 => wx_i32_rem_u(a, b),
                    0x7F => wx_i64_div_s(a, b),
                    0x80 => wx_i64_div_u(a, b),
                    0x81 => wx_i64_rem_s(a, b),
                    _ => wx_i64_rem_u(a, b),
                };
                st[fp + code[pc + 1] as usize] = r;
                pc += 4;
            }
            424 | 425 | 426 | 427 | 430 | 431 | 432 | 433 => {
                let a = st[fp + code[pc + 2] as usize];
                let w = op - X_NUM;
                let bad = trunc_bad(w, a);
                if bad != 0 {
                    if bad == 1 {
                        vm.wasm.trap = "invalid conversion to integer".to_string();
                    } else {
                        vm.wasm.trap = "integer overflow".to_string();
                    }
                    status = RUN_TRAP;
                    break;
                }
                let r = match w {
                    0xA8 => wx_i32_trunc_f32_s(a),
                    0xA9 => wx_i32_trunc_f32_u(a),
                    0xAA => wx_i32_trunc_f64_s(a),
                    0xAB => wx_i32_trunc_f64_u(a),
                    0xAE => wx_i64_trunc_f32_s(a),
                    0xAF => wx_i64_trunc_f32_u(a),
                    0xB0 => wx_i64_trunc_f64_s(a),
                    _ => wx_i64_trunc_f64_u(a),
                };
                st[fp + code[pc + 1] as usize] = r;
                pc += 3;
            }
                325 => {
                    // i32_eqz
                    st[fp + code[pc + 1] as usize] = wx_i32_eqz(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                326 => {
                    // i32_eq
                    st[fp + code[pc + 1] as usize] = wx_i32_eq(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                327 => {
                    // i32_ne
                    st[fp + code[pc + 1] as usize] = wx_i32_ne(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                328 => {
                    // i32_lt_s
                    st[fp + code[pc + 1] as usize] = wx_i32_lt_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                329 => {
                    // i32_lt_u
                    st[fp + code[pc + 1] as usize] = wx_i32_lt_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                330 => {
                    // i32_gt_s
                    st[fp + code[pc + 1] as usize] = wx_i32_gt_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                331 => {
                    // i32_gt_u
                    st[fp + code[pc + 1] as usize] = wx_i32_gt_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                332 => {
                    // i32_le_s
                    st[fp + code[pc + 1] as usize] = wx_i32_le_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                333 => {
                    // i32_le_u
                    st[fp + code[pc + 1] as usize] = wx_i32_le_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                334 => {
                    // i32_ge_s
                    st[fp + code[pc + 1] as usize] = wx_i32_ge_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                335 => {
                    // i32_ge_u
                    st[fp + code[pc + 1] as usize] = wx_i32_ge_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                336 => {
                    // i64_eqz
                    st[fp + code[pc + 1] as usize] = wx_i64_eqz(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                337 => {
                    // i64_eq
                    st[fp + code[pc + 1] as usize] = wx_i64_eq(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                338 => {
                    // i64_ne
                    st[fp + code[pc + 1] as usize] = wx_i64_ne(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                339 => {
                    // i64_lt_s
                    st[fp + code[pc + 1] as usize] = wx_i64_lt_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                340 => {
                    // i64_lt_u
                    st[fp + code[pc + 1] as usize] = wx_i64_lt_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                341 => {
                    // i64_gt_s
                    st[fp + code[pc + 1] as usize] = wx_i64_gt_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                342 => {
                    // i64_gt_u
                    st[fp + code[pc + 1] as usize] = wx_i64_gt_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                343 => {
                    // i64_le_s
                    st[fp + code[pc + 1] as usize] = wx_i64_le_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                344 => {
                    // i64_le_u
                    st[fp + code[pc + 1] as usize] = wx_i64_le_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                345 => {
                    // i64_ge_s
                    st[fp + code[pc + 1] as usize] = wx_i64_ge_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                346 => {
                    // i64_ge_u
                    st[fp + code[pc + 1] as usize] = wx_i64_ge_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                347 => {
                    // f32_eq
                    st[fp + code[pc + 1] as usize] = wx_f32_eq(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                353 => {
                    // f64_eq
                    st[fp + code[pc + 1] as usize] = wx_f64_eq(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                348 => {
                    // f32_ne
                    st[fp + code[pc + 1] as usize] = wx_f32_ne(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                354 => {
                    // f64_ne
                    st[fp + code[pc + 1] as usize] = wx_f64_ne(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                349 => {
                    // f32_lt
                    st[fp + code[pc + 1] as usize] = wx_f32_lt(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                355 => {
                    // f64_lt
                    st[fp + code[pc + 1] as usize] = wx_f64_lt(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                350 => {
                    // f32_gt
                    st[fp + code[pc + 1] as usize] = wx_f32_gt(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                356 => {
                    // f64_gt
                    st[fp + code[pc + 1] as usize] = wx_f64_gt(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                351 => {
                    // f32_le
                    st[fp + code[pc + 1] as usize] = wx_f32_le(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                357 => {
                    // f64_le
                    st[fp + code[pc + 1] as usize] = wx_f64_le(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                352 => {
                    // f32_ge
                    st[fp + code[pc + 1] as usize] = wx_f32_ge(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                358 => {
                    // f64_ge
                    st[fp + code[pc + 1] as usize] = wx_f64_ge(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                359 => {
                    // i32_clz
                    st[fp + code[pc + 1] as usize] = wx_i32_clz(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                360 => {
                    // i32_ctz
                    st[fp + code[pc + 1] as usize] = wx_i32_ctz(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                361 => {
                    // i32_popcnt
                    st[fp + code[pc + 1] as usize] = wx_i32_popcnt(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                362 => {
                    // i32_add
                    st[fp + code[pc + 1] as usize] = wx_i32_add(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                363 => {
                    // i32_sub
                    st[fp + code[pc + 1] as usize] = wx_i32_sub(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                364 => {
                    // i32_mul
                    st[fp + code[pc + 1] as usize] = wx_i32_mul(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                369 => {
                    // i32_and
                    st[fp + code[pc + 1] as usize] = wx_i32_and(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                370 => {
                    // i32_or
                    st[fp + code[pc + 1] as usize] = wx_i32_or(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                371 => {
                    // i32_xor
                    st[fp + code[pc + 1] as usize] = wx_i32_xor(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                372 => {
                    // i32_shl
                    st[fp + code[pc + 1] as usize] = wx_i32_shl(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                373 => {
                    // i32_shr_s
                    st[fp + code[pc + 1] as usize] = wx_i32_shr_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                374 => {
                    // i32_shr_u
                    st[fp + code[pc + 1] as usize] = wx_i32_shr_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                375 => {
                    // i32_rotl
                    st[fp + code[pc + 1] as usize] = wx_i32_rotl(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                376 => {
                    // i32_rotr
                    st[fp + code[pc + 1] as usize] = wx_i32_rotr(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                377 => {
                    // i64_clz
                    st[fp + code[pc + 1] as usize] = wx_i64_clz(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                378 => {
                    // i64_ctz
                    st[fp + code[pc + 1] as usize] = wx_i64_ctz(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                379 => {
                    // i64_popcnt
                    st[fp + code[pc + 1] as usize] = wx_i64_popcnt(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                380 => {
                    // i64_add
                    st[fp + code[pc + 1] as usize] = wx_i64_add(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                381 => {
                    // i64_sub
                    st[fp + code[pc + 1] as usize] = wx_i64_sub(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                382 => {
                    // i64_mul
                    st[fp + code[pc + 1] as usize] = wx_i64_mul(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                387 => {
                    // i64_and
                    st[fp + code[pc + 1] as usize] = wx_i64_and(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                388 => {
                    // i64_or
                    st[fp + code[pc + 1] as usize] = wx_i64_or(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                389 => {
                    // i64_xor
                    st[fp + code[pc + 1] as usize] = wx_i64_xor(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                390 => {
                    // i64_shl
                    st[fp + code[pc + 1] as usize] = wx_i64_shl(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                391 => {
                    // i64_shr_s
                    st[fp + code[pc + 1] as usize] = wx_i64_shr_s(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                392 => {
                    // i64_shr_u
                    st[fp + code[pc + 1] as usize] = wx_i64_shr_u(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                393 => {
                    // i64_rotl
                    st[fp + code[pc + 1] as usize] = wx_i64_rotl(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                394 => {
                    // i64_rotr
                    st[fp + code[pc + 1] as usize] = wx_i64_rotr(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                395 => {
                    // f32_abs
                    st[fp + code[pc + 1] as usize] = wx_f32_abs(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                396 => {
                    // f32_neg
                    st[fp + code[pc + 1] as usize] = wx_f32_neg(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                397 => {
                    // f32_ceil
                    st[fp + code[pc + 1] as usize] = wx_f32_ceil(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                398 => {
                    // f32_floor
                    st[fp + code[pc + 1] as usize] = wx_f32_floor(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                399 => {
                    // f32_trunc
                    st[fp + code[pc + 1] as usize] = wx_f32_trunc(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                400 => {
                    // f32_nearest
                    st[fp + code[pc + 1] as usize] = wx_f32_nearest(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                401 => {
                    // f32_sqrt
                    st[fp + code[pc + 1] as usize] = wx_f32_sqrt(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                402 => {
                    // f32_add
                    st[fp + code[pc + 1] as usize] = wx_f32_add(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                403 => {
                    // f32_sub
                    st[fp + code[pc + 1] as usize] = wx_f32_sub(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                404 => {
                    // f32_mul
                    st[fp + code[pc + 1] as usize] = wx_f32_mul(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                405 => {
                    // f32_div
                    st[fp + code[pc + 1] as usize] = wx_f32_div(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                406 => {
                    // f32_min
                    st[fp + code[pc + 1] as usize] = wx_f32_min(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                407 => {
                    // f32_max
                    st[fp + code[pc + 1] as usize] = wx_f32_max(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                408 => {
                    // f32_copysign
                    st[fp + code[pc + 1] as usize] = wx_f32_copysign(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                409 => {
                    // f64_abs
                    st[fp + code[pc + 1] as usize] = wx_f64_abs(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                410 => {
                    // f64_neg
                    st[fp + code[pc + 1] as usize] = wx_f64_neg(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                411 => {
                    // f64_ceil
                    st[fp + code[pc + 1] as usize] = wx_f64_ceil(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                412 => {
                    // f64_floor
                    st[fp + code[pc + 1] as usize] = wx_f64_floor(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                413 => {
                    // f64_trunc
                    st[fp + code[pc + 1] as usize] = wx_f64_trunc(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                414 => {
                    // f64_nearest
                    st[fp + code[pc + 1] as usize] = wx_f64_nearest(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                415 => {
                    // f64_sqrt
                    st[fp + code[pc + 1] as usize] = wx_f64_sqrt(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                416 => {
                    // f64_add
                    st[fp + code[pc + 1] as usize] = wx_f64_add(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                417 => {
                    // f64_sub
                    st[fp + code[pc + 1] as usize] = wx_f64_sub(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                418 => {
                    // f64_mul
                    st[fp + code[pc + 1] as usize] = wx_f64_mul(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                419 => {
                    // f64_div
                    st[fp + code[pc + 1] as usize] = wx_f64_div(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                420 => {
                    // f64_min
                    st[fp + code[pc + 1] as usize] = wx_f64_min(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                421 => {
                    // f64_max
                    st[fp + code[pc + 1] as usize] = wx_f64_max(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                422 => {
                    // f64_copysign
                    st[fp + code[pc + 1] as usize] = wx_f64_copysign(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);
                    pc += 4;
                }
                423 => {
                    // i32_wrap_i64
                    st[fp + code[pc + 1] as usize] = wx_i32_wrap_i64(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                428 => {
                    // i64_extend_i32_s
                    st[fp + code[pc + 1] as usize] = wx_i64_extend_i32_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                429 => {
                    // i64_extend_i32_u
                    st[fp + code[pc + 1] as usize] = wx_i64_extend_i32_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                434 => {
                    // f32_convert_i32_s
                    st[fp + code[pc + 1] as usize] = wx_f32_convert_i32_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                435 => {
                    // f32_convert_i32_u
                    st[fp + code[pc + 1] as usize] = wx_f32_convert_i32_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                436 => {
                    // f32_convert_i64_s
                    st[fp + code[pc + 1] as usize] = wx_f32_convert_i64_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                437 => {
                    // f32_convert_i64_u
                    st[fp + code[pc + 1] as usize] = wx_f32_convert_i64_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                438 => {
                    // f32_demote_f64
                    st[fp + code[pc + 1] as usize] = wx_f32_demote_f64(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                439 => {
                    // f64_convert_i32_s
                    st[fp + code[pc + 1] as usize] = wx_f64_convert_i32_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                440 => {
                    // f64_convert_i32_u
                    st[fp + code[pc + 1] as usize] = wx_f64_convert_i32_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                441 => {
                    // f64_convert_i64_s
                    st[fp + code[pc + 1] as usize] = wx_f64_convert_i64_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                442 => {
                    // f64_convert_i64_u
                    st[fp + code[pc + 1] as usize] = wx_f64_convert_i64_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                443 => {
                    // f64_promote_f32
                    st[fp + code[pc + 1] as usize] = wx_f64_promote_f32(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                448 => {
                    // i32_extend8_s
                    st[fp + code[pc + 1] as usize] = wx_i32_extend8_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                449 => {
                    // i32_extend16_s
                    st[fp + code[pc + 1] as usize] = wx_i32_extend16_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                450 => {
                    // i64_extend8_s
                    st[fp + code[pc + 1] as usize] = wx_i64_extend8_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                451 => {
                    // i64_extend16_s
                    st[fp + code[pc + 1] as usize] = wx_i64_extend16_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                452 => {
                    // i64_extend32_s
                    st[fp + code[pc + 1] as usize] = wx_i64_extend32_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                600 => {
                    // i32_trunc_sat_f32_s
                    st[fp + code[pc + 1] as usize] = wx_i32_trunc_sat_f32_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                601 => {
                    // i32_trunc_sat_f32_u
                    st[fp + code[pc + 1] as usize] = wx_i32_trunc_sat_f32_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                602 => {
                    // i32_trunc_sat_f64_s
                    st[fp + code[pc + 1] as usize] = wx_i32_trunc_sat_f64_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                603 => {
                    // i32_trunc_sat_f64_u
                    st[fp + code[pc + 1] as usize] = wx_i32_trunc_sat_f64_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                604 => {
                    // i64_trunc_sat_f32_s
                    st[fp + code[pc + 1] as usize] = wx_i64_trunc_sat_f32_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                605 => {
                    // i64_trunc_sat_f32_u
                    st[fp + code[pc + 1] as usize] = wx_i64_trunc_sat_f32_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                606 => {
                    // i64_trunc_sat_f64_s
                    st[fp + code[pc + 1] as usize] = wx_i64_trunc_sat_f64_s(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
                607 => {
                    // i64_trunc_sat_f64_u
                    st[fp + code[pc + 1] as usize] = wx_i64_trunc_sat_f64_u(st[fp + code[pc + 2] as usize]);
                    pc += 3;
                }
            _ => {
                vm.wasm.trap = format!("bad instruction {}", op);
                status = RUN_TRAP;
                break;
            }
        }
    }
    if status == RUN_COMPILE && !cerr.is_empty() {
        vm.wasm.trap = cerr[0].clone();
    }
    // unwind this run's frames
    fr.truncate(fr_base);
    vm.wasm.insts[i].code = take_i(&mut code);
    vm.wasm.insts[i].kpool = take_d(&mut kp);
    vm.wasm.insts[i].fentry = take_i(&mut fe);
    vm.wasm.stack = take_d(&mut st);
    vm.wasm.frames = take_i(&mut fr);
    vm.wasm.gvals = take_d(&mut gv);
    mem_put(vm, mi, &mut mem, grown);
    status
}

fn table_grow(store: &mut WStore, t: int, n: int, v: int) -> int {
    let old = store.tables[t as usize].elems.len() as int;
    let mx = store.tables[t as usize].max;
    let lim = if mx >= 0 && mx < 10000000 { mx } else { 10000000 };
    if n < 0 || old + n > lim {
        return -1;
    }
    let mut k: int = 0;
    while k < n {
        store.tables[t as usize].elems.push(v);
        k += 1;
    }
    old
}

// ---------------------------------------------------------------- values

/// A wasm value (bits) of type `t` as a script value.
fn to_js(vm: &mut Vm, bits: double, t: int) -> Val {
    if t == T_I32 {
        return Val::Num(num_i32(bits));
    }
    if t == T_F64 {
        return Val::Num(bits);
    }
    if t == T_F32 {
        return Val::Num(num_f32(bits));
    }
    if t == T_I64 {
        let s = i64_text(bits);
        return vm.bigint_val(&s);
    }
    let r = iv(bits);
    if r == 0 {
        return Val::Null();
    }
    if t == T_FUNCREF {
        return func_obj(vm, r - 1);
    }
    keep_val(vm, r - 1)
}

/// A script value as a wasm value (bits) of type `t` (ToWebAssemblyValue);
/// a TypeError thrown when it cannot be one.
fn from_js(vm: &mut Vm, v: &Val, t: int) -> double {
    if t == T_I32 {
        let n = vm.to_number(v);
        return of_i(crate::num::to_int32(n));
    }
    if t == T_F64 {
        let n = vm.to_number(v);
        return n;
    }
    if t == T_F32 {
        let n = vm.to_number(v);
        return f32_of(n);
    }
    if t == T_I64 {
        let b = vm.to_bigint(v);
        if vm.throwing {
            return zero();
        }
        let s = vm.big_text(&b);
        let w = crate::bigint::as_int_n(64, &s);
        return i64_parse(&w);
    }
    if v.is_null() {
        return zero();
    }
    if t == T_FUNCREF {
        let g = func_of(vm, v);
        if g < 0 {
            vm.throw_type("type incompatibility when transforming from/to JS");
            return zero();
        }
        return of_i(g + 1);
    }
    let slot = keep_put(vm, *v);
    of_i(slot + 1)
}

/// The store function a script value is (an exported function), -1 none.
fn func_of(vm: &Vm, v: &Val) -> int {
    let o = obj_of(v);
    if o < 0 || vm.objs[o as usize].class != C_NATIVE || vm.objs[o as usize].func as int != NF_WASM_FN {
        return -1;
    }
    vm.objs[o as usize].pos as int
}

/// The script function of store function `g` (made once).
fn func_obj(vm: &mut Vm, g: int) -> Val {
    let slot = vm.wasm.funcs[g as usize].obj;
    if slot >= 0 {
        return keep_val(vm, slot);
    }
    let f = vm.wasm.funcs[g as usize].clone();
    if f.inst < 0 {
        // a host function: itself
        return keep_val(vm, f.host);
    }
    let np = vm.wasm.sig_params[f.sig as usize].len() as int;
    let name = format!("{}", f.idx);
    let o = vm.native_fn(&name, NF_WASM_FN, np);
    vm.objs[o as usize].pos = g as i32;
    let s = keep_put(vm, Val::Obj(o));
    vm.wasm.funcs[g as usize].obj = s;
    Val::Obj(o)
}

/// Calls exported function `g` from a script.
fn call_export(vm: &mut Vm, g: int, args: &Vec<Val>) -> Val {
    let sig = vm.wasm.funcs[g as usize].sig;
    let params = vm.wasm.sig_params[sig as usize].clone();
    let results = vm.wasm.sig_results[sig as usize].clone();
    let mut bits: Vec<double> = Vec::new();
    let mut i: usize = 0;
    while i < params.len() {
        let a = if i < args.len() { args[i] } else { Val::Undef() };
        let b = from_js(vm, &a, params[i]);
        if vm.throwing {
            return Val::Undef();
        }
        bits.push(b);
        i += 1;
    }
    // above every frame in use (a host function calling wasm again)
    let at = vm.wasm.depth;
    let mut st = take_d(&mut vm.wasm.stack);
    grow_stack(&mut st, at + (params.len() as int) + (results.len() as int) + 16);
    i = 0;
    while i < bits.len() {
        st[at as usize + i] = bits[i];
        i += 1;
    }
    vm.wasm.stack = take_d(&mut st);
    let saved = vm.wasm.depth;
    vm.wasm.depth = at + (params.len() as int) + (results.len() as int) + 1;
    let s = invoke(vm, g, at);
    vm.wasm.depth = saved;
    if s == RUN_THROW {
        return Val::Undef();
    }
    if s != RUN_OK {
        let msg = vm.wasm.trap.clone();
        throw_wasm(vm, if s == RUN_COMPILE { 0 } else { 2 }, &msg);
        return Val::Undef();
    }
    if results.is_empty() {
        return Val::Undef();
    }
    if results.len() == 1 {
        let b = vm.wasm.stack[at as usize];
        return to_js(vm, b, results[0]);
    }
    let mut out: Vec<Val> = Vec::new();
    i = 0;
    while i < results.len() {
        let b = vm.wasm.stack[at as usize + i];
        let v = to_js(vm, b, results[i]);
        vm.temp_roots.push(v);
        out.push(v);
        i += 1;
    }
    let keep_n = vm.temp_roots.len() - out.len();
    vm.temp_roots.truncate(keep_n);
    Val::Obj(vm.new_array(out))
}

/// Throws a CompileError (0), LinkError (1) or RuntimeError (2).
fn throw_wasm(vm: &mut Vm, kind: int, msg: &str) {
    if msg == "Maximum call stack size exceeded" {
        vm.throw_range(msg);
        return;
    }
    let p = if kind == 0 { vm.wasm.compile_error } else if kind == 1 { vm.wasm.link_error } else { vm.wasm.runtime_error };
    let e = vm.new_error(p, msg);
    vm.throw_val(Val::Obj(e));
}

// ---------------------------------------------------------------- instances

/// The value of constant expression `at` of module `m` for instance `ii`
/// (its globals and functions mapped already): bits.
fn eval_const(store: &WStore, m: &WModule, fmap: &Vec<int>, gmap: &Vec<int>, at: int) -> double {
    let b = &m.bytes;
    let mut r = Rd { p: at, end: b.len() as int, bad: false };
    let mut stk: Vec<double> = Vec::new();
    loop {
        let op = r.byte(b);
        if r.bad || op == 0x0B {
            break;
        }
        if op == 0x41 {
            let x = r.s32(b);
            stk.push(of_i(x));
        } else if op == 0x42 {
            stk.push(r.s64(b));
        } else if op == 0x43 {
            stk.push(r.f32(b));
        } else if op == 0x44 {
            stk.push(r.f64(b));
        } else if op == 0x23 {
            let g = r.u32(b);
            if g >= 0 && (g as usize) < gmap.len() {
                stk.push(store.gvals[gmap[g as usize] as usize]);
            } else {
                stk.push(zero());
            }
        } else if op == 0xD0 {
            r.byte(b);
            stk.push(zero());
        } else if op == 0xD2 {
            let f = r.u32(b);
            let g = if f >= 0 && (f as usize) < fmap.len() { fmap[f as usize] } else { -1 };
            stk.push(of_i(g + 1));
        } else if stk.len() >= 2 {
            let y = stk.pop().unwrap();
            let x = stk.pop().unwrap();
            let v = match op {
                0x6A => wx_i32_add(x, y),
                0x6B => wx_i32_sub(x, y),
                0x6C => wx_i32_mul(x, y),
                0x7C => wx_i64_add(x, y),
                0x7D => wx_i64_sub(x, y),
                _ => wx_i64_mul(x, y),
            };
            stk.push(v);
        }
    }
    if stk.is_empty() {
        zero()
    } else {
        stk[stk.len() - 1]
    }
}

fn link_err(vm: &mut Vm, imp: &WImport, what: &str) -> Val {
    let msg = format!("WebAssembly.Instance(): Import \"{}\" \"{}\": {}", imp.module, imp.name, what);
    throw_wasm(vm, 1, &msg);
    Val::Undef()
}

/// Instantiates module `mdx` with `vals`, one per import (a function, or
/// a memory / table / global index of the store): the instance's index.
fn instantiate(vm: &mut Vm, mdx: int, vals: &Vec<Val>) -> Val {
    let nimp = vm.wasm.modules[mdx as usize].imports.len();
    if vals.len() < nimp {
        throw_wasm(vm, 1, "missing imports");
        return Val::Undef();
    }
    let ii = vm.wasm.insts.len() as int;
    let mut fmap: Vec<int> = Vec::new();
    let mut gmap: Vec<int> = Vec::new();
    let mut tmap: Vec<int> = Vec::new();
    let mut mem: int = -1;
    let mut k: usize = 0;
    while k < nimp {
        let imp = vm.wasm.modules[mdx as usize].imports[k].clone();
        let v = vals[k];
        if imp.kind == 0 {
            let sig = vm.wasm.modules[mdx as usize].sigs[imp.idx as usize];
            let g = func_of(vm, &v);
            if g >= 0 {
                if vm.wasm.funcs[g as usize].sig != sig {
                    return link_err(vm, &imp, "imported function does not match the expected type");
                }
                fmap.push(g);
            } else {
                if !vm.is_callable(&v) {
                    return link_err(vm, &imp, "function import requires a callable");
                }
                let slot = keep_put(vm, v);
                let g2 = vm.wasm.funcs.len() as int;
                vm.wasm.funcs.push(WFunc { inst: -1, idx: -1, sig: sig, host: slot, obj: -1 });
                fmap.push(g2);
            }
        } else if imp.kind == 1 {
            let t = if let Some(n) = v.as_num() { n as int } else { -1 };
            if t < 0 || t as usize >= vm.wasm.tables.len() {
                return link_err(vm, &imp, "table import requires a WebAssembly.Table");
            }
            let tb = &vm.wasm.tables[t as usize];
            let size = tb.elems.len() as int;
            if tb.reftype != imp.idx || size < imp.min || (imp.max >= 0 && (tb.max < 0 || tb.max > imp.max)) {
                return link_err(vm, &imp, "table import has an incompatible type or size");
            }
            tmap.push(t);
        } else if imp.kind == 2 {
            let mi = if let Some(n) = v.as_num() { n as int } else { -1 };
            if mi < 0 || mi as usize >= vm.wasm.mems.len() {
                return link_err(vm, &imp, "memory import must be a WebAssembly.Memory object");
            }
            let b = mem_buf(vm, mi);
            let pages = vm.buf_size(b) / PAGE;
            let mx = vm.wasm.mems[mi as usize].max;
            if pages < imp.min {
                return link_err(vm, &imp, "memory import has a smaller initial size than required");
            }
            if imp.max >= 0 && (mx < 0 || mx > imp.max) {
                return link_err(vm, &imp, "memory import has a larger maximum size than allowed");
            }
            mem = mi;
        } else {
            let gi = if let Some(n) = v.as_num() { n as int } else { -1 };
            if gi < 0 || gi as usize >= vm.wasm.gvals.len() {
                return link_err(vm, &imp, "global import must be a number, valid Wasm reference, or WebAssembly.Global object");
            }
            if vm.wasm.gtypes[gi as usize] != imp.idx || vm.wasm.gmuts[gi as usize] != imp.mutable {
                return link_err(vm, &imp, "imported global does not match the expected type or mutability");
            }
            gmap.push(gi);
        }
        k += 1;
    }
    // the defined functions
    let nf = vm.wasm.modules[mdx as usize].ftypes.len();
    let nfimp = vm.wasm.modules[mdx as usize].nfimp as usize;
    k = nfimp;
    while k < nf {
        let sig = vm.wasm.modules[mdx as usize].sigs[vm.wasm.modules[mdx as usize].ftypes[k] as usize];
        let g = vm.wasm.funcs.len() as int;
        vm.wasm.funcs.push(WFunc { inst: ii, idx: k as int, sig: sig, host: -1, obj: -1 });
        fmap.push(g);
        k += 1;
    }
    // globals
    let ng = vm.wasm.modules[mdx as usize].gtypes.len();
    k = vm.wasm.modules[mdx as usize].ngimp as usize;
    while k < ng {
        let at = vm.wasm.modules[mdx as usize].ginit[k];
        let v = eval_const(&vm.wasm, &vm.wasm.modules[mdx as usize], &fmap, &gmap, at);
        let t = vm.wasm.modules[mdx as usize].gtypes[k];
        let mu = vm.wasm.modules[mdx as usize].gmut[k];
        let c = vm.wasm.gvals.len() as int;
        vm.wasm.gvals.push(v);
        vm.wasm.gtypes.push(t);
        vm.wasm.gmuts.push(mu);
        gmap.push(c);
        k += 1;
    }
    // tables
    let nt = vm.wasm.modules[mdx as usize].ttypes.len();
    k = vm.wasm.modules[mdx as usize].ntimp as usize;
    while k < nt {
        let min = vm.wasm.modules[mdx as usize].tmin[k];
        if min > 10000000 {
            throw_wasm(vm, 2, "table size is too large");
            return Val::Undef();
        }
        let tb = WTable { elems: vec![0; min as usize], max: vm.wasm.modules[mdx as usize].tmax[k], reftype: vm.wasm.modules[mdx as usize].ttypes[k] };
        tmap.push(vm.wasm.tables.len() as int);
        vm.wasm.tables.push(tb);
        k += 1;
    }
    // memory
    if vm.wasm.modules[mdx as usize].mem_kind == 0 {
        let min = vm.wasm.modules[mdx as usize].mem_min;
        let max = vm.wasm.modules[mdx as usize].mem_max;
        if min > MAX_PAGES {
            throw_wasm(vm, 2, "could not allocate memory");
            return Val::Undef();
        }
        mem = new_memory(vm, min, max);
    }
    // element segments
    let ne = vm.wasm.modules[mdx as usize].elems.len();
    let mut segs: Vec<Vec<int>> = Vec::new();
    k = 0;
    while k < ne {
        let el = vm.wasm.modules[mdx as usize].elems[k].clone();
        let mut items: Vec<int> = Vec::new();
        for f in el.funcs.iter() {
            items.push(fmap[*f as usize]);
        }
        for at in el.exprs.iter() {
            let v = eval_const(&vm.wasm, &vm.wasm.modules[mdx as usize], &fmap, &gmap, *at);
            items.push(iv(v) - 1);
        }
        segs.push(items);
        k += 1;
    }
    let nd = vm.wasm.modules[mdx as usize].datas.len();
    vm.wasm.insts.push(WInst { module: mdx, fmap: fmap, gmap: gmap, tmap: tmap, mem: mem, code: Vec::new(), kpool: Vec::new(), fentry: vec![-1; nf - nfimp], data_dropped: vec![false; nd], elems: segs, exports_obj: -1 });
    // active segments, in order; a failure traps (RuntimeError)
    k = 0;
    while k < ne {
        let el = vm.wasm.modules[mdx as usize].elems[k].clone();
        if el.mode == 0 {
            let off = iv(eval_const(&vm.wasm, &vm.wasm.modules[mdx as usize], &vm.wasm.insts[ii as usize].fmap, &vm.wasm.insts[ii as usize].gmap, el.offset));
            let t = vm.wasm.insts[ii as usize].tmap[el.table as usize] as usize;
            let items = vm.wasm.insts[ii as usize].elems[k].clone();
            let n = items.len() as int;
            if !in_range(off, n, vm.wasm.tables[t].elems.len() as int) {
                throw_wasm(vm, 2, "table index is out of bounds");
                return Val::Undef();
            }
            let mut j: int = 0;
            while j < n {
                vm.wasm.tables[t].elems[(off + j) as usize] = items[j as usize] + 1;
                j += 1;
            }
        }
        if el.mode != 1 {
            vm.wasm.insts[ii as usize].elems[k] = Vec::new();
        }
        k += 1;
    }
    k = 0;
    while k < nd {
        let d = vm.wasm.modules[mdx as usize].datas[k].clone();
        if d.mode == 0 {
            let off = iv(eval_const(&vm.wasm, &vm.wasm.modules[mdx as usize], &vm.wasm.insts[ii as usize].fmap, &vm.wasm.insts[ii as usize].gmap, d.offset));
            let mut bytes = mem_take(vm, mem);
            let ok = in_range(off, d.len, bytes.len() as int);
            if ok && d.len > 0 {
                mcopy_in(&mut bytes, off, &vm.wasm.modules[mdx as usize].bytes, d.start, d.len);
            }
            mem_put(vm, mem, &mut bytes, false);
            if !ok {
                throw_wasm(vm, 2, "data segment is out of bounds");
                return Val::Undef();
            }
            vm.wasm.insts[ii as usize].data_dropped[k] = true;
        }
        k += 1;
    }
    let start = vm.wasm.modules[mdx as usize].start;
    if start >= 0 {
        let g = vm.wasm.insts[ii as usize].fmap[start as usize];
        call_export(vm, g, &Vec::new());
        if vm.throwing {
            return Val::Undef();
        }
    }
    Val::Num(ii as double)
}

fn new_memory(vm: &mut Vm, min: int, max: int) -> int {
    let bytes: Vec<u8> = vec![0u8; (min * PAGE) as usize];
    let b = new_buffer(vm, bytes);
    let slot = keep_put(vm, Val::Obj(b));
    vm.wasm.mems.push(WMem { buf_slot: slot, max: max, shared: false });
    (vm.wasm.mems.len() as int) - 1
}

/// The bytes of a Uint8Array
fn bytes_of(vm: &mut Vm, v: &Val) -> Vec<u8> {
    let t = obj_of(v);
    if t < 0 || vm.objs[t as usize].class != C_TYPED || vm.ta_out_of_bounds(t) {
        return Vec::new();
    }
    let b = vm.objs[t as usize].env as int;
    vm.buf_to_bytes(b);
    let from = vm.objs[t as usize].func as int;
    let n = vm.ta_length(t);
    let c = vm.objs[b as usize].cold as usize;
    let mut out: Vec<u8> = vec![0u8; n as usize];
    mcopy_in(&mut out, 0, &vm.colds[c].bytes, from, n);
    out
}

fn kind_name(k: int) -> &'static str {
    if k == 0 {
        "function"
    } else if k == 1 {
        "table"
    } else if k == 2 {
        "memory"
    } else {
        "global"
    }
}

fn type_name(t: int) -> &'static str {
    if t == T_I32 {
        "i32"
    } else if t == T_I64 {
        "i64"
    } else if t == T_F32 {
        "f32"
    } else if t == T_F64 {
        "f64"
    } else if t == T_FUNCREF {
        "anyfunc"
    } else if t == T_EXTERNREF {
        "externref"
    } else {
        "v128"
    }
}

fn type_code(s: &str) -> int {
    if s == "i32" {
        T_I32
    } else if s == "i64" {
        T_I64
    } else if s == "f32" {
        T_F32
    } else if s == "f64" {
        T_F64
    } else if s == "anyfunc" || s == "funcref" {
        T_FUNCREF
    } else if s == "externref" {
        T_EXTERNREF
    } else {
        -1
    }
}

fn arg(args: &Vec<Val>, i: usize) -> Val {
    if i < args.len() {
        args[i]
    } else {
        Val::Undef()
    }
}

fn arg_int(vm: &mut Vm, args: &Vec<Val>, i: usize) -> int {
    let v = arg(args, i);
    let n = vm.to_number(&v);
    if n != n {
        0
    } else {
        n as int
    }
}

fn str_arg(vm: &mut Vm, args: &Vec<Val>, i: usize) -> String {
    let v = arg(args, i);
    let s = vm.to_str(&v);
    s.as_str().to_string()
}

/// `__wasm(op, …)` and exported function calls.
pub fn native(vm: &mut Vm, id: int, fobj: int, args: &Vec<Val>) -> Val {
    if id == NF_WASM_FN {
        let g = vm.objs[fobj as usize].pos as int;
        return call_export(vm, g, args);
    }
    let op = arg_int(vm, args, 0);
    match op {
        99 => Val::Bool(true),
        0 => {
            // init(CompileError.prototype, LinkError.prototype, RuntimeError.prototype, ArrayBuffer.prototype)
            if vm.wasm.keep < 0 {
                let a = vm.new_array(Vec::new());
                vm.roots.push(a);
                vm.wasm.keep = a;
            }
            vm.wasm.compile_error = obj_of(&arg(args, 1));
            vm.wasm.link_error = obj_of(&arg(args, 2));
            vm.wasm.runtime_error = obj_of(&arg(args, 3));
            vm.wasm_ab_proto = obj_of(&arg(args, 4));
            Val::Undef()
        }
        1 | 2 => {
            // compile(u8) -> module index (throws CompileError); validate(u8) -> bool
            let bytes = bytes_of(vm, &arg(args, 1));
            let m = decode(&mut vm.wasm, bytes);
            if op == 2 {
                if m >= 0 {
                    // validate the bodies too
                    let ok = validate_bodies(vm, m);
                    vm.wasm.modules.pop();
                    return Val::Bool(ok);
                }
                return Val::Bool(false);
            }
            if m < 0 {
                let msg = format!("WebAssembly.Module(): {}", vm.wasm.trap);
                throw_wasm(vm, 0, &msg);
                return Val::Undef();
            }
            Val::Num(m as double)
        }
        3 => {
            // imports(m) -> [[module, name, kind], …]
            let m = arg_int(vm, args, 1);
            let imps = vm.wasm.modules[m as usize].imports.clone();
            let mut out: Vec<Val> = Vec::new();
            for imp in imps.iter() {
                let a = vm.string_val(imp.module.clone());
                let b = vm.string_val(imp.name.clone());
                let c = vm.str_val(kind_name(imp.kind));
                let t = vm.str_val(if imp.kind == 1 || imp.kind == 3 { type_name(imp.idx) } else { "" });
                let mu = Val::Bool(imp.mutable);
                let e = vm.new_array(vec![a, b, c, t, mu]);
                vm.temp_roots.push(Val::Obj(e));
                out.push(Val::Obj(e));
            }
            let keep_n = vm.temp_roots.len() - out.len();
            vm.temp_roots.truncate(keep_n);
            Val::Obj(vm.new_array(out))
        }
        4 => {
            // exports(m) -> [[name, kind], …]
            let m = arg_int(vm, args, 1);
            let exps = vm.wasm.modules[m as usize].exports.clone();
            let mut out: Vec<Val> = Vec::new();
            for e in exps.iter() {
                let a = vm.string_val(e.name.clone());
                let c = vm.str_val(kind_name(e.kind));
                let x = vm.new_array(vec![a, c]);
                vm.temp_roots.push(Val::Obj(x));
                out.push(Val::Obj(x));
            }
            let keep_n = vm.temp_roots.len() - out.len();
            vm.temp_roots.truncate(keep_n);
            Val::Obj(vm.new_array(out))
        }
        5 => {
            // customSections(m, name) -> [ArrayBuffer, …]
            let m = arg_int(vm, args, 1);
            let name = str_arg(vm, args, 2);
            let mut out: Vec<Val> = Vec::new();
            let n = vm.wasm.modules[m as usize].cnames.len();
            let mut i: usize = 0;
            while i < n {
                if vm.wasm.modules[m as usize].cnames[i] == name {
                    let at = vm.wasm.modules[m as usize].cat[i];
                    let len = vm.wasm.modules[m as usize].clen[i];
                    let mut bytes: Vec<u8> = vec![0u8; len as usize];
                    mcopy_in(&mut bytes, 0, &vm.wasm.modules[m as usize].bytes, at, len);
                    let b = new_buffer(vm, bytes);
                    vm.temp_roots.push(Val::Obj(b));
                    out.push(Val::Obj(b));
                }
                i += 1;
            }
            let keep_n = vm.temp_roots.len() - out.len();
            vm.temp_roots.truncate(keep_n);
            Val::Obj(vm.new_array(out))
        }
        6 => {
            // instantiate(m, [import values]) -> instance index
            let m = arg_int(vm, args, 1);
            let list = arg(args, 2);
            let vals = iter_list(vm, &list);
            if vm.throwing {
                return Val::Undef();
            }
            instantiate(vm, m, &vals)
        }
        7 => {
            // exportValue(instance, i): a function, or [kind, index] of a
            // memory / table / global
            let ii = arg_int(vm, args, 1);
            let k = arg_int(vm, args, 2);
            let mdx = vm.wasm.insts[ii as usize].module;
            let e = vm.wasm.modules[mdx as usize].exports[k as usize].clone();
            if e.kind == 0 {
                let g = vm.wasm.insts[ii as usize].fmap[e.idx as usize];
                return func_obj(vm, g);
            }
            let idx = if e.kind == 1 { vm.wasm.insts[ii as usize].tmap[e.idx as usize] } else if e.kind == 2 { vm.wasm.insts[ii as usize].mem } else { vm.wasm.insts[ii as usize].gmap[e.idx as usize] };
            Val::Num(idx as double)
        }
        10 => {
            // memNew(initial, maximum or -1, shared)
            let min = arg_int(vm, args, 1);
            let max = arg_int(vm, args, 2);
            if min > MAX_PAGES {
                vm.throw_range("WebAssembly.Memory(): could not allocate memory");
                return Val::Undef();
            }
            let mi = new_memory(vm, min, max);
            Val::Num(mi as double)
        }
        11 => {
            let mi = arg_int(vm, args, 1);
            Val::Obj(mem_buf(vm, mi))
        }
        12 => {
            // memGrow(m, delta) -> old pages, -1 when it cannot
            let mi = arg_int(vm, args, 1);
            let delta = arg_int(vm, args, 2);
            let mut bytes = mem_take(vm, mi);
            let old = (bytes.len() as int) / PAGE;
            let mx = vm.wasm.mems[mi as usize].max;
            let lim = if mx >= 0 && mx < MAX_PAGES { mx } else { MAX_PAGES };
            if delta < 0 || old + delta > lim {
                mem_put(vm, mi, &mut bytes, false);
                return Val::Num(-1.0);
            }
            resize_b(&mut bytes, (old + delta) * PAGE);
            // grow(0) detaches the buffer too
            mem_put(vm, mi, &mut bytes, true);
            Val::Num(old as double)
        }
        13 => {
            // memMax(m)
            let mi = arg_int(vm, args, 1);
            Val::Num(vm.wasm.mems[mi as usize].max as double)
        }
        20 => {
            // tableNew(type, initial, maximum or -1, init value)
            let t = type_code(&str_arg(vm, args, 1));
            let min = arg_int(vm, args, 2);
            let max = arg_int(vm, args, 3);
            if t != T_FUNCREF && t != T_EXTERNREF {
                vm.throw_type("WebAssembly.Table(): Descriptor property 'element' must be a WebAssembly reference type");
                return Val::Undef();
            }
            if min > 10000000 {
                vm.throw_range("WebAssembly.Table(): initial size is too large");
                return Val::Undef();
            }
            let init = arg(args, 4);
            let v = if init.is_undef() { zero() } else { from_js(vm, &init, t) };
            if vm.throwing {
                return Val::Undef();
            }
            let x = iv(v);
            vm.wasm.tables.push(WTable { elems: vec![x; min as usize], max: max, reftype: t });
            Val::Num((vm.wasm.tables.len() - 1) as double)
        }
        21 => {
            // tableGet(t, i)
            let t = arg_int(vm, args, 1) as usize;
            let i = arg_int(vm, args, 2);
            if i < 0 || i >= vm.wasm.tables[t].elems.len() as int {
                vm.throw_range("WebAssembly.Table.get(): invalid address");
                return Val::Undef();
            }
            let x = vm.wasm.tables[t].elems[i as usize];
            let rt = vm.wasm.tables[t].reftype;
            to_js(vm, of_i(x), rt)
        }
        22 => {
            // tableSet(t, i, v)
            let t = arg_int(vm, args, 1) as usize;
            let i = arg_int(vm, args, 2);
            if i < 0 || i >= vm.wasm.tables[t].elems.len() as int {
                vm.throw_range("WebAssembly.Table.set(): invalid address");
                return Val::Undef();
            }
            let rt = vm.wasm.tables[t].reftype;
            let v = from_js(vm, &arg(args, 3), rt);
            if vm.throwing {
                return Val::Undef();
            }
            vm.wasm.tables[t].elems[i as usize] = iv(v);
            Val::Undef()
        }
        23 => {
            let t = arg_int(vm, args, 1) as usize;
            Val::Num(vm.wasm.tables[t].elems.len() as double)
        }
        24 => {
            // tableGrow(t, delta, init)
            let t = arg_int(vm, args, 1);
            let n = arg_int(vm, args, 2);
            let rt = vm.wasm.tables[t as usize].reftype;
            let init = arg(args, 3);
            let v = if init.is_undef() { zero() } else { from_js(vm, &init, rt) };
            if vm.throwing {
                return Val::Undef();
            }
            let r = table_grow(&mut vm.wasm, t, n, iv(v));
            if r < 0 {
                vm.throw_range("WebAssembly.Table.grow(): failed to grow table");
                return Val::Undef();
            }
            Val::Num(r as double)
        }
        25 => {
            let t = arg_int(vm, args, 1) as usize;
            Val::Num(vm.wasm.tables[t].max as double)
        }
        30 => {
            // globalNew(type, mutable, value)
            let t = type_code(&str_arg(vm, args, 1));
            if t < 0 {
                vm.throw_type("WebAssembly.Global(): Descriptor property 'value' must be a WebAssembly type");
                return Val::Undef();
            }
            let mu = vm.truthy_v(&arg(args, 2));
            let init = arg(args, 3);
            let v = if init.is_undef() { if t == T_EXTERNREF { from_js(vm, &init, t) } else { zero() } } else { from_js(vm, &init, t) };
            if vm.throwing {
                return Val::Undef();
            }
            vm.wasm.gvals.push(v);
            vm.wasm.gtypes.push(t);
            vm.wasm.gmuts.push(mu);
            Val::Num((vm.wasm.gvals.len() - 1) as double)
        }
        31 => {
            let gi = arg_int(vm, args, 1) as usize;
            let b = vm.wasm.gvals[gi];
            let t = vm.wasm.gtypes[gi];
            to_js(vm, b, t)
        }
        32 => {
            let gi = arg_int(vm, args, 1) as usize;
            if !vm.wasm.gmuts[gi] {
                vm.throw_type("set WebAssembly.Global.value: Can't set the value of an immutable global.");
                return Val::Undef();
            }
            let t = vm.wasm.gtypes[gi];
            let v = from_js(vm, &arg(args, 2), t);
            if vm.throwing {
                return Val::Undef();
            }
            vm.wasm.gvals[gi] = v;
            Val::Undef()
        }
        33 => {
            // globalType(g) -> [type, mutable]
            let gi = arg_int(vm, args, 1) as usize;
            let t = vm.str_val(type_name(vm.wasm.gtypes[gi]));
            let mu = Val::Bool(vm.wasm.gmuts[gi]);
            Val::Obj(vm.new_array(vec![t, mu]))
        }
        34 => {
            // the store function of an exported function, -1 none
            let g = func_of(vm, &arg(args, 1));
            Val::Num(g as double)
        }
        _ => Val::Undef(),
    }
}

/// Compiles every body of module `m` once (for a throwaway instance-less
/// check): false with the reason in store.trap.
fn validate_bodies(vm: &mut Vm, m: int) -> bool {
    // a scratch instance whose maps are identity-like: only the module's
    // own indexes are checked here
    let nf = vm.wasm.modules[m as usize].ftypes.len();
    let ng = vm.wasm.modules[m as usize].gtypes.len();
    let nt = vm.wasm.modules[m as usize].ttypes.len();
    let nfimp = vm.wasm.modules[m as usize].nfimp as usize;
    let nd = vm.wasm.modules[m as usize].datas.len();
    let mut fmap: Vec<int> = Vec::new();
    let mut k: usize = 0;
    while k < nf {
        fmap.push(0);
        k += 1;
    }
    let mut gmap: Vec<int> = Vec::new();
    k = 0;
    while k < ng {
        gmap.push(0);
        k += 1;
    }
    let mut tmap: Vec<int> = Vec::new();
    k = 0;
    while k < nt {
        tmap.push(0);
        k += 1;
    }
    let ii = vm.wasm.insts.len() as int;
    vm.wasm.insts.push(WInst { module: m, fmap: fmap, gmap: gmap, tmap: tmap, mem: -1, code: Vec::new(), kpool: Vec::new(), fentry: Vec::new(), data_dropped: vec![false; nd], elems: Vec::new(), exports_obj: -1 });
    let mut ok = true;
    let mut code: Vec<int> = Vec::new();
    let mut kp: Vec<double> = Vec::new();
    let mut err: Vec<String> = Vec::new();
    k = 0;
    while k < nf - nfimp {
        code.clear();
        kp.clear();
        let e = compile_fn(&vm.wasm, ii, k as int, &mut code, &mut kp, &mut err);
        if e < 0 {
            vm.wasm.trap = format!("function #{}: {}", k + nfimp, err[0]);
            ok = false;
            break;
        }
        k += 1;
    }
    vm.wasm.insts.pop();
    ok
}

// ---------------------------------------------------------------- validating

// The spec's validation of function bodies and constant expressions
// (WebAssembly core 2.0, appendix "Validation Algorithm"): every operand
// has its type, so a module can not make a reference out of a number or
// leave the operand stack uneven. Runs once per module, when it is
// compiled; the compiler to the interpreter's code trusts its result.

/// an operand of unknown type (in unreachable code)
const V_UNK: int = 0;
const VC_BLOCK: int = 0;
const VC_LOOP: int = 1;
const VC_IF: int = 2;
const VC_ELSE: int = 3;

struct Vd {
    vals: Vec<int>,
    c_op: Vec<int>,
    c_h: Vec<int>,
    c_unr: Vec<bool>,
    c_in_at: Vec<int>,
    c_in_n: Vec<int>,
    c_out_at: Vec<int>,
    c_out_n: Vec<int>,
    /// the types of the labels' params and results
    tp: Vec<int>,
    err: String,
}

fn is_ref(t: int) -> bool {
    t == T_FUNCREF || t == T_EXTERNREF
}

impl Vd {
    fn fail(&mut self, s: &str) {
        if self.err.is_empty() {
            self.err = s.to_string();
        }
    }

    fn push(&mut self, t: int) {
        self.vals.push(t);
    }

    fn pop_any(&mut self) -> int {
        if self.c_h.is_empty() {
            self.fail("type mismatch: operand stack underflow");
            return V_UNK;
        }
        let k = self.c_h.len() - 1;
        let h = self.c_h[k];
        if self.vals.len() as int <= h {
            if !self.c_unr[k] {
                self.fail("type mismatch: operand stack underflow");
            }
            return V_UNK;
        }
        self.vals.pop().unwrap()
    }

    fn pop_t(&mut self, e: int) -> int {
        let a = self.pop_any();
        if a != e && a != V_UNK && e != V_UNK {
            self.fail("type mismatch");
        }
        if a == V_UNK {
            e
        } else {
            a
        }
    }

    fn pop_tp(&mut self, at: int, n: int) {
        let mut i = n - 1;
        while i >= 0 {
            let t = self.tp[(at + i) as usize];
            self.pop_t(t);
            i -= 1;
        }
    }

    fn push_tp(&mut self, at: int, n: int) {
        let mut i: int = 0;
        while i < n {
            let t = self.tp[(at + i) as usize];
            self.vals.push(t);
            i += 1;
        }
    }

    fn push_ctrl(&mut self, op: int, in_at: int, in_n: int, out_at: int, out_n: int) {
        let h = self.vals.len() as int;
        self.c_op.push(op);
        self.c_h.push(h);
        self.c_unr.push(false);
        self.c_in_at.push(in_at);
        self.c_in_n.push(in_n);
        self.c_out_at.push(out_at);
        self.c_out_n.push(out_n);
        self.push_tp(in_at, in_n);
    }

    /// Ends the innermost frame: its (op, in_at, in_n, out_at, out_n) in `o`
    fn pop_ctrl(&mut self, o: &mut Vec<int>) {
        o.clear();
        if self.c_h.is_empty() {
            self.fail("unexpected end");
            return;
        }
        let k = self.c_h.len() - 1;
        let oa = self.c_out_at[k];
        let on = self.c_out_n[k];
        self.pop_tp(oa, on);
        if self.vals.len() as int != self.c_h[k] {
            self.fail("type mismatch: values remaining on the stack at the end of a block");
        }
        o.push(self.c_op.pop().unwrap());
        self.c_h.pop();
        self.c_unr.pop();
        o.push(self.c_in_at.pop().unwrap());
        o.push(self.c_in_n.pop().unwrap());
        o.push(self.c_out_at.pop().unwrap());
        o.push(self.c_out_n.pop().unwrap());
    }

    fn unreachable(&mut self) {
        let k = self.c_h.len() - 1;
        let h = self.c_h[k] as usize;
        self.vals.truncate(h);
        self.c_unr[k] = true;
    }

    /// Label `l` (0 the innermost): its frame's index, -1 when there is none
    fn label(&mut self, l: int) -> int {
        let n = self.c_h.len() as int;
        if !u32lt(l, n) {
            self.fail("unknown label");
            return -1;
        }
        n - 1 - l
    }

    fn lab_at(&self, k: int) -> int {
        if self.c_op[k as usize] == VC_LOOP {
            self.c_in_at[k as usize]
        } else {
            self.c_out_at[k as usize]
        }
    }

    fn lab_n(&self, k: int) -> int {
        if self.c_op[k as usize] == VC_LOOP {
            self.c_in_n[k as usize]
        } else {
            self.c_out_n[k as usize]
        }
    }

    /// A block type: (in_at, in_n, out_at, out_n) in `o`
    fn block_type(&mut self, m: &WModule, r: &mut Rd, b: &Vec<u8>, o: &mut Vec<int>) {
        o.clear();
        let t = r.s33(b);
        let at = self.tp.len() as int;
        if t == -64.0 {
            o.push(at);
            o.push(0);
            o.push(at);
            o.push(0);
        } else if t < 0.0 {
            let v = (t as int) + 128;
            if !(v == T_I32 || v == T_I64 || v == T_F32 || v == T_F64 || v == T_FUNCREF || v == T_EXTERNREF) {
                self.fail("bad block type");
                v_zero4(o);
                return;
            }
            self.tp.push(v);
            o.push(at);
            o.push(0);
            o.push(at);
            o.push(1);
        } else {
            let i = t as int;
            if i >= m.types.len() as int {
                self.fail("unknown type");
                v_zero4(o);
                return;
            }
            let ty = &m.types[i as usize];
            for p in ty.params.iter() {
                self.tp.push(*p);
            }
            for p in ty.results.iter() {
                self.tp.push(*p);
            }
            let np = ty.params.len() as int;
            o.push(at);
            o.push(np);
            o.push(at + np);
            o.push(ty.results.len() as int);
        }
    }
}

fn v_zero4(o: &mut Vec<int>) {
    o.push(0);
    o.push(0);
    o.push(0);
    o.push(0);
}

/// (operand, second operand or 0, result) of numeric instruction `op`
/// (0x45..=0xC4), or (0, 0, 0)
fn num_sig(op: int, o: &mut Vec<int>) {
    o.clear();
    let (a, b, r) = if op == 0x45 {
        (T_I32, 0, T_I32)
    } else if op <= 0x4F {
        (T_I32, T_I32, T_I32)
    } else if op == 0x50 {
        (T_I64, 0, T_I32)
    } else if op <= 0x5A {
        (T_I64, T_I64, T_I32)
    } else if op <= 0x60 {
        (T_F32, T_F32, T_I32)
    } else if op <= 0x66 {
        (T_F64, T_F64, T_I32)
    } else if op <= 0x69 {
        (T_I32, 0, T_I32)
    } else if op <= 0x78 {
        (T_I32, T_I32, T_I32)
    } else if op <= 0x7B {
        (T_I64, 0, T_I64)
    } else if op <= 0x8A {
        (T_I64, T_I64, T_I64)
    } else if op <= 0x91 {
        (T_F32, 0, T_F32)
    } else if op <= 0x98 {
        (T_F32, T_F32, T_F32)
    } else if op <= 0x9F {
        (T_F64, 0, T_F64)
    } else if op <= 0xA6 {
        (T_F64, T_F64, T_F64)
    } else if op == 0xA7 {
        (T_I64, 0, T_I32)
    } else if op <= 0xA9 {
        (T_F32, 0, T_I32)
    } else if op <= 0xAB {
        (T_F64, 0, T_I32)
    } else if op <= 0xAD {
        (T_I32, 0, T_I64)
    } else if op <= 0xAF {
        (T_F32, 0, T_I64)
    } else if op <= 0xB1 {
        (T_F64, 0, T_I64)
    } else if op <= 0xB3 {
        (T_I32, 0, T_F32)
    } else if op <= 0xB5 {
        (T_I64, 0, T_F32)
    } else if op == 0xB6 {
        (T_F64, 0, T_F32)
    } else if op <= 0xB8 {
        (T_I32, 0, T_F64)
    } else if op <= 0xBA {
        (T_I64, 0, T_F64)
    } else if op == 0xBB {
        (T_F32, 0, T_F64)
    } else if op == 0xBC {
        (T_F32, 0, T_I32)
    } else if op == 0xBD {
        (T_F64, 0, T_I64)
    } else if op == 0xBE {
        (T_I32, 0, T_F32)
    } else if op == 0xBF {
        (T_I64, 0, T_F64)
    } else if op <= 0xC1 {
        (T_I32, 0, T_I32)
    } else if op <= 0xC4 {
        (T_I64, 0, T_I64)
    } else {
        (0, 0, 0)
    };
    o.push(a);
    o.push(b);
    o.push(r);
}

/// (access width in bytes, value type) of memory instruction `op`
/// (0x28..=0x3E)
fn mem_sig(op: int, o: &mut Vec<int>) {
    o.clear();
    let (w, t) = match op {
        0x28 => (4, T_I32),
        0x29 => (8, T_I64),
        0x2A => (4, T_F32),
        0x2B => (8, T_F64),
        0x2C | 0x2D => (1, T_I32),
        0x2E | 0x2F => (2, T_I32),
        0x30 | 0x31 => (1, T_I64),
        0x32 | 0x33 => (2, T_I64),
        0x34 | 0x35 => (4, T_I64),
        0x36 => (4, T_I32),
        0x37 => (8, T_I64),
        0x38 => (4, T_F32),
        0x39 => (8, T_F64),
        0x3A => (1, T_I32),
        0x3B => (2, T_I32),
        0x3C => (1, T_I64),
        0x3D => (2, T_I64),
        _ => (4, T_I64),
    };
    o.push(w);
    o.push(t);
}

/// Validates the body of defined function `f`: "" or the reason
fn validate_body(m: &WModule, f: int) -> String {
    let b = &m.bytes;
    let fi = (m.nfimp + f) as usize;
    let ty = &m.types[m.ftypes[fi] as usize];
    let mut r = Rd { p: m.body_at[f as usize], end: m.body_end[f as usize], bad: false };
    let mut locals: Vec<int> = Vec::new();
    for p in ty.params.iter() {
        locals.push(*p);
    }
    let ngroups = r.u32(b);
    let mut g = 0;
    while g < ngroups && !r.bad {
        let c = r.u32(b);
        let t = r.valtype(b);
        if c < 0 || locals.len() as int + c > 50000 {
            return "too many locals".to_string();
        }
        let mut k = 0;
        while k < c {
            locals.push(t);
            k += 1;
        }
        g += 1;
    }
    if r.bad {
        return "malformed locals".to_string();
    }
    let nf = m.ftypes.len() as int;
    let ng = m.gtypes.len() as int;
    let nt = m.ttypes.len() as int;
    let ne = m.elems.len() as int;
    let nd = m.datas.len() as int;
    let nloc = locals.len() as int;
    let mut v = Vd { vals: Vec::new(), c_op: Vec::new(), c_h: Vec::new(), c_unr: Vec::new(), c_in_at: Vec::new(), c_in_n: Vec::new(), c_out_at: Vec::new(), c_out_n: Vec::new(), tp: Vec::new(), err: String::new() };
    for t in ty.results.iter() {
        v.tp.push(*t);
    }
    let nres = ty.results.len() as int;
    v.push_ctrl(VC_BLOCK, 0, 0, 0, nres);
    let mut o: Vec<int> = Vec::new();
    let mut ls: Vec<int> = Vec::new();
    let mut tmp: Vec<int> = Vec::new();
    let mut done = false;
    while !r.bad && v.err.is_empty() && !done {
        let op = r.byte(b);
        if r.bad {
            break;
        }
        match op {
            0x00 => {
                v.unreachable();
            }
            0x01 => {}
            0x02 | 0x03 => {
                v.block_type(m, &mut r, b, &mut o);
                if v.err.is_empty() {
                    let (ia, inn, oa, on) = (o[0], o[1], o[2], o[3]);
                    v.pop_tp(ia, inn);
                    v.push_ctrl(if op == 0x02 { VC_BLOCK } else { VC_LOOP }, ia, inn, oa, on);
                }
            }
            0x04 => {
                v.block_type(m, &mut r, b, &mut o);
                if v.err.is_empty() {
                    let (ia, inn, oa, on) = (o[0], o[1], o[2], o[3]);
                    v.pop_t(T_I32);
                    v.pop_tp(ia, inn);
                    v.push_ctrl(VC_IF, ia, inn, oa, on);
                }
            }
            0x05 => {
                if v.c_op.is_empty() || v.c_op[v.c_op.len() - 1] != VC_IF {
                    v.fail("else without if");
                } else {
                    v.pop_ctrl(&mut o);
                    if v.err.is_empty() {
                        let (ia, inn, oa, on) = (o[1], o[2], o[3], o[4]);
                        v.push_ctrl(VC_ELSE, ia, inn, oa, on);
                    }
                }
            }
            0x0B => {
                v.pop_ctrl(&mut o);
                if v.err.is_empty() {
                    let (cop, ia, inn, oa, on) = (o[0], o[1], o[2], o[3], o[4]);
                    if cop == VC_IF {
                        // an if without else passes its params through
                        let mut same = inn == on;
                        let mut i: int = 0;
                        while same && i < inn {
                            if v.tp[(ia + i) as usize] != v.tp[(oa + i) as usize] {
                                same = false;
                            }
                            i += 1;
                        }
                        if !same {
                            v.fail("type mismatch: if without else");
                        }
                    }
                    v.push_tp(oa, on);
                    if v.c_h.is_empty() {
                        done = true;
                    }
                }
            }
            0x0C => {
                let l = r.u32(b);
                let k = v.label(l);
                if k >= 0 {
                    let (la, ln) = (v.lab_at(k), v.lab_n(k));
                    v.pop_tp(la, ln);
                    v.unreachable();
                }
            }
            0x0D => {
                let l = r.u32(b);
                let k = v.label(l);
                if k >= 0 {
                    v.pop_t(T_I32);
                    let (la, ln) = (v.lab_at(k), v.lab_n(k));
                    v.pop_tp(la, ln);
                    v.push_tp(la, ln);
                }
            }
            0x0E => {
                let n = r.u32(b);
                if n < 0 || n > r.end - r.p {
                    v.fail("br_table: too many labels");
                } else {
                    ls.clear();
                    let mut i: int = 0;
                    while i < n && !r.bad {
                        ls.push(r.u32(b));
                        i += 1;
                    }
                    let d = r.u32(b);
                    v.pop_t(T_I32);
                    let kd = v.label(d);
                    if kd >= 0 {
                        let arity = v.lab_n(kd);
                        i = 0;
                        while i < n && v.err.is_empty() {
                            let k = v.label(ls[i as usize]);
                            if k >= 0 {
                                if v.lab_n(k) != arity {
                                    v.fail("type mismatch: br_table arity");
                                } else {
                                    // pop the label's types and push back what was there
                                    let la = v.lab_at(k);
                                    tmp.clear();
                                    let mut j = arity - 1;
                                    while j >= 0 {
                                        let t = v.tp[(la + j) as usize];
                                        let got = v.pop_any();
                                        if got != t && got != V_UNK {
                                            v.fail("type mismatch: br_table");
                                        }
                                        tmp.push(got);
                                        j -= 1;
                                    }
                                    j = arity - 1;
                                    while j >= 0 {
                                        let t = tmp[j as usize];
                                        v.push(t);
                                        j -= 1;
                                    }
                                }
                            }
                            i += 1;
                        }
                        let (la, ln) = (v.lab_at(kd), v.lab_n(kd));
                        v.pop_tp(la, ln);
                        v.unreachable();
                    }
                }
            }
            0x0F => {
                v.pop_tp(0, nres);
                v.unreachable();
            }
            0x10 => {
                let x = r.u32(b);
                if !u32lt(x, nf) {
                    v.fail("unknown function");
                } else {
                    let ct = &m.types[m.ftypes[x as usize] as usize];
                    let mut i = ct.params.len() as int - 1;
                    while i >= 0 {
                        v.pop_t(ct.params[i as usize]);
                        i -= 1;
                    }
                    for t in ct.results.iter() {
                        v.push(*t);
                    }
                }
            }
            0x11 => {
                let x = r.u32(b);
                let t = r.u32(b);
                if !u32lt(x, m.types.len() as int) {
                    v.fail("unknown type");
                } else if !u32lt(t, nt) || m.ttypes[t as usize] != T_FUNCREF {
                    v.fail("unknown table or not funcref");
                } else {
                    v.pop_t(T_I32);
                    let ct = &m.types[x as usize];
                    let mut i = ct.params.len() as int - 1;
                    while i >= 0 {
                        v.pop_t(ct.params[i as usize]);
                        i -= 1;
                    }
                    for t in ct.results.iter() {
                        v.push(*t);
                    }
                }
            }
            0x1A => {
                v.pop_any();
            }
            0x1B => {
                v.pop_t(T_I32);
                let t1 = v.pop_any();
                let t2 = v.pop_any();
                if is_ref(t1) || is_ref(t2) {
                    v.fail("type mismatch: select of references needs a type");
                } else if t1 != t2 && t1 != V_UNK && t2 != V_UNK {
                    v.fail("type mismatch: select");
                }
                v.push(if t1 == V_UNK { t2 } else { t1 });
            }
            0x1C => {
                let n = r.u32(b);
                if n != 1 {
                    v.fail("invalid result arity");
                } else {
                    let t = r.valtype(b);
                    v.pop_t(T_I32);
                    v.pop_t(t);
                    v.pop_t(t);
                    v.push(t);
                }
            }
            0x20 => {
                let x = r.u32(b);
                if !u32lt(x, nloc) {
                    v.fail("unknown local");
                } else {
                    v.push(locals[x as usize]);
                }
            }
            0x21 | 0x22 => {
                let x = r.u32(b);
                if !u32lt(x, nloc) {
                    v.fail("unknown local");
                } else {
                    let t = locals[x as usize];
                    v.pop_t(t);
                    if op == 0x22 {
                        v.push(t);
                    }
                }
            }
            0x23 => {
                let x = r.u32(b);
                if !u32lt(x, ng) {
                    v.fail("unknown global");
                } else {
                    v.push(m.gtypes[x as usize]);
                }
            }
            0x24 => {
                let x = r.u32(b);
                if !u32lt(x, ng) {
                    v.fail("unknown global");
                } else if !m.gmut[x as usize] {
                    v.fail("global is immutable");
                } else {
                    v.pop_t(m.gtypes[x as usize]);
                }
            }
            0x25 | 0x26 => {
                let t = r.u32(b);
                if !u32lt(t, nt) {
                    v.fail("unknown table");
                } else if op == 0x25 {
                    v.pop_t(T_I32);
                    v.push(m.ttypes[t as usize]);
                } else {
                    v.pop_t(m.ttypes[t as usize]);
                    v.pop_t(T_I32);
                }
            }
            0x28..=0x3E => {
                let align = r.u32(b);
                r.u32(b);
                if m.mem_kind < 0 {
                    v.fail("unknown memory");
                } else {
                    mem_sig(op, &mut o);
                    let (w, t) = (o[0], o[1]);
                    let mut a: int = 1;
                    let mut k: int = 0;
                    while k < align && a <= 8 {
                        a *= 2;
                        k += 1;
                    }
                    if align < 0 || a > w {
                        v.fail("alignment must not be larger than natural");
                    } else if op <= 0x35 {
                        v.pop_t(T_I32);
                        v.push(t);
                    } else {
                        v.pop_t(t);
                        v.pop_t(T_I32);
                    }
                }
            }
            0x3F | 0x40 => {
                let x = r.byte(b);
                if m.mem_kind < 0 || x != 0 {
                    v.fail("unknown memory");
                } else {
                    if op == 0x40 {
                        v.pop_t(T_I32);
                    }
                    v.push(T_I32);
                }
            }
            0x41 => {
                r.s32(b);
                v.push(T_I32);
            }
            0x42 => {
                r.s64(b);
                v.push(T_I64);
            }
            0x43 => {
                r.f32(b);
                v.push(T_F32);
            }
            0x44 => {
                r.f64(b);
                v.push(T_F64);
            }
            0x45..=0xC4 => {
                num_sig(op, &mut o);
                let (a, c, res) = (o[0], o[1], o[2]);
                if c != 0 {
                    v.pop_t(c);
                }
                v.pop_t(a);
                v.push(res);
            }
            0xD0 => {
                let t = r.byte(b);
                if !is_ref(t) {
                    v.fail("malformed reference type");
                } else {
                    v.push(t);
                }
            }
            0xD1 => {
                let t = v.pop_any();
                if t != V_UNK && !is_ref(t) {
                    v.fail("type mismatch: ref.is_null");
                }
                v.push(T_I32);
            }
            0xD2 => {
                let x = r.u32(b);
                if !u32lt(x, nf) {
                    v.fail("unknown function");
                } else if !m.declared[x as usize] {
                    v.fail("undeclared function reference");
                } else {
                    v.push(T_FUNCREF);
                }
            }
            0xFC => {
                let sub = r.u32(b);
                if sub >= 0 && sub <= 7 {
                    let from = if sub <= 1 || sub == 4 || sub == 5 { T_F32 } else { T_F64 };
                    let to = if sub <= 3 { T_I32 } else { T_I64 };
                    v.pop_t(from);
                    v.push(to);
                } else if sub == 8 {
                    let x = r.u32(b);
                    let z = r.byte(b);
                    if m.mem_kind < 0 || z != 0 {
                        v.fail("unknown memory");
                    } else if !u32lt(x, nd) {
                        v.fail("unknown data segment");
                    } else {
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                    }
                } else if sub == 9 {
                    let x = r.u32(b);
                    if !u32lt(x, nd) {
                        v.fail("unknown data segment");
                    }
                } else if sub == 10 || sub == 11 {
                    let z = r.byte(b);
                    let z2 = if sub == 10 { r.byte(b) } else { 0 };
                    if m.mem_kind < 0 || z != 0 || z2 != 0 {
                        v.fail("unknown memory");
                    } else {
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                    }
                } else if sub == 12 {
                    let x = r.u32(b);
                    let t = r.u32(b);
                    if !u32lt(x, ne) {
                        v.fail("unknown elem segment");
                    } else if !u32lt(t, nt) {
                        v.fail("unknown table");
                    } else if m.elems[x as usize].reftype != m.ttypes[t as usize] {
                        v.fail("type mismatch: table.init");
                    } else {
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                    }
                } else if sub == 13 {
                    let x = r.u32(b);
                    if !u32lt(x, ne) {
                        v.fail("unknown elem segment");
                    }
                } else if sub == 14 {
                    let d = r.u32(b);
                    let s = r.u32(b);
                    if !u32lt(d, nt) || !u32lt(s, nt) {
                        v.fail("unknown table");
                    } else if m.ttypes[d as usize] != m.ttypes[s as usize] {
                        v.fail("type mismatch: table.copy");
                    } else {
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                        v.pop_t(T_I32);
                    }
                } else if sub >= 15 && sub <= 17 {
                    let t = r.u32(b);
                    if !u32lt(t, nt) {
                        v.fail("unknown table");
                    } else {
                        let tt = m.ttypes[t as usize];
                        if sub == 15 {
                            v.pop_t(T_I32);
                            v.pop_t(tt);
                            v.push(T_I32);
                        } else if sub == 16 {
                            v.push(T_I32);
                        } else {
                            v.pop_t(T_I32);
                            v.pop_t(tt);
                            v.pop_t(T_I32);
                        }
                    }
                } else {
                    v.fail("unknown instruction");
                }
            }
            _ => {
                v.fail("unknown instruction");
            }
        }
    }
    if !v.err.is_empty() {
        return v.err.clone();
    }
    if r.bad || !done {
        return "unexpected end of function body".to_string();
    }
    if r.p != r.end {
        return "operators remaining after the end of the function".to_string();
    }
    String::new()
}

/// Validates the constant expression at `at`: one value of type `want`;
/// global.get may name the first `nglob` globals (immutable ones)
fn validate_const(m: &WModule, at: int, want: int, nglob: int) -> bool {
    let b = &m.bytes;
    let mut r = Rd { p: at, end: b.len() as int, bad: false };
    let mut stk: Vec<int> = Vec::new();
    loop {
        let op = r.byte(b);
        if r.bad {
            return false;
        }
        if op == 0x0B {
            break;
        }
        if op == 0x41 {
            r.s32(b);
            stk.push(T_I32);
        } else if op == 0x42 {
            r.s64(b);
            stk.push(T_I64);
        } else if op == 0x43 {
            r.f32(b);
            stk.push(T_F32);
        } else if op == 0x44 {
            r.f64(b);
            stk.push(T_F64);
        } else if op == 0x23 {
            let g = r.u32(b);
            if !u32lt(g, nglob) || m.gmut[g as usize] {
                return false;
            }
            stk.push(m.gtypes[g as usize]);
        } else if op == 0xD0 {
            let t = r.byte(b);
            if !is_ref(t) {
                return false;
            }
            stk.push(t);
        } else if op == 0xD2 {
            let f = r.u32(b);
            if !u32lt(f, m.ftypes.len() as int) {
                return false;
            }
            stk.push(T_FUNCREF);
        } else if op == 0x6A || op == 0x6B || op == 0x6C || op == 0x7C || op == 0x7D || op == 0x7E {
            let t = if op <= 0x6C { T_I32 } else { T_I64 };
            if stk.len() < 2 {
                return false;
            }
            let y = stk.pop().unwrap();
            let x = stk.pop().unwrap();
            if x != t || y != t {
                return false;
            }
            stk.push(t);
        } else {
            return false;
        }
    }
    !r.bad && stk.len() == 1 && stk[0] == want
}

/// Marks the functions a constant expression at `at` names with ref.func
fn declare_refs(m: &mut WModule, at: int) {
    let mut r = Rd { p: at, end: m.bytes.len() as int, bad: false };
    loop {
        let op = r.byte(&m.bytes);
        if r.bad || op == 0x0B {
            break;
        }
        if op == 0x41 {
            r.s32(&m.bytes);
        } else if op == 0x42 {
            r.s64(&m.bytes);
        } else if op == 0x43 {
            r.f32(&m.bytes);
        } else if op == 0x44 {
            r.f64(&m.bytes);
        } else if op == 0x23 {
            r.u32(&m.bytes);
        } else if op == 0xD0 {
            r.byte(&m.bytes);
        } else if op == 0xD2 {
            let f = r.u32(&m.bytes);
            if u32lt(f, m.declared.len() as int) {
                m.declared[f as usize] = true;
            }
        }
    }
}

/// The module's validation after decoding: "" or the reason
fn validate_module(m: &mut WModule) -> String {
    // functions named outside code (exports, elements, global inits) may be ref.func'd
    let mut i: usize = 0;
    while i < m.exports.len() {
        if m.exports[i].kind == 0 {
            let f = m.exports[i].idx as usize;
            m.declared[f] = true;
        }
        i += 1;
    }
    i = 0;
    while i < m.elems.len() {
        let mut k: usize = 0;
        while k < m.elems[i].exprs.len() {
            let at = m.elems[i].exprs[k];
            declare_refs(m, at);
            k += 1;
        }
        i += 1;
    }
    let ng = m.gtypes.len();
    i = m.ngimp as usize;
    while i < ng {
        let at = m.ginit[i];
        declare_refs(m, at);
        i += 1;
    }
    // constant expressions: a global's may read the globals before it
    i = m.ngimp as usize;
    while i < ng {
        if !validate_const(m, m.ginit[i], m.gtypes[i], i as int) {
            return "type mismatch: global initializer".to_string();
        }
        i += 1;
    }
    let nt = m.ttypes.len() as int;
    i = 0;
    while i < m.elems.len() {
        let el = &m.elems[i];
        if el.mode == 0 {
            if !u32lt(el.table, nt) {
                return "unknown table".to_string();
            }
            if m.ttypes[el.table as usize] != el.reftype {
                return "type mismatch: element segment".to_string();
            }
            if !validate_const(m, el.offset, T_I32, ng as int) {
                return "type mismatch: element offset".to_string();
            }
        }
        for at in el.exprs.iter() {
            if !validate_const(m, *at, el.reftype, ng as int) {
                return "type mismatch: element expression".to_string();
            }
        }
        i += 1;
    }
    i = 0;
    while i < m.datas.len() {
        if m.datas[i].mode == 0 {
            if m.mem_kind < 0 {
                return "unknown memory".to_string();
            }
            if !validate_const(m, m.datas[i].offset, T_I32, ng as int) {
                return "type mismatch: data offset".to_string();
            }
        }
        i += 1;
    }
    if m.start >= 0 {
        let st = &m.types[m.ftypes[m.start as usize] as usize];
        if !st.params.is_empty() || !st.results.is_empty() {
            return "start function must have no params and no results".to_string();
        }
    }
    let nb = m.body_at.len() as int;
    let mut f: int = 0;
    while f < nb {
        let e = validate_body(m, f);
        if !e.is_empty() {
            return format!("function {}: {}", f + m.nfimp, e);
        }
        f += 1;
    }
    String::new()
}

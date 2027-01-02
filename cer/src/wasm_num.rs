// SPDX-License-Identifier: AGPL-3.0-or-later
// Written by cer/tools/gen-wasm-num.py: do not edit by hand.
// WebAssembly's numeric instructions, one function each, over value
// slots: a double holding the value's 64 bits (i32 and f32 zero-extended,
// i64 and f64 as they are). Rust works on the bits; the C++ build, whose
// Ranger `int` is 32 bits, calls the inline functions of wx_rt().

use ranger::prelude::*;

/// The C++ runtime of the numeric instructions, written once at the top of
/// the generated file.
#[ranger::target(cpp)]
pub fn wx_rt() -> int {
    let r: int = ranger::native!(
        rust: 0,
        cpp: "0",
        cpp_polyfill: r#"#include <cstdint>
#include <cstring>
#include <cmath>
static inline uint64_t wu64(double d) { uint64_t b; std::memcpy(&b, &d, 8); return b; }
static inline int64_t wi64(double d) { return (int64_t)wu64(d); }
static inline uint32_t wu32(double d) { return (uint32_t)wu64(d); }
static inline int32_t wi32(double d) { return (int32_t)wu32(d); }
static inline double r64(uint64_t b) { double d; std::memcpy(&d, &b, 8); return d; }
static inline double r32(uint32_t u) { return r64((uint64_t)u); }
static inline double rb(bool b) { return r64(b ? 1ull : 0ull); }
static inline float wf32(double d) { uint32_t u = wu32(d); float f; std::memcpy(&f, &u, 4); return f; }
static inline double rf32(float f) { uint32_t u; std::memcpy(&u, &f, 4); return r32(u); }
static inline uint32_t wclz32(uint32_t x) { return x == 0 ? 32 : (uint32_t)__builtin_clz(x); }
static inline uint32_t wctz32(uint32_t x) { return x == 0 ? 32 : (uint32_t)__builtin_ctz(x); }
static inline uint64_t wclz64(uint64_t x) { return x == 0 ? 64 : (uint64_t)__builtin_clzll(x); }
static inline uint64_t wctz64(uint64_t x) { return x == 0 ? 64 : (uint64_t)__builtin_ctzll(x); }
static inline uint32_t wrotl32(uint32_t x, unsigned k) { return k == 0 ? x : (x << k) | (x >> (32 - k)); }
static inline uint32_t wrotr32(uint32_t x, unsigned k) { return k == 0 ? x : (x >> k) | (x << (32 - k)); }
static inline uint64_t wrotl64(uint64_t x, unsigned k) { return k == 0 ? x : (x << k) | (x >> (64 - k)); }
static inline uint64_t wrotr64(uint64_t x, unsigned k) { return k == 0 ? x : (x >> k) | (x << (64 - k)); }
template <class T> static inline T wfmin(T a, T b) { if (a != a || b != b) { return a + b; } if (a == b) { return std::signbit(a) ? a : b; } return a < b ? a : b; }
template <class T> static inline T wfmax(T a, T b) { if (a != a || b != b) { return a + b; } if (a == b) { return std::signbit(a) ? b : a; } return a > b ? a : b; }
template <class F> static inline int32_t wsat_i32(F x) { if (x != x) { return 0; } if (x <= (F)-2147483648.0) { return INT32_MIN; } if (x >= (F)2147483648.0) { return INT32_MAX; } return (int32_t)x; }
template <class F> static inline uint32_t wsat_u32(F x) { if (x != x || x <= (F)0) { return 0; } if (x >= (F)4294967296.0) { return UINT32_MAX; } return (uint32_t)x; }
template <class F> static inline int64_t wsat_i64(F x) { if (x != x) { return 0; } if (x <= (F)-9223372036854775808.0) { return INT64_MIN; } if (x >= (F)9223372036854775808.0) { return INT64_MAX; } return (int64_t)x; }
template <class F> static inline uint64_t wsat_u64(F x) { if (x != x || x <= (F)0) { return 0; } if (x >= (F)18446744073709551616.0) { return UINT64_MAX; } return (uint64_t)x; }
static inline double wxc_i32_eqz(double a) { return rb(wu32(a) == 0); }
static inline double wxc_i32_eq(double a, double b) { return rb(wu32(a) == wu32(b)); }
static inline double wxc_i32_ne(double a, double b) { return rb(wu32(a) != wu32(b)); }
static inline double wxc_i32_lt_s(double a, double b) { return rb(wi32(a) < wi32(b)); }
static inline double wxc_i32_lt_u(double a, double b) { return rb(wu32(a) < wu32(b)); }
static inline double wxc_i32_gt_s(double a, double b) { return rb(wi32(a) > wi32(b)); }
static inline double wxc_i32_gt_u(double a, double b) { return rb(wu32(a) > wu32(b)); }
static inline double wxc_i32_le_s(double a, double b) { return rb(wi32(a) <= wi32(b)); }
static inline double wxc_i32_le_u(double a, double b) { return rb(wu32(a) <= wu32(b)); }
static inline double wxc_i32_ge_s(double a, double b) { return rb(wi32(a) >= wi32(b)); }
static inline double wxc_i32_ge_u(double a, double b) { return rb(wu32(a) >= wu32(b)); }
static inline double wxc_i64_eqz(double a) { return rb(wu64(a) == 0); }
static inline double wxc_i64_eq(double a, double b) { return rb(wu64(a) == wu64(b)); }
static inline double wxc_i64_ne(double a, double b) { return rb(wu64(a) != wu64(b)); }
static inline double wxc_i64_lt_s(double a, double b) { return rb(wi64(a) < wi64(b)); }
static inline double wxc_i64_lt_u(double a, double b) { return rb(wu64(a) < wu64(b)); }
static inline double wxc_i64_gt_s(double a, double b) { return rb(wi64(a) > wi64(b)); }
static inline double wxc_i64_gt_u(double a, double b) { return rb(wu64(a) > wu64(b)); }
static inline double wxc_i64_le_s(double a, double b) { return rb(wi64(a) <= wi64(b)); }
static inline double wxc_i64_le_u(double a, double b) { return rb(wu64(a) <= wu64(b)); }
static inline double wxc_i64_ge_s(double a, double b) { return rb(wi64(a) >= wi64(b)); }
static inline double wxc_i64_ge_u(double a, double b) { return rb(wu64(a) >= wu64(b)); }
static inline double wxc_f32_eq(double a, double b) { return rb(wf32(a) == wf32(b)); }
static inline double wxc_f64_eq(double a, double b) { return rb(a == b); }
static inline double wxc_f32_ne(double a, double b) { return rb(wf32(a) != wf32(b)); }
static inline double wxc_f64_ne(double a, double b) { return rb(a != b); }
static inline double wxc_f32_lt(double a, double b) { return rb(wf32(a) < wf32(b)); }
static inline double wxc_f64_lt(double a, double b) { return rb(a < b); }
static inline double wxc_f32_gt(double a, double b) { return rb(wf32(a) > wf32(b)); }
static inline double wxc_f64_gt(double a, double b) { return rb(a > b); }
static inline double wxc_f32_le(double a, double b) { return rb(wf32(a) <= wf32(b)); }
static inline double wxc_f64_le(double a, double b) { return rb(a <= b); }
static inline double wxc_f32_ge(double a, double b) { return rb(wf32(a) >= wf32(b)); }
static inline double wxc_f64_ge(double a, double b) { return rb(a >= b); }
static inline double wxc_i32_clz(double a) { return r32(wclz32(wu32(a))); }
static inline double wxc_i32_ctz(double a) { return r32(wctz32(wu32(a))); }
static inline double wxc_i32_popcnt(double a) { return r32((uint32_t)__builtin_popcountll(wu32(a))); }
static inline double wxc_i32_add(double a, double b) { return r32(wu32(a) + wu32(b)); }
static inline double wxc_i32_sub(double a, double b) { return r32(wu32(a) - wu32(b)); }
static inline double wxc_i32_mul(double a, double b) { return r32(wu32(a) * wu32(b)); }
static inline double wxc_i32_div_s(double a, double b) { return r32((uint32_t)(wi32(a) / wi32(b))); }
static inline double wxc_i32_div_u(double a, double b) { return r32(wu32(a) / wu32(b)); }
static inline double wxc_i32_rem_s(double a, double b) { return r32(wi32(b) == -1 ? 0 : (uint32_t)(wi32(a) % wi32(b))); }
static inline double wxc_i32_rem_u(double a, double b) { return r32(wu32(a) % wu32(b)); }
static inline double wxc_i32_and(double a, double b) { return r32(wu32(a) & wu32(b)); }
static inline double wxc_i32_or(double a, double b) { return r32(wu32(a) | wu32(b)); }
static inline double wxc_i32_xor(double a, double b) { return r32(wu32(a) ^ wu32(b)); }
static inline double wxc_i32_shl(double a, double b) { return r32(wu32(a) << (wu32(b) & 31)); }
static inline double wxc_i32_shr_s(double a, double b) { return r32((uint32_t)(wi32(a) >> (wu32(b) & 31))); }
static inline double wxc_i32_shr_u(double a, double b) { return r32(wu32(a) >> (wu32(b) & 31)); }
static inline double wxc_i32_rotl(double a, double b) { return r32(wrotl32(wu32(a), (unsigned)(wu32(b) & 31))); }
static inline double wxc_i32_rotr(double a, double b) { return r32(wrotr32(wu32(a), (unsigned)(wu32(b) & 31))); }
static inline double wxc_i64_clz(double a) { return r64(wclz64(wu64(a))); }
static inline double wxc_i64_ctz(double a) { return r64(wctz64(wu64(a))); }
static inline double wxc_i64_popcnt(double a) { return r64((uint64_t)__builtin_popcountll(wu64(a))); }
static inline double wxc_i64_add(double a, double b) { return r64(wu64(a) + wu64(b)); }
static inline double wxc_i64_sub(double a, double b) { return r64(wu64(a) - wu64(b)); }
static inline double wxc_i64_mul(double a, double b) { return r64(wu64(a) * wu64(b)); }
static inline double wxc_i64_div_s(double a, double b) { return r64((uint64_t)(wi64(a) / wi64(b))); }
static inline double wxc_i64_div_u(double a, double b) { return r64(wu64(a) / wu64(b)); }
static inline double wxc_i64_rem_s(double a, double b) { return r64(wi64(b) == -1 ? 0 : (uint64_t)(wi64(a) % wi64(b))); }
static inline double wxc_i64_rem_u(double a, double b) { return r64(wu64(a) % wu64(b)); }
static inline double wxc_i64_and(double a, double b) { return r64(wu64(a) & wu64(b)); }
static inline double wxc_i64_or(double a, double b) { return r64(wu64(a) | wu64(b)); }
static inline double wxc_i64_xor(double a, double b) { return r64(wu64(a) ^ wu64(b)); }
static inline double wxc_i64_shl(double a, double b) { return r64(wu64(a) << (wu64(b) & 63)); }
static inline double wxc_i64_shr_s(double a, double b) { return r64((uint64_t)(wi64(a) >> (wu64(b) & 63))); }
static inline double wxc_i64_shr_u(double a, double b) { return r64(wu64(a) >> (wu64(b) & 63)); }
static inline double wxc_i64_rotl(double a, double b) { return r64(wrotl64(wu64(a), (unsigned)(wu64(b) & 63))); }
static inline double wxc_i64_rotr(double a, double b) { return r64(wrotr64(wu64(a), (unsigned)(wu64(b) & 63))); }
static inline double wxc_f32_abs(double a) { return r32(wu32(a) & 0x7fffffffu); }
static inline double wxc_f32_neg(double a) { return r32(wu32(a) ^ 0x80000000u); }
static inline double wxc_f32_ceil(double a) { return rf32(std::ceil(wf32(a))); }
static inline double wxc_f32_floor(double a) { return rf32(std::floor(wf32(a))); }
static inline double wxc_f32_trunc(double a) { return rf32(std::trunc(wf32(a))); }
static inline double wxc_f32_nearest(double a) { return rf32(std::nearbyint(wf32(a))); }
static inline double wxc_f32_sqrt(double a) { return rf32(std::sqrt(wf32(a))); }
static inline double wxc_f32_add(double a, double b) { return rf32(wf32(a) + wf32(b)); }
static inline double wxc_f32_sub(double a, double b) { return rf32(wf32(a) - wf32(b)); }
static inline double wxc_f32_mul(double a, double b) { return rf32(wf32(a) * wf32(b)); }
static inline double wxc_f32_div(double a, double b) { return rf32(wf32(a) / wf32(b)); }
static inline double wxc_f32_min(double a, double b) { return rf32(wfmin(wf32(a), wf32(b))); }
static inline double wxc_f32_max(double a, double b) { return rf32(wfmax(wf32(a), wf32(b))); }
static inline double wxc_f32_copysign(double a, double b) { return r32((wu32(a) & 0x7fffffffu) | (wu32(b) & 0x80000000u)); }
static inline double wxc_f64_abs(double a) { return r64(wu64(a) & 0x7fffffffffffffffull); }
static inline double wxc_f64_neg(double a) { return r64(wu64(a) ^ 0x8000000000000000ull); }
static inline double wxc_f64_ceil(double a) { return std::ceil(a); }
static inline double wxc_f64_floor(double a) { return std::floor(a); }
static inline double wxc_f64_trunc(double a) { return std::trunc(a); }
static inline double wxc_f64_nearest(double a) { return std::nearbyint(a); }
static inline double wxc_f64_sqrt(double a) { return std::sqrt(a); }
static inline double wxc_f64_add(double a, double b) { return a + b; }
static inline double wxc_f64_sub(double a, double b) { return a - b; }
static inline double wxc_f64_mul(double a, double b) { return a * b; }
static inline double wxc_f64_div(double a, double b) { return a / b; }
static inline double wxc_f64_min(double a, double b) { return wfmin(a, b); }
static inline double wxc_f64_max(double a, double b) { return wfmax(a, b); }
static inline double wxc_f64_copysign(double a, double b) { return r64((wu64(a) & 0x7fffffffffffffffull) | (wu64(b) & 0x8000000000000000ull)); }
static inline double wxc_i32_wrap_i64(double a) { return r32((uint32_t)wu64(a)); }
static inline double wxc_i32_trunc_f32_s(double a) { return r32((uint32_t)(int32_t)wf32(a)); }
static inline double wxc_i32_trunc_f32_u(double a) { return r32((uint32_t)wf32(a)); }
static inline double wxc_i32_trunc_f64_s(double a) { return r32((uint32_t)(int32_t)a); }
static inline double wxc_i32_trunc_f64_u(double a) { return r32((uint32_t)a); }
static inline double wxc_i64_extend_i32_s(double a) { return r64((uint64_t)(int64_t)wi32(a)); }
static inline double wxc_i64_extend_i32_u(double a) { return r64((uint64_t)wu32(a)); }
static inline double wxc_i64_trunc_f32_s(double a) { return r64((uint64_t)(int64_t)wf32(a)); }
static inline double wxc_i64_trunc_f32_u(double a) { return r64((uint64_t)wf32(a)); }
static inline double wxc_i64_trunc_f64_s(double a) { return r64((uint64_t)(int64_t)a); }
static inline double wxc_i64_trunc_f64_u(double a) { return r64((uint64_t)a); }
static inline double wxc_f32_convert_i32_s(double a) { return rf32((float)wi32(a)); }
static inline double wxc_f32_convert_i32_u(double a) { return rf32((float)wu32(a)); }
static inline double wxc_f32_convert_i64_s(double a) { return rf32((float)wi64(a)); }
static inline double wxc_f32_convert_i64_u(double a) { return rf32((float)wu64(a)); }
static inline double wxc_f32_demote_f64(double a) { return rf32((float)a); }
static inline double wxc_f64_convert_i32_s(double a) { return (double)wi32(a); }
static inline double wxc_f64_convert_i32_u(double a) { return (double)wu32(a); }
static inline double wxc_f64_convert_i64_s(double a) { return (double)wi64(a); }
static inline double wxc_f64_convert_i64_u(double a) { return (double)wu64(a); }
static inline double wxc_f64_promote_f32(double a) { return (double)wf32(a); }
static inline double wxc_i32_extend8_s(double a) { return r32((uint32_t)(int32_t)(int8_t)(uint8_t)wu32(a)); }
static inline double wxc_i32_extend16_s(double a) { return r32((uint32_t)(int32_t)(int16_t)(uint16_t)wu32(a)); }
static inline double wxc_i64_extend8_s(double a) { return r64((uint64_t)(int64_t)(int8_t)(uint8_t)wu64(a)); }
static inline double wxc_i64_extend16_s(double a) { return r64((uint64_t)(int64_t)(int16_t)(uint16_t)wu64(a)); }
static inline double wxc_i64_extend32_s(double a) { return r64((uint64_t)(int64_t)(int32_t)(uint32_t)wu64(a)); }
static inline double wxc_i32_trunc_sat_f32_s(double a) { return r32((uint32_t)wsat_i32(wf32(a))); }
static inline double wxc_i32_trunc_sat_f32_u(double a) { return r32(wsat_u32(wf32(a))); }
static inline double wxc_i32_trunc_sat_f64_s(double a) { return r32((uint32_t)wsat_i32(a)); }
static inline double wxc_i32_trunc_sat_f64_u(double a) { return r32(wsat_u32(a)); }
static inline double wxc_i64_trunc_sat_f32_s(double a) { return r64((uint64_t)wsat_i64(wf32(a))); }
static inline double wxc_i64_trunc_sat_f32_u(double a) { return r64(wsat_u64(wf32(a))); }
static inline double wxc_i64_trunc_sat_f64_s(double a) { return r64((uint64_t)wsat_i64(a)); }
static inline double wxc_i64_trunc_sat_f64_u(double a) { return r64(wsat_u64(a)); }
"#
    );
    r
}

#[ranger::target(rust)]
#[inline(always)]
fn u32v(x: f64) -> u32 {
    x.to_bits() as u32
}
#[ranger::target(rust)]
#[inline(always)]
fn i32v(x: f64) -> i32 {
    x.to_bits() as u32 as i32
}
#[ranger::target(rust)]
#[inline(always)]
fn u64v(x: f64) -> u64 {
    x.to_bits()
}
#[ranger::target(rust)]
#[inline(always)]
fn i64v(x: f64) -> i64 {
    x.to_bits() as i64
}
#[ranger::target(rust)]
#[inline(always)]
fn f32v(x: f64) -> f32 {
    f32::from_bits(x.to_bits() as u32)
}
#[ranger::target(rust)]
#[inline(always)]
fn r32(u: u32) -> f64 {
    f64::from_bits(u as u64)
}
#[ranger::target(rust)]
#[inline(always)]
fn r64(u: u64) -> f64 {
    f64::from_bits(u)
}
#[ranger::target(rust)]
#[inline(always)]
fn rf32(f: f32) -> f64 {
    r32(f.to_bits())
}
#[ranger::target(rust)]
#[inline(always)]
fn rb(b: bool) -> f64 {
    r32(if b { 1 } else { 0 })
}
#[ranger::target(rust)]
fn fmin32(a: f32, b: f32) -> f32 {
    if a != a || b != b {
        return a + b;
    }
    if a == b {
        return if a.is_sign_negative() { a } else { b };
    }
    if a < b { a } else { b }
}
#[ranger::target(rust)]
fn fmax32(a: f32, b: f32) -> f32 {
    if a != a || b != b {
        return a + b;
    }
    if a == b {
        return if a.is_sign_negative() { b } else { a };
    }
    if a > b { a } else { b }
}
#[ranger::target(rust)]
fn fmin64(a: f64, b: f64) -> f64 {
    if a != a || b != b {
        return a + b;
    }
    if a == b {
        return if a.is_sign_negative() { a } else { b };
    }
    if a < b { a } else { b }
}
#[ranger::target(rust)]
fn fmax64(a: f64, b: f64) -> f64 {
    if a != a || b != b {
        return a + b;
    }
    if a == b {
        return if a.is_sign_negative() { b } else { a };
    }
    if a > b { a } else { b }
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_eqz(a: double) -> double {
    rb(u32v(a) == 0)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_eqz(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_eqz({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_eq(a: double, b: double) -> double {
    rb(u32v(a) == u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_eq(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_eq({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_ne(a: double, b: double) -> double {
    rb(u32v(a) != u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_ne(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_ne({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_lt_s(a: double, b: double) -> double {
    rb(i32v(a) < i32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_lt_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_lt_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_lt_u(a: double, b: double) -> double {
    rb(u32v(a) < u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_lt_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_lt_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_gt_s(a: double, b: double) -> double {
    rb(i32v(a) > i32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_gt_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_gt_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_gt_u(a: double, b: double) -> double {
    rb(u32v(a) > u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_gt_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_gt_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_le_s(a: double, b: double) -> double {
    rb(i32v(a) <= i32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_le_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_le_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_le_u(a: double, b: double) -> double {
    rb(u32v(a) <= u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_le_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_le_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_ge_s(a: double, b: double) -> double {
    rb(i32v(a) >= i32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_ge_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_ge_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_ge_u(a: double, b: double) -> double {
    rb(u32v(a) >= u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_ge_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_ge_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_eqz(a: double) -> double {
    rb(u64v(a) == 0)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_eqz(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_eqz({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_eq(a: double, b: double) -> double {
    rb(u64v(a) == u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_eq(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_eq({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_ne(a: double, b: double) -> double {
    rb(u64v(a) != u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_ne(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_ne({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_lt_s(a: double, b: double) -> double {
    rb(i64v(a) < i64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_lt_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_lt_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_lt_u(a: double, b: double) -> double {
    rb(u64v(a) < u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_lt_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_lt_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_gt_s(a: double, b: double) -> double {
    rb(i64v(a) > i64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_gt_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_gt_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_gt_u(a: double, b: double) -> double {
    rb(u64v(a) > u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_gt_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_gt_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_le_s(a: double, b: double) -> double {
    rb(i64v(a) <= i64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_le_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_le_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_le_u(a: double, b: double) -> double {
    rb(u64v(a) <= u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_le_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_le_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_ge_s(a: double, b: double) -> double {
    rb(i64v(a) >= i64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_ge_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_ge_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_ge_u(a: double, b: double) -> double {
    rb(u64v(a) >= u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_ge_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_ge_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_eq(a: double, b: double) -> double {
    rb(f32v(a) == f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_eq(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_eq({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_eq(a: double, b: double) -> double {
    rb(a == b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_eq(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_eq({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_ne(a: double, b: double) -> double {
    rb(f32v(a) != f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_ne(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_ne({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_ne(a: double, b: double) -> double {
    rb(a != b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_ne(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_ne({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_lt(a: double, b: double) -> double {
    rb(f32v(a) < f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_lt(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_lt({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_lt(a: double, b: double) -> double {
    rb(a < b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_lt(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_lt({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_gt(a: double, b: double) -> double {
    rb(f32v(a) > f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_gt(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_gt({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_gt(a: double, b: double) -> double {
    rb(a > b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_gt(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_gt({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_le(a: double, b: double) -> double {
    rb(f32v(a) <= f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_le(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_le({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_le(a: double, b: double) -> double {
    rb(a <= b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_le(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_le({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_ge(a: double, b: double) -> double {
    rb(f32v(a) >= f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_ge(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_ge({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_ge(a: double, b: double) -> double {
    rb(a >= b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_ge(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_ge({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_clz(a: double) -> double {
    r32(u32v(a).leading_zeros() as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_clz(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_clz({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_ctz(a: double) -> double {
    r32(u32v(a).trailing_zeros() as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_ctz(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_ctz({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_popcnt(a: double) -> double {
    r32(u32v(a).count_ones() as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_popcnt(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_popcnt({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_add(a: double, b: double) -> double {
    r32(u32v(a).wrapping_add(u32v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_add(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_add({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_sub(a: double, b: double) -> double {
    r32(u32v(a).wrapping_sub(u32v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_sub(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_sub({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_mul(a: double, b: double) -> double {
    r32(u32v(a).wrapping_mul(u32v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_mul(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_mul({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_div_s(a: double, b: double) -> double {
    r32(i32v(a).wrapping_div(i32v(b)) as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_div_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_div_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_div_u(a: double, b: double) -> double {
    r32(u32v(a) / u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_div_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_div_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_rem_s(a: double, b: double) -> double {
    r32(i32v(a).wrapping_rem(i32v(b)) as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_rem_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_rem_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_rem_u(a: double, b: double) -> double {
    r32(u32v(a) % u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_rem_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_rem_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_and(a: double, b: double) -> double {
    r32(u32v(a) & u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_and(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_and({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_or(a: double, b: double) -> double {
    r32(u32v(a) | u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_or(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_or({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_xor(a: double, b: double) -> double {
    r32(u32v(a) ^ u32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_xor(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_xor({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_shl(a: double, b: double) -> double {
    r32(u32v(a).wrapping_shl(u32v(b) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_shl(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_shl({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_shr_s(a: double, b: double) -> double {
    r32(i32v(a).wrapping_shr(u32v(b) as u32) as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_shr_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_shr_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_shr_u(a: double, b: double) -> double {
    r32(u32v(a).wrapping_shr(u32v(b) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_shr_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_shr_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_rotl(a: double, b: double) -> double {
    r32(u32v(a).rotate_left((u32v(b) % 32) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_rotl(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_rotl({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_rotr(a: double, b: double) -> double {
    r32(u32v(a).rotate_right((u32v(b) % 32) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_rotr(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_rotr({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_clz(a: double) -> double {
    r64(u64v(a).leading_zeros() as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_clz(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_clz({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_ctz(a: double) -> double {
    r64(u64v(a).trailing_zeros() as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_ctz(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_ctz({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_popcnt(a: double) -> double {
    r64(u64v(a).count_ones() as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_popcnt(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_popcnt({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_add(a: double, b: double) -> double {
    r64(u64v(a).wrapping_add(u64v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_add(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_add({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_sub(a: double, b: double) -> double {
    r64(u64v(a).wrapping_sub(u64v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_sub(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_sub({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_mul(a: double, b: double) -> double {
    r64(u64v(a).wrapping_mul(u64v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_mul(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_mul({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_div_s(a: double, b: double) -> double {
    r64(i64v(a).wrapping_div(i64v(b)) as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_div_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_div_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_div_u(a: double, b: double) -> double {
    r64(u64v(a) / u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_div_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_div_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_rem_s(a: double, b: double) -> double {
    r64(i64v(a).wrapping_rem(i64v(b)) as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_rem_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_rem_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_rem_u(a: double, b: double) -> double {
    r64(u64v(a) % u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_rem_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_rem_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_and(a: double, b: double) -> double {
    r64(u64v(a) & u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_and(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_and({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_or(a: double, b: double) -> double {
    r64(u64v(a) | u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_or(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_or({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_xor(a: double, b: double) -> double {
    r64(u64v(a) ^ u64v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_xor(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_xor({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_shl(a: double, b: double) -> double {
    r64(u64v(a).wrapping_shl(u64v(b) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_shl(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_shl({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_shr_s(a: double, b: double) -> double {
    r64(i64v(a).wrapping_shr(u64v(b) as u32) as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_shr_s(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_shr_s({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_shr_u(a: double, b: double) -> double {
    r64(u64v(a).wrapping_shr(u64v(b) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_shr_u(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_shr_u({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_rotl(a: double, b: double) -> double {
    r64(u64v(a).rotate_left((u64v(b) % 64) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_rotl(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_rotl({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_rotr(a: double, b: double) -> double {
    r64(u64v(a).rotate_right((u64v(b) % 64) as u32))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_rotr(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_rotr({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_abs(a: double) -> double {
    r32(u32v(a) & 0x7fffffff)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_abs(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_abs({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_neg(a: double) -> double {
    r32(u32v(a) ^ 0x80000000)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_neg(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_neg({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_ceil(a: double) -> double {
    rf32(f32v(a).ceil())
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_ceil(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_ceil({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_floor(a: double) -> double {
    rf32(f32v(a).floor())
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_floor(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_floor({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_trunc(a: double) -> double {
    rf32(f32v(a).trunc())
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_trunc(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_trunc({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_nearest(a: double) -> double {
    rf32(f32v(a).round_ties_even())
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_nearest(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_nearest({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_sqrt(a: double) -> double {
    rf32(f32v(a).sqrt())
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_sqrt(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_sqrt({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_add(a: double, b: double) -> double {
    rf32(f32v(a) + f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_add(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_add({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_sub(a: double, b: double) -> double {
    rf32(f32v(a) - f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_sub(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_sub({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_mul(a: double, b: double) -> double {
    rf32(f32v(a) * f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_mul(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_mul({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_div(a: double, b: double) -> double {
    rf32(f32v(a) / f32v(b))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_div(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_div({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_min(a: double, b: double) -> double {
    rf32(fmin32(f32v(a), f32v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_min(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_min({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_max(a: double, b: double) -> double {
    rf32(fmax32(f32v(a), f32v(b)))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_max(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_max({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_copysign(a: double, b: double) -> double {
    r32((u32v(a) & 0x7fffffff) | (u32v(b) & 0x80000000))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_copysign(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_copysign({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_abs(a: double) -> double {
    r64(u64v(a) & 0x7fffffffffffffff)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_abs(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_abs({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_neg(a: double) -> double {
    r64(u64v(a) ^ 0x8000000000000000)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_neg(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_neg({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_ceil(a: double) -> double {
    a.ceil()
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_ceil(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_ceil({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_floor(a: double) -> double {
    a.floor()
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_floor(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_floor({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_trunc(a: double) -> double {
    a.trunc()
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_trunc(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_trunc({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_nearest(a: double) -> double {
    a.round_ties_even()
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_nearest(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_nearest({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_sqrt(a: double) -> double {
    a.sqrt()
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_sqrt(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_sqrt({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_add(a: double, b: double) -> double {
    a + b
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_add(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_add({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_sub(a: double, b: double) -> double {
    a - b
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_sub(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_sub({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_mul(a: double, b: double) -> double {
    a * b
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_mul(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_mul({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_div(a: double, b: double) -> double {
    a / b
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_div(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_div({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_min(a: double, b: double) -> double {
    fmin64(a, b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_min(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_min({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_max(a: double, b: double) -> double {
    fmax64(a, b)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_max(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_max({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_copysign(a: double, b: double) -> double {
    r64((u64v(a) & 0x7fffffffffffffff) | (u64v(b) & 0x8000000000000000))
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_copysign(a: double, b: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_copysign({a}, {b})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_wrap_i64(a: double) -> double {
    r32(u64v(a) as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_wrap_i64(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_wrap_i64({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_f32_s(a: double) -> double {
    r32(f32v(a) as i32 as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_f32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_f32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_f32_u(a: double) -> double {
    r32(f32v(a) as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_f32_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_f32_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_f64_s(a: double) -> double {
    r32(a as i32 as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_f64_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_f64_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_f64_u(a: double) -> double {
    r32(a as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_f64_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_f64_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_extend_i32_s(a: double) -> double {
    r64(i32v(a) as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_extend_i32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_extend_i32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_extend_i32_u(a: double) -> double {
    r64(u32v(a) as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_extend_i32_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_extend_i32_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_f32_s(a: double) -> double {
    r64(f32v(a) as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_f32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_f32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_f32_u(a: double) -> double {
    r64(f32v(a) as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_f32_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_f32_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_f64_s(a: double) -> double {
    r64(a as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_f64_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_f64_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_f64_u(a: double) -> double {
    r64(a as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_f64_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_f64_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_convert_i32_s(a: double) -> double {
    rf32(i32v(a) as f32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_convert_i32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_convert_i32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_convert_i32_u(a: double) -> double {
    rf32(u32v(a) as f32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_convert_i32_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_convert_i32_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_convert_i64_s(a: double) -> double {
    rf32(i64v(a) as f32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_convert_i64_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_convert_i64_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_convert_i64_u(a: double) -> double {
    rf32(u64v(a) as f32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_convert_i64_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_convert_i64_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f32_demote_f64(a: double) -> double {
    rf32(a as f32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f32_demote_f64(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f32_demote_f64({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_convert_i32_s(a: double) -> double {
    i32v(a) as f64
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_convert_i32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_convert_i32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_convert_i32_u(a: double) -> double {
    u32v(a) as f64
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_convert_i32_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_convert_i32_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_convert_i64_s(a: double) -> double {
    i64v(a) as f64
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_convert_i64_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_convert_i64_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_convert_i64_u(a: double) -> double {
    u64v(a) as f64
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_convert_i64_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_convert_i64_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_f64_promote_f32(a: double) -> double {
    f32v(a) as f64
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_f64_promote_f32(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_f64_promote_f32({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_extend8_s(a: double) -> double {
    r32(u32v(a) as u8 as i8 as i32 as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_extend8_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_extend8_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_extend16_s(a: double) -> double {
    r32(u32v(a) as u16 as i16 as i32 as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_extend16_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_extend16_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_extend8_s(a: double) -> double {
    r64(u64v(a) as u8 as i8 as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_extend8_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_extend8_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_extend16_s(a: double) -> double {
    r64(u64v(a) as u16 as i16 as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_extend16_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_extend16_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_extend32_s(a: double) -> double {
    r64(u64v(a) as u32 as i32 as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_extend32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_extend32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f32_s(a: double) -> double {
    r32(f32v(a) as i32 as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_sat_f32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f32_u(a: double) -> double {
    r32(f32v(a) as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f32_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_sat_f32_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f64_s(a: double) -> double {
    r32(a as i32 as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f64_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_sat_f64_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f64_u(a: double) -> double {
    r32(a as u32)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i32_trunc_sat_f64_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i32_trunc_sat_f64_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f32_s(a: double) -> double {
    r64(f32v(a) as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f32_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_sat_f32_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f32_u(a: double) -> double {
    r64(f32v(a) as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f32_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_sat_f32_u({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f64_s(a: double) -> double {
    r64(a as i64 as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f64_s(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_sat_f64_s({a})");
    r
}

#[ranger::target(rust)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f64_u(a: double) -> double {
    r64(a as u64)
}
#[ranger::target(cpp)]
#[inline(always)]
pub fn wx_i64_trunc_sat_f64_u(a: double) -> double {
    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_i64_trunc_sat_f64_u({a})");
    r
}


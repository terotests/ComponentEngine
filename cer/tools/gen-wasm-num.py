#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# Writes cer/src/wasm_num.rs: WebAssembly's numeric instructions as one
# function each, over a value slot (a double holding the value's 64 bits:
# an i32 / f32 zero-extended, an i64 / f64 as it is), for Rust and for the
# C++ build (whose Ranger `int` is 32 bits, so the bits go through double).
# Also prints the interpreter's match arms for them (wasmx.rs run loop).
#
#   python3 cer/tools/gen-wasm-num.py > cer/src/wasm_num.rs
import sys

# (opcode, name, arity, rust expr, c++ expr)
OPS = []
def op(code, name, ar, rs, cc):
    OPS.append((code, name, ar, rs, cc))

I32CMP = [(0x46,'eq','==','u'),(0x47,'ne','!=','u'),(0x48,'lt_s','<','i'),(0x49,'lt_u','<','u'),(0x4a,'gt_s','>','i'),(0x4b,'gt_u','>','u'),(0x4c,'le_s','<=','i'),(0x4d,'le_u','<=','u'),(0x4e,'ge_s','>=','i'),(0x4f,'ge_u','>=','u')]
op(0x45,'i32_eqz',1,'rb(u32v(a) == 0)','rb(wu32(a) == 0)')
for c,n,o,s in I32CMP:
    op(c,'i32_'+n,2,f'rb({s}32v(a) {o} {s}32v(b))',f'rb(w{s}32(a) {o} w{s}32(b))')
op(0x50,'i64_eqz',1,'rb(u64v(a) == 0)','rb(wu64(a) == 0)')
for c,n,o,s in I32CMP:
    op(c+11,'i64_'+n,2,f'rb({s}64v(a) {o} {s}64v(b))',f'rb(w{s}64(a) {o} w{s}64(b))')
FCMP=[('eq','=='),('ne','!='),('lt','<'),('gt','>'),('le','<='),('ge','>=')]
for k,(n,o) in enumerate(FCMP):
    op(0x5b+k,'f32_'+n,2,f'rb(f32v(a) {o} f32v(b))',f'rb(wf32(a) {o} wf32(b))')
    op(0x61+k,'f64_'+n,2,f'rb(a {o} b)',f'rb(a {o} b)')
for base,w,S,U in [(0x67,32,'i32','u32'),(0x79,64,'i64','u64')]:
    t=str(w)
    R='r'+t
    op(base,S+'_clz',1,f'{R}(u{t}v(a).leading_zeros() as u{t})',f'{R}(wclz{t}(wu{t}(a)))')
    op(base+1,S+'_ctz',1,f'{R}(u{t}v(a).trailing_zeros() as u{t})',f'{R}(wctz{t}(wu{t}(a)))')
    op(base+2,S+'_popcnt',1,f'{R}(u{t}v(a).count_ones() as u{t})',f'{R}((uint{t}_t)__builtin_popcountll(wu{t}(a)))')
    op(base+3,S+'_add',2,f'{R}(u{t}v(a).wrapping_add(u{t}v(b)))',f'{R}(wu{t}(a) + wu{t}(b))')
    op(base+4,S+'_sub',2,f'{R}(u{t}v(a).wrapping_sub(u{t}v(b)))',f'{R}(wu{t}(a) - wu{t}(b))')
    op(base+5,S+'_mul',2,f'{R}(u{t}v(a).wrapping_mul(u{t}v(b)))',f'{R}(wu{t}(a) * wu{t}(b))')
    op(base+6,S+'_div_s',2,f'{R}(i{t}v(a).wrapping_div(i{t}v(b)) as u{t})',f'{R}((uint{t}_t)(wi{t}(a) / wi{t}(b)))')
    op(base+7,S+'_div_u',2,f'{R}(u{t}v(a) / u{t}v(b))',f'{R}(wu{t}(a) / wu{t}(b))')
    op(base+8,S+'_rem_s',2,f'{R}(i{t}v(a).wrapping_rem(i{t}v(b)) as u{t})',f'{R}(wi{t}(b) == -1 ? 0 : (uint{t}_t)(wi{t}(a) % wi{t}(b)))')
    op(base+9,S+'_rem_u',2,f'{R}(u{t}v(a) % u{t}v(b))',f'{R}(wu{t}(a) % wu{t}(b))')
    op(base+10,S+'_and',2,f'{R}(u{t}v(a) & u{t}v(b))',f'{R}(wu{t}(a) & wu{t}(b))')
    op(base+11,S+'_or',2,f'{R}(u{t}v(a) | u{t}v(b))',f'{R}(wu{t}(a) | wu{t}(b))')
    op(base+12,S+'_xor',2,f'{R}(u{t}v(a) ^ u{t}v(b))',f'{R}(wu{t}(a) ^ wu{t}(b))')
    op(base+13,S+'_shl',2,f'{R}(u{t}v(a).wrapping_shl(u{t}v(b) as u32))',f'{R}(wu{t}(a) << (wu{t}(b) & {w-1}))')
    op(base+14,S+'_shr_s',2,f'{R}(i{t}v(a).wrapping_shr(u{t}v(b) as u32) as u{t})',f'{R}((uint{t}_t)(wi{t}(a) >> (wu{t}(b) & {w-1})))')
    op(base+15,S+'_shr_u',2,f'{R}(u{t}v(a).wrapping_shr(u{t}v(b) as u32))',f'{R}(wu{t}(a) >> (wu{t}(b) & {w-1}))')
    op(base+16,S+'_rotl',2,f'{R}(u{t}v(a).rotate_left((u{t}v(b) % {w}) as u32))',f'{R}(wrotl{t}(wu{t}(a), (unsigned)(wu{t}(b) & {w-1})))')
    op(base+17,S+'_rotr',2,f'{R}(u{t}v(a).rotate_right((u{t}v(b) % {w}) as u32))',f'{R}(wrotr{t}(wu{t}(a), (unsigned)(wu{t}(b) & {w-1})))')
# floats
op(0x8b,'f32_abs',1,'r32(u32v(a) & 0x7fffffff)','r32(wu32(a) & 0x7fffffffu)')
op(0x8c,'f32_neg',1,'r32(u32v(a) ^ 0x80000000)','r32(wu32(a) ^ 0x80000000u)')
op(0x8d,'f32_ceil',1,'rf32(f32v(a).ceil())','rf32(std::ceil(wf32(a)))')
op(0x8e,'f32_floor',1,'rf32(f32v(a).floor())','rf32(std::floor(wf32(a)))')
op(0x8f,'f32_trunc',1,'rf32(f32v(a).trunc())','rf32(std::trunc(wf32(a)))')
op(0x90,'f32_nearest',1,'rf32(f32v(a).round_ties_even())','rf32(std::nearbyint(wf32(a)))')
op(0x91,'f32_sqrt',1,'rf32(f32v(a).sqrt())','rf32(std::sqrt(wf32(a)))')
op(0x92,'f32_add',2,'rf32(f32v(a) + f32v(b))','rf32(wf32(a) + wf32(b))')
op(0x93,'f32_sub',2,'rf32(f32v(a) - f32v(b))','rf32(wf32(a) - wf32(b))')
op(0x94,'f32_mul',2,'rf32(f32v(a) * f32v(b))','rf32(wf32(a) * wf32(b))')
op(0x95,'f32_div',2,'rf32(f32v(a) / f32v(b))','rf32(wf32(a) / wf32(b))')
op(0x96,'f32_min',2,'rf32(fmin32(f32v(a), f32v(b)))','rf32(wfmin(wf32(a), wf32(b)))')
op(0x97,'f32_max',2,'rf32(fmax32(f32v(a), f32v(b)))','rf32(wfmax(wf32(a), wf32(b)))')
op(0x98,'f32_copysign',2,'r32((u32v(a) & 0x7fffffff) | (u32v(b) & 0x80000000))','r32((wu32(a) & 0x7fffffffu) | (wu32(b) & 0x80000000u))')
op(0x99,'f64_abs',1,'r64(u64v(a) & 0x7fffffffffffffff)','r64(wu64(a) & 0x7fffffffffffffffull)')
op(0x9a,'f64_neg',1,'r64(u64v(a) ^ 0x8000000000000000)','r64(wu64(a) ^ 0x8000000000000000ull)')
op(0x9b,'f64_ceil',1,'a.ceil()','std::ceil(a)')
op(0x9c,'f64_floor',1,'a.floor()','std::floor(a)')
op(0x9d,'f64_trunc',1,'a.trunc()','std::trunc(a)')
op(0x9e,'f64_nearest',1,'a.round_ties_even()','std::nearbyint(a)')
op(0x9f,'f64_sqrt',1,'a.sqrt()','std::sqrt(a)')
op(0xa0,'f64_add',2,'a + b','a + b')
op(0xa1,'f64_sub',2,'a - b','a - b')
op(0xa2,'f64_mul',2,'a * b','a * b')
op(0xa3,'f64_div',2,'a / b','a / b')
op(0xa4,'f64_min',2,'fmin64(a, b)','wfmin(a, b)')
op(0xa5,'f64_max',2,'fmax64(a, b)','wfmax(a, b)')
op(0xa6,'f64_copysign',2,'r64((u64v(a) & 0x7fffffffffffffff) | (u64v(b) & 0x8000000000000000))','r64((wu64(a) & 0x7fffffffffffffffull) | (wu64(b) & 0x8000000000000000ull))')
# conversions (the trapping truncations are checked before: trunc_bad)
op(0xa7,'i32_wrap_i64',1,'r32(u64v(a) as u32)','r32((uint32_t)wu64(a))')
op(0xa8,'i32_trunc_f32_s',1,'r32(f32v(a) as i32 as u32)','r32((uint32_t)(int32_t)wf32(a))')
op(0xa9,'i32_trunc_f32_u',1,'r32(f32v(a) as u32)','r32((uint32_t)wf32(a))')
op(0xaa,'i32_trunc_f64_s',1,'r32(a as i32 as u32)','r32((uint32_t)(int32_t)a)')
op(0xab,'i32_trunc_f64_u',1,'r32(a as u32)','r32((uint32_t)a)')
op(0xac,'i64_extend_i32_s',1,'r64(i32v(a) as i64 as u64)','r64((uint64_t)(int64_t)wi32(a))')
op(0xad,'i64_extend_i32_u',1,'r64(u32v(a) as u64)','r64((uint64_t)wu32(a))')
op(0xae,'i64_trunc_f32_s',1,'r64(f32v(a) as i64 as u64)','r64((uint64_t)(int64_t)wf32(a))')
op(0xaf,'i64_trunc_f32_u',1,'r64(f32v(a) as u64)','r64((uint64_t)wf32(a))')
op(0xb0,'i64_trunc_f64_s',1,'r64(a as i64 as u64)','r64((uint64_t)(int64_t)a)')
op(0xb1,'i64_trunc_f64_u',1,'r64(a as u64)','r64((uint64_t)a)')
op(0xb2,'f32_convert_i32_s',1,'rf32(i32v(a) as f32)','rf32((float)wi32(a))')
op(0xb3,'f32_convert_i32_u',1,'rf32(u32v(a) as f32)','rf32((float)wu32(a))')
op(0xb4,'f32_convert_i64_s',1,'rf32(i64v(a) as f32)','rf32((float)wi64(a))')
op(0xb5,'f32_convert_i64_u',1,'rf32(u64v(a) as f32)','rf32((float)wu64(a))')
op(0xb6,'f32_demote_f64',1,'rf32(a as f32)','rf32((float)a)')
op(0xb7,'f64_convert_i32_s',1,'i32v(a) as f64','(double)wi32(a)')
op(0xb8,'f64_convert_i32_u',1,'u32v(a) as f64','(double)wu32(a)')
op(0xb9,'f64_convert_i64_s',1,'i64v(a) as f64','(double)wi64(a)')
op(0xba,'f64_convert_i64_u',1,'u64v(a) as f64','(double)wu64(a)')
op(0xbb,'f64_promote_f32',1,'f32v(a) as f64','(double)wf32(a)')
op(0xc0,'i32_extend8_s',1,'r32(u32v(a) as u8 as i8 as i32 as u32)','r32((uint32_t)(int32_t)(int8_t)(uint8_t)wu32(a))')
op(0xc1,'i32_extend16_s',1,'r32(u32v(a) as u16 as i16 as i32 as u32)','r32((uint32_t)(int32_t)(int16_t)(uint16_t)wu32(a))')
op(0xc2,'i64_extend8_s',1,'r64(u64v(a) as u8 as i8 as i64 as u64)','r64((uint64_t)(int64_t)(int8_t)(uint8_t)wu64(a))')
op(0xc3,'i64_extend16_s',1,'r64(u64v(a) as u16 as i16 as i64 as u64)','r64((uint64_t)(int64_t)(int16_t)(uint16_t)wu64(a))')
op(0xc4,'i64_extend32_s',1,'r64(u64v(a) as u32 as i32 as i64 as u64)','r64((uint64_t)(int64_t)(int32_t)(uint32_t)wu64(a))')
# saturating truncations (0xFC 0..7): Rust's `as` saturates
SAT=[('i32_trunc_sat_f32_s','r32(f32v(a) as i32 as u32)','r32((uint32_t)wsat_i32(wf32(a)))'),
     ('i32_trunc_sat_f32_u','r32(f32v(a) as u32)','r32(wsat_u32(wf32(a)))'),
     ('i32_trunc_sat_f64_s','r32(a as i32 as u32)','r32((uint32_t)wsat_i32(a))'),
     ('i32_trunc_sat_f64_u','r32(a as u32)','r32(wsat_u32(a))'),
     ('i64_trunc_sat_f32_s','r64(f32v(a) as i64 as u64)','r64((uint64_t)wsat_i64(wf32(a)))'),
     ('i64_trunc_sat_f32_u','r64(f32v(a) as u64)','r64(wsat_u64(wf32(a)))'),
     ('i64_trunc_sat_f64_s','r64(a as i64 as u64)','r64((uint64_t)wsat_i64(a))'),
     ('i64_trunc_sat_f64_u','r64(a as u64)','r64(wsat_u64(a))')]
for k,(n,r,c) in enumerate(SAT):
    op(0x200+k,n,1,r,c)

CPP_RT = r'''#include <cstdint>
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
'''

def main():
    o = sys.stdout
    o.write('// SPDX-License-Identifier: AGPL-3.0-or-later\n')
    o.write('// Written by cer/tools/gen-wasm-num.py: do not edit by hand.\n')
    o.write('// WebAssembly\'s numeric instructions, one function each, over value\n')
    o.write('// slots: a double holding the value\'s 64 bits (i32 and f32 zero-extended,\n')
    o.write('// i64 and f64 as they are). Rust works on the bits; the C++ build, whose\n')
    o.write('// Ranger `int` is 32 bits, calls the inline functions of wx_rt().\n\n')
    o.write('use ranger::prelude::*;\n\n')
    o.write('/// The C++ runtime of the numeric instructions, written once at the top of\n/// the generated file.\n')
    o.write('#[ranger::target(cpp)]\npub fn wx_rt() -> int {\n    let r: int = ranger::native!(\n        rust: 0,\n        cpp: "0",\n        cpp_polyfill: r#"')
    o.write(CPP_RT)
    for (c,n,ar,rs,cc) in OPS:
        args = 'double a' if ar==1 else 'double a, double b'
        o.write(f'static inline double wxc_{n}({args}) {{ return {cc}; }}\n')
    o.write('"#\n    );\n    r\n}\n\n')
    # rust primitives
    o.write('''#[ranger::target(rust)]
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

''')
    for (c,n,ar,rs,cc) in OPS:
        params = 'a: double' if ar==1 else 'a: double, b: double'
        cargs = '{a}' if ar==1 else '{a}, {b}'
        o.write(f'#[ranger::target(rust)]\n#[inline(always)]\npub fn wx_{n}({params}) -> double {{\n    {rs}\n}}\n')
        o.write(f'#[ranger::target(cpp)]\n#[inline(always)]\npub fn wx_{n}({params}) -> double {{\n    let r: double = ranger::native!(rust: 0.0, cpp: "wxc_{n}({cargs})");\n    r\n}}\n\n')

def arms():
    o = sys.stdout
    trapping = set([0x6d,0x6e,0x6f,0x70,0x7f,0x80,0x81,0x82,0xa8,0xa9,0xaa,0xab,0xae,0xaf,0xb0,0xb1,0xbc,0xbd,0xbe,0xbf])
    for (c,n,ar,rs,cc) in OPS:
        if c in trapping:
            continue
        code = c + 256 if c < 0x200 else c - 0x200 + 600
        if ar == 1:
            o.write(f'                {code} => {{\n                    // {n}\n                    st[fp + code[pc + 1] as usize] = wx_{n}(st[fp + code[pc + 2] as usize]);\n                    pc += 3;\n                }}\n')
        else:
            o.write(f'                {code} => {{\n                    // {n}\n                    st[fp + code[pc + 1] as usize] = wx_{n}(st[fp + code[pc + 2] as usize], st[fp + code[pc + 3] as usize]);\n                    pc += 4;\n                }}\n')

if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--arms':
        arms()
    elif len(sys.argv) > 1 and sys.argv[1] == '--list':
        for (c,n,ar,rs,cc) in OPS:
            print(hex(c), n, ar)
    else:
        main()

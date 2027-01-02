// SPDX-License-Identifier: AGPL-3.0-or-later
//! JavaScript strings are sequences of UTF-16 units; ours are Rust strings
//! (UTF-8). Positions here are UTF-16 positions, as JavaScript counts them.
//! An ASCII string (the common case) is indexed by its bytes directly.
//!
//! A lone surrogate (a unit 0xd800..0xdfff with no partner) cannot be in
//! a Rust string, so Rust keeps unit u as the character U+10F800 + (u -
//! 0xd800), the last 2048 code points of plane 16 (private use): one unit
//! long here, and a high one joined to a low one becomes the pair's real
//! character (join_fix). Real text in U+10F800..U+10FFFF reads as lone
//! surrogates. Targets with UTF-16 strings keep them as they are; the
//! others write U+FFFD.

use ranger::prelude::*;

pub fn is_ascii(s: &str) -> bool {
    let r: bool = ranger::native!(
        rust: { ascii_scan(s) },
        es6: "/^[\\x00-\\x7f]*$/.test({s})",
    );
    r
}

#[ranger::target(rust)]
fn ascii_scan(s: &str) -> bool {
    s.is_ascii()
}

#[ranger::target(cpp)]
fn ascii_scan(s: &str) -> bool {
    let r: bool = ranger::native!(rust: false, cpp: "r_ascii({s})", cpp_polyfill: r#"#include <cstdint>
#include <cstring>
#include <string>
static inline bool r_ascii(const std::string& s) {
  const char* p = s.data(); size_t n = s.size(), i = 0;
  for (; i + 8 <= n; i += 8) { uint64_t w; std::memcpy(&w, p + i, 8); if (w & 0x8080808080808080ull) { return false; } }
  for (; i < n; i++) { if ((unsigned char)p[i] >= 128) { return false; } }
  return true;
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn ascii_scan(s: &str) -> bool {
    for b in s.bytes() {
        if b >= 128 {
            return false;
        }
    }
    true
}

pub fn units(s: &str) -> Vec<int> {
    let r: Vec<int> = ranger::native!(rust: { units_of(s) }, es6: "Array.from({{ length: {s}.length }}, (_, i) => {s}.charCodeAt(i))");
    r
}

/// `s`'s UTF-16 units into `out` (its buffer reused in Rust: a regex test
/// on many short strings does not allocate for each)
#[ranger::target(rust)]
pub fn units_into(s: &str, out: &mut Vec<int>) {
    out.clear();
    if is_ascii(s) {
        out.extend(s.bytes().map(|b| b as int));
        return;
    }
    for c in s.chars() {
        let cp = c as int;
        if cp >= LONE {
            out.push(cp - LONE + 0xd800);
        } else if cp >= 0x10000 {
            let v = cp - 0x10000;
            out.push(0xd800 + (v >> 10));
            out.push(0xdc00 + (v & 0x3ff));
        } else {
            out.push(cp);
        }
    }
}

#[ranger::target(cpp)]
pub fn units_into(s: &str, out: &mut Vec<int>) {
    let done: bool = ranger::native!(rust: false, cpp: "r_units_into({s}, {out})", cpp_polyfill: r#"#include <string>
#include <vector>
// an ASCII text's units into the kept buffer; false for any other
static inline bool r_units_into(const std::string& s, std::vector<int>& out) {
  const size_t n = s.size(); out.resize(n);
  const unsigned char* p = (const unsigned char*)s.data(); int* q = out.data(); unsigned any = 0;
  for (size_t i = 0; i < n; i++) { q[i] = p[i]; any |= p[i]; }
  return any < 128;
}
"#);
    if !done {
        *out = units(s);
    }
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn units_into(s: &str, out: &mut Vec<int>) {
    *out = units(s);
}

/// Rust: an ASCII string's bytes in one go (vectorised)
#[ranger::target(rust)]
fn ascii_units(s: &str) -> Vec<int> {
    s.bytes().map(|b| b as int).collect()
}

#[ranger::target(cpp)]
fn ascii_units(s: &str) -> Vec<int> {
    let r: Vec<int> = ranger::native!(rust: Vec::new(), cpp: "r_ascii_units({s})", cpp_polyfill: r#"#include <string>
#include <vector>
static inline std::vector<int> r_ascii_units(const std::string& s) {
  const unsigned char* p = (const unsigned char*)s.data();
  return std::vector<int>(p, p + s.size());
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn ascii_units(s: &str) -> Vec<int> {
    let mut out: Vec<int> = Vec::with_capacity(s.as_bytes().len());
    for b in s.bytes() {
        out.push(b as int);
    }
    out
}

fn units_of(s: &str) -> Vec<int> {
    if is_ascii(s) {
        return ascii_units(s);
    }
    let mut out: Vec<int> = Vec::with_capacity(s.as_bytes().len());
    for c in s.chars() {
        let cp = c as int;
        // a stand-in only where the target has them (Rust): elsewhere
        // U+10F800..U+10FFFF are characters like any other (`cp >= LONE`
        // read U+10FFFF as a lone 0xdfff on C#, and a regex class up to it
        // was "out of order")
        let lu = lone_unit(cp);
        if lu >= 0 {
            out.push(lu);
        } else if cp >= 0x10000 {
            let v = cp - 0x10000;
            out.push(0xd800 + (v >> 10));
            out.push(0xdc00 + (v & 0x3ff));
        } else {
            out.push(cp);
        }
    }
    out
}

pub fn from_units(u: &Vec<int>, a: int, b: int) -> String {
    let mut s = String::new();
    let mut i = a;
    while i < b {
        let c = u[i as usize];
        if c >= 0xd800 && c <= 0xdbff && i + 1 < b {
            let d = u[(i + 1) as usize];
            if d >= 0xdc00 && d <= 0xdfff {
                let cp = 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00);
                push_code(&mut s, cp);
                i += 2;
                continue;
            }
        }
        push_cp(&mut s, c);
        i += 1;
    }
    s
}

/// from_units(u, a, b) where u = units(s): for an ASCII s (as many bytes
/// as units) the bytes [a, b) themselves.
pub fn sub_units(s: &str, u: &Vec<int>, a: int, b: int) -> String {
    let r: String = ranger::native!(rust: { sub_units_of(s, u, a, b) }, es6: "{s}.slice({a}, {b})");
    r
}

fn sub_units_of(s: &str, u: &Vec<int>, a: int, b: int) -> String {
    if s.as_bytes().len() == u.len() && a >= 0 && a <= b && (b as usize) <= u.len() {
        return String::from(&s[(a as usize)..(b as usize)]);
    }
    from_units(u, a, b)
}

/// The first code point that stands for a lone surrogate (Rust).
pub const LONE: int = 0x10f800;

/// An ASCII character pushed as one byte, where the target can (C++: no
/// character string made for it, push_cp's general path); false where not.
#[ranger::target(rust)]
fn push_ascii(s: &mut String, cp: int) -> bool {
    s.push(cp as u8 as char);
    true
}

#[ranger::target(cpp)]
fn push_ascii(s: &mut String, cp: int) -> bool {
    let r: bool = ranger::native!(rust: { s.push(cp as u8 as char); true }, cpp: "({s}.push_back((char){cp}), true)");
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn push_ascii(_s: &mut String, _cp: int) -> bool {
    false
}

/// A character of a Rust string (a stand-in stays itself), or a unit
/// 0xd800..0xdfff on its own.
pub fn push_cp(s: &mut String, cp: int) {
    if cp >= 0 && cp < 0x80 && push_ascii(s, cp) {
        return;
    }
    match char::from_u32(cp as u32) {
        Some(c) => s.push(c),
        None => push_lone(s, cp),
    }
}

/// A JavaScript code point (from units, an escape, fromCodePoint): one in
/// U+10F800..U+10FFFF is kept as its two units' stand-ins (Rust), since as
/// itself it would read as a lone surrogate.
pub fn push_code(s: &mut String, cp: int) {
    if cp >= LONE && cp <= 0x10ffff && lone_unit(cp) >= 0 {
        let v = cp - 0x10000;
        push_lone(s, 0xd800 + (v >> 10));
        push_lone(s, 0xdc00 + (v & 0x3ff));
        return;
    }
    push_cp(s, cp);
}

/// The unit a stand-in character keeps (Rust), else -1.
#[ranger::target(rust)]
pub fn lone_unit(cp: int) -> int {
    if cp >= LONE && cp <= 0x10ffff {
        cp - LONE + 0xd800
    } else {
        -1
    }
}

/// C#: a lone surrogate is a char of its own, read as its unit.
#[ranger::target(csharp)]
pub fn lone_unit(cp: int) -> int {
    if cp >= 0xd800 && cp <= 0xdfff {
        cp
    } else {
        -1
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, dart, scala, php, swift6)]
pub fn lone_unit(_cp: int) -> int {
    -1
}

/// A unit 0xd800..0xdfff on its own (Rust: its plane-16 stand-in)
#[ranger::target(rust)]
fn push_lone(s: &mut String, cp: int) {
    if cp >= 0xd800 && cp <= 0xdfff {
        s.push(char::from_u32((LONE + cp - 0xd800) as u32).unwrap());
    } else {
        s.push('\u{fffd}');
    }
}

/// C#: strings are UTF-16, so the unit is kept as itself.
#[ranger::target(csharp)]
fn push_lone(s: &mut String, cp: int) {
    if cp >= 0xd800 && cp <= 0xdfff {
        s.push_str(&unit_str(cp));
    } else {
        s.push('\u{fffd}');
    }
}

#[ranger::target(csharp)]
fn unit_str(cp: int) -> String {
    let r: String = ranger::native!(rust: { String::new() }, csharp: "((char)({cp})).ToString()");
    r
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, dart, scala, php, swift6)]
fn push_lone(s: &mut String, _cp: int) {
    s.push('\u{fffd}');
}

/// `t` onto `s` as JavaScript joins strings: a lone high surrogate at the
/// end of `s` and a lone low one at the start of `t` become one character.
#[ranger::target(rust)]
pub fn push_js(s: &mut String, t: &str) {
    let at = s.as_bytes().len();
    s.push_str(t);
    join_fix(s, at as int);
}

/// (the other targets have no stand-ins to join: the length is not
/// needed, and in JavaScript it is an encoding of the whole of `s`)
#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn push_js(s: &mut String, t: &str) {
    s.push_str(t);
}

/// A string's size for budgets and limits: its bytes in Rust and the
/// targets whose strings know their bytes; in JavaScript its UTF-16 length,
/// which a string has at hand (its UTF-8 length is an encoding of the whole
/// string, linear in it: a string built by `+=` would be encoded at each
/// step). Never for a byte position.
pub fn size(s: &str) -> int {
    let n: int = ranger::native!(rust: { s.as_bytes().len() as int }, es6: "{s}.length", csharp: "{s}.Length");
    n
}

/// Whether the 4 bytes before x[at] are a lone high surrogate's stand-in
/// and the 4 from y[0] a lone low one's that make a character outside the
/// stand-ins (a pair of 0xdbfe/0xdbff stays two stand-ins, push_cp).
#[ranger::target(rust)]
fn pair_joins(x: &[u8], at: usize, y: &[u8], from: usize) -> bool {
    if at < 4 || y.len() < from + 4 || x[at - 4] != 0xf4 || y[from] != 0xf4 {
        return false;
    }
    x[at - 3] == 0x8f && y[from + 1] == 0x8f && x[at - 2] >= 0xa0 && (x[at - 2] < 0xaf || (x[at - 2] == 0xaf && x[at - 1] < 0xbe)) && y[from + 2] >= 0xb0
}

/// After `s` grew at byte `at`: the lone high surrogate just before `at`
/// and the lone low one just after it as their pair's character (Rust;
/// only Rust has the stand-ins).
#[ranger::target(rust)]
pub fn join_fix(s: &mut String, at: int) {
    let at = at as usize;
    let b = s.as_bytes();
    if !pair_joins(b, at, b, at) {
        return;
    }
    let hi = (((b[at - 2] & 0x0f) as u32) << 6) | ((b[at - 1] & 0x3f) as u32);
    let lo = ((((b[at + 2] & 0x3f) as u32) << 6) | ((b[at + 3] & 0x3f) as u32)) - 0xc00;
    let c = char::from_u32(0x10000 + (hi << 10) + lo).unwrap();
    let mut buf = [0u8; 4];
    s.replace_range((at - 4)..(at + 4), c.encode_utf8(&mut buf));
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn join_fix(_s: &mut String, _at: int) {}

/// Room for `n` more bytes in `s` (Rust: one allocation for a text whose
/// length is known before it is built, Vm::array_join; the other targets
/// grow their own strings).
#[ranger::target(rust)]
pub fn str_reserve(s: &mut String, n: int) {
    if n > 0 {
        s.reserve(n as usize);
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn str_reserve(_s: &mut String, _n: int) {}

/// Whether `a` + `b` joins a lone high surrogate to a lone low one (so the
/// result is not the two texts side by side).
#[ranger::target(rust)]
pub fn joins(a: &str, b: &str) -> bool {
    pair_joins(a.as_bytes(), a.as_bytes().len(), b.as_bytes(), 0)
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn joins(_a: &str, _b: &str) -> bool {
    false
}

/// Whether `s` has no lone surrogate (isWellFormed).
pub fn well_formed(s: &str) -> bool {
    if is_ascii(s) || !has_lone(s) {
        return true;
    }
    let u = units(s);
    let n = u.len();
    let mut i: usize = 0;
    while i < n {
        let c = u[i];
        if c >= 0xd800 && c <= 0xdbff && i + 1 < n && u[i + 1] >= 0xdc00 && u[i + 1] <= 0xdfff {
            i += 2;
            continue;
        }
        if c >= 0xd800 && c <= 0xdfff {
            return false;
        }
        i += 1;
    }
    true
}

/// `s` with each lone surrogate as U+FFFD: toWellFormed, or (host) text
/// for the host, where U+10F800..U+10FFFF are themselves.
pub fn to_well_formed(s: &str, host: bool) -> String {
    if is_ascii(s) || !has_lone(s) {
        return String::from(s);
    }
    let mut u = units(s);
    let n = u.len();
    let mut i: usize = 0;
    while i < n {
        let c = u[i];
        if c >= 0xd800 && c <= 0xdbff && i + 1 < n && u[i + 1] >= 0xdc00 && u[i + 1] <= 0xdfff {
            i += 2;
            continue;
        }
        if c >= 0xd800 && c <= 0xdfff {
            u[i] = 0xfffd;
        }
        i += 1;
    }
    if !host {
        return from_units(&u, 0, n as int);
    }
    let mut out = String::new();
    i = 0;
    while i < n {
        let c = u[i];
        if c >= 0xd800 && c <= 0xdbff {
            // a pair: its character as itself, even among the stand-ins
            push_cp(&mut out, 0x10000 + ((c - 0xd800) << 10) + (u[i + 1] - 0xdc00));
            i += 2;
            continue;
        }
        push_cp(&mut out, c);
        i += 1;
    }
    out
}

/// Whether `s` may hold a lone surrogate (Rust: a stand-in's lead bytes;
/// es6: a surrogate unit).
pub fn has_lone(s: &str) -> bool {
    let r: bool = ranger::native!(rust: { has_standin(s) }, es6: "/[\\ud800-\\udfff]/.test({s})");
    r
}

#[ranger::target(rust)]
fn has_standin(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i: usize = 0;
    while i + 2 < b.len() {
        if b[i] == 0xf4 && b[i + 1] == 0x8f && b[i + 2] >= 0xa0 {
            return true;
        }
        i += 1;
    }
    false
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
fn has_standin(_s: &str) -> bool {
    false
}

pub fn from_unit(c: int) -> String {
    let mut s = String::new();
    push_cp(&mut s, c);
    s
}

/// The length in UTF-16 units: JavaScript's `length`.
pub fn len(s: &str) -> int {
    let n: int = ranger::native!(rust: { len_units(s) }, es6: "{s}.length");
    n
}

/// Rust: counted over the bytes (vectorised): every byte that starts a
/// character is one unit, and a 4-byte character one more.
#[ranger::target(rust)]
fn len_units(s: &str) -> int {
    if s.is_ascii() {
        return s.as_bytes().len() as int;
    }
    let mut n: usize = 0;
    let mut f4: usize = 0;
    for &b in s.as_bytes() {
        n += ((b & 0xc0) != 0x80) as usize + (b >= 0xf0) as usize;
        f4 += (b == 0xf4) as usize;
    }
    if f4 > 0 {
        // a lone surrogate's stand-in (F4 8F A0..BF xx) is one unit, not two
        let b = s.as_bytes();
        let mut i: usize = 0;
        while i + 3 < b.len() {
            if b[i] == 0xf4 && b[i + 1] == 0x8f && b[i + 2] >= 0xa0 {
                n -= 1;
            }
            i += 1;
        }
    }
    n as int
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
fn len_units(s: &str) -> int {
    let mut n: int = 0;
    let mut ascii = true;
    for x in s.bytes() {
        if x >= 128 {
            ascii = false;
            break;
        }
    }
    if ascii {
        return s.as_bytes().len() as int;
    }
    for c in s.chars() {
        n += if (c as int) >= 0x10000 { 2 } else { 1 };
    }
    n
}

/// The unit at `i`, -1 out of range.
pub fn at(s: &str, i: int) -> int {
    let c: int = ranger::native!(
        rust: { at_unit(s, i) },
        es6: "(({i}) >= 0 && ({i}) < {s}.length ? {s}.charCodeAt({i}) : -1)",
    );
    c
}

fn at_unit(s: &str, i: int) -> int {
    if i < 0 {
        return -1;
    }
    if (i as usize) < s.as_bytes().len() && is_ascii(s) {
        return s.as_bytes()[i as usize] as int;
    }
    let u = units(s);
    if i >= u.len() as int {
        return -1;
    }
    u[i as usize]
}

/// Units [a, b) clamped to the string.
pub fn slice(s: &str, a: int, b: int) -> String {
    let r: String = ranger::native!(rust: { slice_units(s, a, b) }, es6: "{s}.substring(Math.max(0, {a}), Math.max(Math.max(0, {a}), {b}))");
    r
}

fn slice_units(s: &str, a: int, b: int) -> String {
    if a >= b {
        return String::new();
    }
    if is_ascii(s) {
        let n = s.as_bytes().len() as int;
        let x = if a < 0 { 0 } else if a > n { n } else { a };
        let y = if b < 0 { 0 } else if b > n { n } else { b };
        if x >= y {
            return String::new();
        }
        return String::from(&s[(x as usize)..(y as usize)]);
    }
    let u = units(s);
    let n = u.len() as int;
    let x = if a < 0 { 0 } else if a > n { n } else { a };
    let y = if b < 0 { 0 } else if b > n { n } else { b };
    from_units(&u, x, y)
}

/// The string iterator's steps (Vm::string_iter): the code point at
/// position `i` (Rust: a byte offset, else a UTF-16 position), how far it
/// moves the position, and the end position.
pub fn cp_at(s: &str, i: int) -> int {
    let r: int = ranger::native!(rust: { cp_at_byte(s, i) }, es6: "{s}.codePointAt({i})");
    r
}

#[ranger::target(rust)]
fn cp_at_byte(s: &str, i: int) -> int {
    match s[(i as usize)..].chars().next() {
        Some(c) => c as int,
        None => -1,
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
fn cp_at_byte(s: &str, i: int) -> int {
    let mut p: int = 0;
    for c in s.chars() {
        if p == i {
            return c as int;
        }
        p += cp_width(c as int);
    }
    -1
}

/// How far the string iterator moves from `i` (cp_at): one code point,
/// or (Rust) a pair of lone-surrogate stand-ins that make one (push_code).
pub fn iter_width(s: &str, i: int) -> int {
    let r: int = ranger::native!(rust: { iter_width_bytes(s, i) }, es6: "({s}.codePointAt({i}) > 0xffff ? 2 : 1)");
    r
}

#[ranger::target(rust)]
fn iter_width_bytes(s: &str, i: int) -> int {
    let b = s.as_bytes();
    let i = i as usize;
    match s[i..].chars().next() {
        Some(c) => {
            let w = c.len_utf8();
            if pair_joins_any(b, i + w) {
                return (w + 4) as int;
            }
            w as int
        }
        None => 0,
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
fn iter_width_bytes(s: &str, i: int) -> int {
    cp_width(cp_at(s, i))
}

/// Whether the stand-ins before and at byte `at` are a high and a low
/// one (in any range: a pair push_code keeps as two).
#[ranger::target(rust)]
fn pair_joins_any(b: &[u8], at: usize) -> bool {
    at >= 4 && b.len() >= at + 4 && b[at - 4] == 0xf4 && b[at - 3] == 0x8f && b[at - 2] >= 0xa0 && b[at - 2] <= 0xaf && b[at] == 0xf4 && b[at + 1] == 0x8f && b[at + 2] >= 0xb0
}

pub fn cp_width(cp: int) -> int {
    let r: int = ranger::native!(rust: { cp_width_utf8(cp) }, es6: "({cp} > 0xffff ? 2 : 1)");
    r
}

fn cp_width_utf8(cp: int) -> int {
    if cp < 0x80 {
        1
    } else if cp < 0x800 {
        2
    } else if cp < 0x10000 {
        3
    } else {
        4
    }
}

pub fn cp_end(s: &str) -> int {
    let r: int = ranger::native!(rust: { s.as_bytes().len() as int }, es6: "{s}.length");
    r
}

/// The first `n` bytes of `s` (a string table prefix, Vm::sref; only Rust
/// appends in place, so only Rust has them).
#[ranger::target(rust)]
pub fn prefix(s: &str, n: int) -> &str {
    &s[..(n as usize)]
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn prefix(s: &str, _n: int) -> &str {
    s
}

/// The `n` bytes of `s` from byte `a` (a front view's text, Vm::sref_front;
/// Rust only, like prefix).
#[ranger::target(rust)]
pub fn mid(s: &str, a: int, n: int) -> &str {
    &s[(a as usize)..((a + n) as usize)]
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn mid(s: &str, _a: int, _n: int) -> &str {
    s
}

/// char_range with `marks` (filled on the first call for `s`, kept by the
/// caller for the next ones): the byte where every 1024th char of `s`
/// starts (or -1 alone: `s` is ASCII, chars are bytes). Rust: a walk of
/// at most 1023 chars from the mark before each end; elsewhere char_range.
#[ranger::target(rust)]
pub fn char_range_marked(s: &str, a: int, b: int, marks: &mut Vec<int>) -> String {
    let (ua, ub) = (a as usize, b as usize);
    if ua >= ub {
        return String::new();
    }
    if marks.is_empty() && s.is_ascii() {
        // chars are bytes: -1 says so to the next calls
        marks.push(-1);
    }
    if !marks.is_empty() && marks[0] < 0 {
        let n = s.len();
        let x = if ua > n { n } else { ua };
        let y = if ub > n { n } else { ub };
        return String::from(&s[x..y]);
    }
    if marks.is_empty() {
        let mut ci: usize = 0;
        for (bi, _) in s.char_indices() {
            if ci % 1024 == 0 {
                marks.push(bi as int);
            }
            ci += 1;
        }
    }
    let x = byte_of_char(s, marks, ua);
    let y = byte_of_char(s, marks, ub);
    String::from(&s[x..y])
}

#[ranger::target(rust)]
fn byte_of_char(s: &str, marks: &Vec<int>, ci: usize) -> usize {
    let k = ci / 1024;
    if k >= marks.len() {
        return s.len();
    }
    let from = marks[k] as usize;
    match s[from..].char_indices().nth(ci - k * 1024) {
        Some((off, _)) => from + off,
        None => s.len(),
    }
}

/// C#: the same marks over UTF-16 indexes (the index where every 1024th
/// char starts, or -1 alone: no surrogate pair, chars are UTF-16 units),
/// then a Substring. char_range decoded the whole text up to b and built
/// the result a char at a time, for every function a lazily compiled
/// script compiles: a long bundle (ExcelJS) took minutes.
#[ranger::target(csharp)]
pub fn char_range_marked(s: &str, a: int, b: int, marks: &mut Vec<int>) -> String {
    if marks.is_empty() {
        let m = cp_marks(s);
        for x in m.iter() {
            marks.push(*x);
        }
    }
    cp_slice(s, a, b, marks)
}

#[ranger::target(csharp)]
fn cp_marks(s: &str) -> Vec<int> {
    let r: Vec<int> = ranger::native!(
        rust: { Vec::new() },
        csharp: "RgCp.Marks({s})",
        csharp_polyfill: r#"
static class RgCp {
  public static System.Collections.Generic.List<int> Marks(string s) {
    var m = new System.Collections.Generic.List<int>();
    int ci = 0;
    bool pairs = false;
    for (int i = 0; i < s.Length; i++) {
      if (ci % 1024 == 0) { m.Add(i); }
      if (char.IsHighSurrogate(s[i]) && i + 1 < s.Length && char.IsLowSurrogate(s[i + 1])) { i++; pairs = true; }
      ci++;
    }
    if (!pairs) { m.Clear(); m.Add(-1); }
    return m;
  }
  static int IndexOf(string s, System.Collections.Generic.List<int> m, int ci) {
    int k = ci / 1024;
    if (k >= m.Count) { return s.Length; }
    int i = m[k];
    int left = ci - k * 1024;
    while (left > 0 && i < s.Length) {
      if (char.IsHighSurrogate(s[i]) && i + 1 < s.Length && char.IsLowSurrogate(s[i + 1])) { i++; }
      i++;
      left--;
    }
    return i < s.Length ? i : s.Length;
  }
  public static string Slice(string s, int a, int b, System.Collections.Generic.List<int> m) {
    if (a >= b) { return ""; }
    int x, y;
    if (m.Count > 0 && m[0] < 0) {
      x = a > s.Length ? s.Length : a;
      y = b > s.Length ? s.Length : b;
    } else {
      x = IndexOf(s, m, a);
      y = IndexOf(s, m, b);
    }
    return y > x ? s.Substring(x, y - x) : "";
  }
}
"#,
    );
    r
}

#[ranger::target(csharp)]
fn cp_slice(s: &str, a: int, b: int, marks: &Vec<int>) -> String {
    let r: String = ranger::native!(rust: { String::new() }, csharp: "RgCp.Slice({s}, {a}, {b}, {marks})");
    r
}

/// C++: the same marks over the UTF-8 bytes (char_range made the whole text
/// before b into chars, for every function compiled at its first call).
#[ranger::target(cpp)]
pub fn char_range_marked(s: &str, a: int, b: int, marks: &mut Vec<int>) -> String {
    if a >= b {
        return String::new();
    }
    if marks.is_empty() {
        let n = s.as_bytes().len() as int;
        let mut i: int = 0;
        let mut ci: int = 0;
        while i < n {
            if (byte_at(s, i) & 0xc0) != 0x80 {
                if (ci & 1023) == 0 {
                    marks.push(i);
                }
                ci += 1;
            }
            i += 1;
        }
        if ci == n {
            marks.clear();
            marks.push(-1);
        }
    }
    let x = byte_of_char(s, marks, a);
    let y = byte_of_char(s, marks, b);
    byte_slice(s, x, y)
}

/// The byte where char `ci` starts (char_range_marked's marks).
#[ranger::target(cpp)]
fn byte_of_char(s: &str, marks: &Vec<int>, ci: int) -> int {
    let n = s.as_bytes().len() as int;
    if marks[0] < 0 {
        return if ci > n { n } else { ci };
    }
    let k = (ci >> 10) as usize;
    if k >= marks.len() {
        return n;
    }
    let mut i = marks[k];
    let mut left = ci & 1023;
    while left > 0 && i < n {
        i += 1;
        while i < n && (byte_at(s, i) & 0xc0) == 0x80 {
            i += 1;
        }
        left -= 1;
    }
    i
}

#[ranger::target(es6, python, go, java7, kotlin, dart, scala, php, swift6)]
pub fn char_range_marked(s: &str, a: int, b: int, marks: &mut Vec<int>) -> String {
    char_range(s, a, b)
}

/// Chars [a, b) of `s` (a function's own text, sort_kind). Rust: when
/// the text before b is ASCII, chars are bytes and no decoding is needed.
#[ranger::target(rust)]
pub fn char_range(s: &str, a: int, b: int) -> String {
    let (ua, ub) = (a as usize, b as usize);
    if ub <= s.len() && s.as_bytes()[..ub].is_ascii() {
        return String::from(&s[ua..ub]);
    }
    s.chars().skip(ua).take(ub - ua).collect()
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn char_range(s: &str, a: int, b: int) -> String {
    let mut text = String::new();
    let mut i: int = 0;
    for c in s.chars() {
        if i >= b {
            break;
        }
        if i >= a {
            text.push(c);
        }
        i += 1;
    }
    text
}

/// A long non-ASCII text's unit index (Vm::hbyte_of): for every 32nd unit
/// k*32 (up to the length), the byte offset of the character holding it,
/// times 2, plus 1 when that character starts one unit before (the unit is
/// the second of a pair). Rust only: the other targets index their own
/// strings (unit_byte answers -1 there).
#[ranger::target(rust)]
pub fn unit_cps(s: &str) -> Vec<int> {
    let mut out: Vec<int> = Vec::with_capacity(s.len() / 24 + 2);
    let mut next: int = 0;
    let mut u: int = 0;
    for (b, c) in s.char_indices() {
        let w: int = if (c as u32) >= 0x10000 && (c as u32) < 0x10f800 { 2 } else { 1 };
        while next < u + w {
            out.push((b as int) * 2 + (next - u));
            next += 32;
        }
        u += w;
    }
    while next <= u {
        out.push((s.len() as int) * 2);
        next += 32;
    }
    out
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn unit_cps(_s: &str) -> Vec<int> {
    Vec::new()
}

/// The byte offset where unit `i` (0..=length) of `s` starts, from its
/// index (unit_cps; empty: counted from the start); -1 when unit i is the
/// second of a pair or past the end.
#[ranger::target(rust)]
pub fn unit_byte(s: &str, cps: &Vec<int>, i: int) -> int {
    if i < 0 {
        return -1;
    }
    let mut b: usize = 0;
    let mut u: int = 0;
    if !cps.is_empty() {
        let k = (i / 32) as usize;
        if k >= cps.len() {
            return -1;
        }
        b = (cps[k] / 2) as usize;
        u = (k as int) * 32 - (cps[k] & 1);
    }
    let x = s.as_bytes();
    while u < i {
        // eight ASCII bytes at a time while they fit before unit i
        if i - u >= 8 && b + 8 <= x.len() {
            let w8 = u64::from_le_bytes([x[b], x[b + 1], x[b + 2], x[b + 3], x[b + 4], x[b + 5], x[b + 6], x[b + 7]]);
            if w8 & 0x8080808080808080 == 0 {
                u += 8;
                b += 8;
                continue;
            }
        }
        if b >= x.len() {
            return -1;
        }
        let c = x[b];
        let n: usize = if c < 0x80 { 1 } else if c < 0xe0 { 2 } else if c < 0xf0 { 3 } else { 4 };
        // a 4-byte character is two units, but a lone surrogate's stand-in
        // (F4 8F A0..BF) one
        let w: int = if n == 4 && !(c == 0xf4 && x[b + 1] == 0x8f && x[b + 2] >= 0xa0) { 2 } else { 1 };
        if u + w > i {
            return -1;
        }
        u += w;
        b += n;
    }
    if b > x.len() {
        return -1;
    }
    b as int
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn unit_byte(_s: &str, _cps: &Vec<int>, _i: int) -> int {
    -1
}

/// The UTF-16 unit of the character at byte `b` of `s` (the second of
/// its pair when `second`); -1 when not known (the other targets).
#[ranger::target(rust)]
pub fn unit_at_byte(s: &str, b: int, second: bool) -> int {
    let c = match s[(b as usize)..].chars().next() {
        Some(c) => c as int,
        None => return -1,
    };
    if c >= 0x10f800 {
        return if second { -1 } else { 0xd800 + (c - 0x10f800) };
    }
    if c >= 0x10000 {
        let v = c - 0x10000;
        return if second { 0xdc00 + (v & 0x3ff) } else { 0xd800 + (v >> 10) };
    }
    if second { -1 } else { c }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn unit_at_byte(_s: &str, _b: int, _second: bool) -> int {
    -1
}

/// Whether `p` lies in `s` at byte `b` (b a character boundary).
#[ranger::target(rust)]
pub fn bytes_at(s: &str, p: &str, b: int) -> bool {
    let x = s.as_bytes();
    let y = p.as_bytes();
    let a = b as usize;
    a + y.len() <= x.len() && &x[a..(a + y.len())] == y
}

#[ranger::target(cpp)]
pub fn bytes_at(s: &str, p: &str, b: int) -> bool {
    let r: bool = ranger::native!(rust: false, cpp: "r_bytes_at({s}, {p}, {b})", cpp_polyfill: r#"#include <cstring>
#include <string>
static inline bool r_bytes_at(const std::string& s, const std::string& p, int b) {
  return s.size() >= (size_t)b + p.size() && std::memcmp(s.data() + b, p.data(), p.size()) == 0;
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn bytes_at(s: &str, p: &str, b: int) -> bool {
    s.as_bytes().len() >= (b as usize) + p.as_bytes().len() && byte_slice(s, b, b + (p.as_bytes().len() as int)).as_str() == p
}

/// Whether `p` has a lone surrogate's stand-in (or other text in plane 16)
/// that a byte compare would not match against half of a pair.
#[ranger::target(rust)]
pub fn has_f4(p: &str) -> bool {
    p.as_bytes().contains(&0xf4u8)
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn has_f4(_p: &str) -> bool {
    false
}

/// Byte `i` of an ASCII string, i in range.
pub fn byte_at(s: &str, i: int) -> int {
    let r: int = ranger::native!(rust: { s.as_bytes()[i as usize] as int }, es6: "{s}.charCodeAt({i})");
    r
}

/// Bytes [a, b) of an ASCII string, a and b in range.
pub fn byte_slice(s: &str, a: int, b: int) -> String {
    let r: String = ranger::native!(rust: { String::from(&s[(a as usize)..(b as usize)]) }, es6: "{s}.substring({a}, {b})");
    r
}

/// The first `pat` at or after `from` in an ASCII string (pat ASCII too).
pub fn byte_index_of(s: &str, pat: &str, from: int) -> int {
    let n = s.as_bytes().len() as int;
    let start = if from < 0 { 0 } else { from };
    if start > n {
        return if pat.is_empty() { n } else { -1 };
    }
    let r: int = ranger::native!(
        rust: {
            match s[(start as usize)..].find(pat) {
                Some(p) => start + (p as int),
                None => -1,
            }
        },
        es6: "{s}.indexOf({pat}, {start})",
    );
    r
}

pub fn index_of(s: &str, pat: &str, from: int) -> int {
    let r: int = ranger::native!(rust: { index_of_units(s, pat, from) }, es6: "{s}.indexOf({pat}, Math.max(0, {from}))");
    r
}

fn index_of_units(s: &str, pat: &str, from: int) -> int {
    if is_ascii(s) && is_ascii(pat) {
        let n = s.as_bytes().len() as int;
        let start = if from < 0 { 0 } else { from };
        if start > n {
            return if pat.is_empty() { n } else { -1 };
        }
        return match s[(start as usize)..].find(pat) {
            Some(p) => start + (p as int),
            None => -1,
        };
    }
    let u = units(s);
    let p = units(pat);
    let n = u.len() as int;
    let m = p.len() as int;
    let mut i = if from < 0 { 0 } else { from };
    while i + m <= n {
        let mut k: int = 0;
        while k < m && u[(i + k) as usize] == p[k as usize] {
            k += 1;
        }
        if k == m {
            return i;
        }
        if (i & 65535) == 0 && crate::builtins::time_up(65536) {
            return -1;
        }
        i += 1;
    }
    -1
}

pub fn last_index_of(s: &str, pat: &str, from: int) -> int {
    let r: int = ranger::native!(rust: { last_index_of_units(s, pat, from) }, es6: "{s}.lastIndexOf({pat}, {from})");
    r
}

/// Rust: ASCII text searched as bytes (`rfind`); -2 when not ASCII.
#[ranger::target(rust)]
fn last_index_of_ascii(s: &str, pat: &str, from: int) -> int {
    if !(is_ascii(s) && is_ascii(pat)) {
        return -2;
    }
    let n = s.as_bytes().len() as int;
    let m = pat.as_bytes().len() as int;
    if m > n {
        return -1;
    }
    let start = if from > n - m { n - m } else if from < 0 { 0 } else { from };
    match s[..((start + m) as usize)].rfind(pat) {
        Some(p) => p as int,
        None => -1,
    }
}

#[ranger::target(cpp)]
fn last_index_of_ascii(s: &str, pat: &str, from: int) -> int {
    let r: int = ranger::native!(rust: 0, cpp: "(r_ascii({s}) && r_ascii({pat}) ? (int){s}.rfind({pat}, (size_t)({from} < 0 ? 0 : {from})) : -2)");
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn last_index_of_ascii(s: &str, pat: &str, from: int) -> int {
    -2
}

/// Gives up (-1) once the host's time limit passed (builtins::time_up):
/// the caller's check_expired throws.
fn last_index_of_units(s: &str, pat: &str, from: int) -> int {
    let fast = last_index_of_ascii(s, pat, from);
    if fast != -2 {
        return fast;
    }
    let u = units(s);
    let p = units(pat);
    let n = u.len() as int;
    let m = p.len() as int;
    let mut i = if from > n - m { n - m } else { from };
    while i >= 0 {
        let mut k: int = 0;
        while k < m && u[(i + k) as usize] == p[k as usize] {
            k += 1;
        }
        if k == m {
            return i;
        }
        if (i & 65535) == 0 && crate::builtins::time_up(65536) {
            return -1;
        }
        i -= 1;
    }
    -1
}

/// Compares by UTF-16 units, as `<` on strings does.
pub fn compare(a: &str, b: &str) -> int {
    let r: int = ranger::native!(rust: { compare_units(a, b) }, es6: "({a} < {b} ? -1 : ({a} > {b} ? 1 : 0))");
    r
}

fn compare_units(a: &str, b: &str) -> int {
    if is_ascii(a) && is_ascii(b) {
        return if a < b {
            -1
        } else if a > b {
            1
        } else {
            0
        };
    }
    let x = units(a);
    let y = units(b);
    let n = if x.len() < y.len() { x.len() } else { y.len() };
    let mut i: usize = 0;
    while i < n {
        if x[i] != y[i] {
            return if x[i] < y[i] { -1 } else { 1 };
        }
        i += 1;
    }
    if x.len() < y.len() {
        -1
    } else if x.len() > y.len() {
        1
    } else {
        0
    }
}

fn upper_special(c: char) -> String {
    let pairs = ["ßSS", "ŉ\u{2bc}N", "ǰJ\u{30c}", "ﬀFF", "ﬁFI", "ﬂFL", "ﬃFFI", "ﬄFFL", "ﬅST", "ﬆST", "ևԵՒ"];
    for p in pairs.iter() {
        let cs = p.chars().collect::<Vec<char>>();
        if cs[0] == c {
            let mut r = String::new();
            let mut k: usize = 1;
            while k < cs.len() {
                r.push(cs[k]);
                k += 1;
            }
            return r;
        }
    }
    String::new()
}

/// An ASCII `s` in upper (or lower) case; "" when `s` is not ASCII.
#[ranger::target(rust)]
fn ascii_case(s: &str, upper: bool) -> String {
    if !s.is_ascii() {
        return String::new();
    }
    if upper {
        s.to_ascii_uppercase()
    } else {
        s.to_ascii_lowercase()
    }
}

/// The other targets map every letter.
#[ranger::target(cpp)]
fn ascii_case(s: &str, upper: bool) -> String {
    let r: String = ranger::native!(rust: String::new(), cpp: "r_ascii_case({s}, {upper})", cpp_polyfill: r#"#include <string>
static inline std::string r_ascii_case(const std::string& s, bool upper) {
  std::string out(s);
  const char a = upper ? 'a' : 'A', z = upper ? 'z' : 'Z';
  for (char& c : out) {
    if ((unsigned char)c >= 128) { return std::string(); }
    if (c >= a && c <= z) { c ^= 32; }
  }
  return out;
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn ascii_case(s: &str, upper: bool) -> String {
    String::new()
}

/// Whether `s` is ASCII with no capital letter (its own lower case).
#[ranger::target(rust)]
pub fn ascii_lower(s: &str) -> bool {
    s.is_ascii() && !s.bytes().any(|b| b.is_ascii_uppercase())
}

#[ranger::target(cpp)]
pub fn ascii_lower(s: &str) -> bool {
    let r: bool = ranger::native!(rust: false, cpp: "r_ascii_lower({s})", cpp_polyfill: r#"#include <string>
static inline bool r_ascii_lower(const std::string& s) {
  for (unsigned char c : s) { if (c >= 128 || (c >= 'A' && c <= 'Z')) { return false; } }
  return true;
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn ascii_lower(s: &str) -> bool {
    false
}

pub fn to_upper(s: &str) -> String {
    let a = ascii_case(s, true);
    if !a.is_empty() {
        return a;
    }
    let mut out = String::new();
    for c in s.chars() {
        // SpecialCasing's unconditional mappings to more than one letter,
        // which not every target's own case mapping writes
        let special = upper_special(c);
        if !special.is_empty() {
            out.push_str(special.as_str());
            continue;
        }
        out.push_str(c.to_uppercase().to_string().as_str());
    }
    out
}

pub fn to_lower(s: &str) -> String {
    // ASCII: no final sigma or dotted capital I to care about
    let a = ascii_case(s, false);
    if !a.is_empty() {
        return a;
    }
    let mut out = String::new();
    let cs = s.chars().collect::<Vec<char>>();
    let n = cs.len();
    let mut i: usize = 0;
    while i < n {
        let c = cs[i];
        if c == 'Σ' {
            // final sigma: a letter before, none after
            let before = i > 0 && cs[i - 1].is_alphabetic();
            let after = i + 1 < n && cs[i + 1].is_alphabetic();
            out.push(if before && !after { 'ς' } else { 'σ' });
            i += 1;
            continue;
        }
        if c == 'İ' {
            out.push_str("i\u{307}");
            i += 1;
            continue;
        }
        out.push_str(c.to_lowercase().to_string().as_str());
        i += 1;
    }
    out
}

/// The first byte of `s`, -1 for "".
pub fn first_byte(s: &str) -> int {
    if s.as_bytes().len() == 0 {
        return -1;
    }
    s.as_bytes()[0] as int
}

/// A canonical array index ("0", "17"; not "017" or "-1"), or -1.
pub fn array_index(s: &str) -> int {
    let n = s.as_bytes().len();
    // up to 9 digits: the value stays inside a 32-bit int
    if n == 0 || n > 9 {
        return -1;
    }
    if s.as_bytes()[0] == 48 && n > 1 {
        return -1;
    }
    let mut v: int = 0;
    for x in s.bytes() {
        if x < 48 || x > 57 {
            return -1;
        }
        v = v * 10 + ((x as int) - 48);
    }
    v
}

/// A hash of a string's text (Map / Set string keys): 31 bits, >= 0.
#[ranger::target(rust)]
pub fn str_hash(s: &str) -> int {
    let b = s.as_bytes();
    let mut h: u64 = b.len() as u64;
    let mut i: usize = 0;
    while i + 8 <= b.len() {
        let w = u64::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]]);
        h = (h.rotate_left(5) ^ w).wrapping_mul(0x517cc1b727220a95);
        i += 8;
    }
    while i < b.len() {
        h = (h.rotate_left(5) ^ (b[i] as u64)).wrapping_mul(0x517cc1b727220a95);
        i += 1;
    }
    (h >> 33) as int
}

#[ranger::target(cpp)]
pub fn str_hash(s: &str) -> int {
    let r: int = ranger::native!(rust: 0, cpp: "r_str_hash({s})", cpp_polyfill: r#"#include <cstdint>
#include <cstring>
#include <string>
static inline int r_str_hash(const std::string& s) {
  const char* p = s.data(); size_t n = s.size(), i = 0; uint64_t h = n;
  for (; i + 8 <= n; i += 8) { uint64_t w; std::memcpy(&w, p + i, 8); h = (((h << 5) | (h >> 59)) ^ w) * 0x517cc1b727220a95ull; }
  for (; i < n; i++) { h = (((h << 5) | (h >> 59)) ^ (unsigned char)p[i]) * 0x517cc1b727220a95ull; }
  return (int)(h >> 33);
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn str_hash(s: &str) -> int {
    let mut h: int = 0;
    for c in s.chars() {
        h = (h * 31 + (c as int)) % 1073741789;
    }
    h
}

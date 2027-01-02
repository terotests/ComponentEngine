// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers as JavaScript writes and reads them: Number::toString (the
//! shortest digits that read back, placed by the rules of ECMA-262 6.1.6.1.20),
//! ToNumber of a string, ToInt32 / ToUint32 and radix conversion.

use ranger::prelude::*;

pub fn is_nan(x: double) -> bool {
    x != x
}

pub fn is_finite(x: double) -> bool {
    x == x && (x - x) == 0.0
}

/// The decimal digits of a non-negative int below 2^31, without the
/// formatting machinery: `"k" + i` in a loop spends most of its time here.
#[ranger::target(rust)]
pub fn int_to_string(i: int) -> String {
    let mut buf = [0u8; 20];
    let mut n = i as u64;
    let mut p = buf.len();
    loop {
        p -= 1;
        buf[p] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    // ASCII digits: valid UTF-8
    String::from(std::str::from_utf8(&buf[p..]).unwrap_or("0"))
}

/// The text of a small whole number (0 <= v < 2^31) written onto `s`, and
/// its length; -1 (nothing written) for any other number.
#[ranger::target(rust)]
pub fn push_small_int(s: &mut String, x: double) -> int {
    if !(x >= 0.0 && x < 2147483647.0) || x != ((x as int) as double) {
        return -1;
    }
    let mut buf = [0u8; 10];
    let mut n = x as u32;
    let mut p = buf.len();
    loop {
        p -= 1;
        buf[p] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    // ASCII digits one by one: no UTF-8 check of the slice
    for &c in &buf[p..] {
        s.push(c as char);
    }
    (buf.len() - p) as int
}

#[ranger::target(cpp)]
pub fn push_small_int(s: &mut String, x: double) -> int {
    let r: int = ranger::native!(rust: -1, cpp: "r_push_small_int({s}, {x})", cpp_polyfill: r#"#include <string>
static inline int r_push_small_int(std::string& s, double x) {
  if (!(x >= 0.0 && x < 2147483647.0) || x != (double)(int)x) { return -1; }
  char b[10]; int p = 10; unsigned n = (unsigned)x;
  do { b[--p] = (char)('0' + n % 10); n /= 10; } while (n);
  s.append(b + p, 10 - p);
  return 10 - p;
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn push_small_int(_s: &mut String, _x: double) -> int {
    -1
}

/// The other targets have a fast int-to-string of their own.
#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn int_to_string(i: int) -> String {
    format!("{}", i)
}

pub fn infinity() -> double {
    1.0 / 0.0
}

/// -0, made at run time: a constant `-0.0` folds to +0 where a target's
/// compiler evaluates constant expressions exactly (Go)
pub fn neg_zero() -> double {
    let z: double = 0.0;
    -z
}

pub fn nan() -> double {
    0.0 / 0.0
}

/// The shortest digits that read back as x, with or without an exponent.
#[ranger::target(es6, python, go, rust, java7, kotlin, csharp, dart, scala, php, swift6)]
fn shortest_text(x: double) -> String {
    format!("{}", x)
}

/// C++: with an exponent always. Without one std::to_chars may answer all
/// of a large whole number's exact digits (12345678901234567168).
#[ranger::target(cpp)]
fn shortest_text(x: double) -> String {
    let r: String = ranger::native!(
        rust: { format!("{}", x) },
        cpp: "r_num_sci({x})",
        cpp_polyfill: r#"#include <charconv>
static inline std::string r_num_sci(double x) { char b[64]; auto r = std::to_chars(b, b + 64, x, std::chars_format::scientific); return std::string(b, r.ptr); }
"#
    );
    r
}

/// The shortest decimal digits of `x` (> 0, finite) and the exponent `n`
/// with x = 0.d1d2… × 10^n.
fn shortest(x: double) -> (String, int) {
    let text = shortest_text(x);
    // Rust writes 1e21 as 1000000000000000000000 and 1e-7 as 0.0000001; a
    // target's own printer may write an exponent -- read both.
    let mut mant = String::new();
    let mut exp: int = 0;
    let mut in_exp = false;
    let mut exp_text = String::new();
    for c in text.chars() {
        if c == 'e' || c == 'E' {
            in_exp = true;
            continue;
        }
        if in_exp {
            exp_text.push(c);
        } else {
            mant.push(c);
        }
    }
    if in_exp {
        exp = exp_text.parse::<i64>().unwrap_or(0);
    }
    let mut digits = String::new();
    let mut point: int = -1;
    let mut count: int = 0;
    for c in mant.chars() {
        if c == '.' {
            point = count;
            continue;
        }
        if c >= '0' && c <= '9' {
            digits.push(c);
            count += 1;
        }
    }
    if point < 0 {
        point = count;
    }
    // strip leading zeros
    let bytes = digits.chars().collect::<Vec<char>>();
    let mut lead: int = 0;
    while lead < bytes.len() as int - 1 && bytes[lead as usize] == '0' {
        lead += 1;
    }
    let mut end: int = bytes.len() as int;
    while end > lead + 1 && bytes[(end - 1) as usize] == '0' {
        end -= 1;
    }
    let mut out = String::new();
    let mut k = lead;
    while k < end {
        out.push(bytes[k as usize]);
        k += 1;
    }
    (out, point - lead + exp)
}

pub fn number_to_string(x: double) -> String {
    if is_nan(x) {
        return String::from("NaN");
    }
    if x == 0.0 {
        return String::from("0");
    }
    // whole numbers first: an int of every target holds them
    if x > 0.0 && x < 2147483647.0 && x == ((x as int) as double) {
        return int_to_string(x as int);
    }
    if x < 0.0 && x > -2147483647.0 && x == ((x as int) as double) {
        let mut neg = String::from("-");
        neg.push_str(int_to_string((-x) as int).as_str());
        return neg;
    }
    let quick = quick_num_string(x);
    if !quick.is_empty() {
        return quick;
    }
    if x < 0.0 {
        return format!("-{}", number_to_string(-x));
    }
    if !is_finite(x) {
        return String::from("Infinity");
    }
    // an int of every target holds it (C++'s is 32 bits)
    if x < 2147483647.0 && x == ((x as int) as double) {
        return int_to_string(x as int);
    }
    let (digits, n) = shortest(x);
    let k = digits.as_bytes().len() as int;
    let mut out = String::new();
    if k <= n && n <= 21 {
        out.push_str(digits.as_str());
        let mut i = 0;
        while i < n - k {
            out.push('0');
            i += 1;
        }
        return out;
    }
    if 0 < n && n <= 21 {
        let b = digits.chars().collect::<Vec<char>>();
        let mut i: int = 0;
        while i < k {
            if i == n {
                out.push('.');
            }
            out.push(b[i as usize]);
            i += 1;
        }
        return out;
    }
    if -6 < n && n <= 0 {
        out.push_str("0.");
        let mut i = 0;
        while i < -n {
            out.push('0');
            i += 1;
        }
        out.push_str(digits.as_str());
        return out;
    }
    let b = digits.chars().collect::<Vec<char>>();
    out.push(b[0]);
    if k > 1 {
        out.push('.');
        let mut i: int = 1;
        while i < k {
            out.push(b[i as usize]);
            i += 1;
        }
    }
    out.push('e');
    let e = n - 1;
    if e >= 0 {
        out.push('+');
    }
    out.push_str(format!("{}", e).as_str());
    out
}

fn is_js_space(c: char) -> bool {
    c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\u{b}' || c == '\u{c}' || c == '\u{a0}' || c == '\u{feff}' || c == '\u{2028}' || c == '\u{2029}' || (c as int > 127 && c.is_whitespace())
}

/// Whether trimming `s` (at its start, its end) removes anything; the
/// other targets always trim.
#[ranger::target(rust)]
pub fn trim_needed(s: &str, start: bool, end: bool) -> bool {
    (start && s.chars().next().map_or(false, is_js_space)) || (end && s.chars().next_back().map_or(false, is_js_space))
}

#[ranger::target(cpp)]
pub fn trim_needed(s: &str, start: bool, end: bool) -> bool {
    let r: bool = ranger::native!(rust: true, cpp: "r_trim_needed({s}, {start}, {end})", cpp_polyfill: r#"#include <string>
// (a byte past ASCII at the end: perhaps a wide space)
static inline bool r_trim_needed(const std::string& s, bool start, bool end) {
  auto sp = [](unsigned char c) { return c == 32 || (c >= 9 && c <= 13) || c >= 128; };
  return !s.empty() && ((start && sp((unsigned char)s.front())) || (end && sp((unsigned char)s.back())));
}
"#);
    r
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn trim_needed(_s: &str, _start: bool, _end: bool) -> bool {
    true
}

/// The bytes [a, b) of `s` without the white space at its ends: false when
/// a character that is not ASCII is at one (the callers then look at
/// chars). No char vector for the usual text.
#[ranger::target(rust, cpp)]
fn trim_bytes(s: &str, start: bool, end: bool, a: &mut int, b: &mut int) -> bool {
    let mut x: int = 0;
    let mut y = s.as_bytes().len() as int;
    while start && x < y {
        let c = crate::jsstr::byte_at(s, x);
        if c > 127 {
            return false;
        }
        if c != 32 && (c < 9 || c > 13) {
            break;
        }
        x += 1;
    }
    while end && y > x {
        let c = crate::jsstr::byte_at(s, y - 1);
        if c > 127 {
            return false;
        }
        if c != 32 && (c < 9 || c > 13) {
            break;
        }
        y -= 1;
    }
    *a = x;
    *b = y;
    true
}

#[ranger::target(es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn trim_bytes(_s: &str, _start: bool, _end: bool, _a: &mut int, _b: &mut int) -> bool {
    false
}

pub fn js_trim(s: &str) -> String {
    let mut x: int = 0;
    let mut y: int = 0;
    if trim_bytes(s, true, true, &mut x, &mut y) {
        return crate::jsstr::byte_slice(s, x, y);
    }
    let cs = s.chars().collect::<Vec<char>>();
    let mut a: int = 0;
    let mut b: int = cs.len() as int;
    while a < b && is_js_space(cs[a as usize]) {
        a += 1;
    }
    while b > a && is_js_space(cs[(b - 1) as usize]) {
        b -= 1;
    }
    let mut out = String::new();
    let mut i = a;
    while i < b {
        out.push(cs[i as usize]);
        i += 1;
    }
    out
}

pub fn js_trim_start(s: &str) -> String {
    let mut x: int = 0;
    let mut y: int = 0;
    if trim_bytes(s, true, false, &mut x, &mut y) {
        return crate::jsstr::byte_slice(s, x, y);
    }
    let cs = s.chars().collect::<Vec<char>>();
    let mut a: int = 0;
    while a < cs.len() as int && is_js_space(cs[a as usize]) {
        a += 1;
    }
    let mut out = String::new();
    let mut i = a;
    while i < cs.len() as int {
        out.push(cs[i as usize]);
        i += 1;
    }
    out
}

pub fn js_trim_end(s: &str) -> String {
    let mut x: int = 0;
    let mut y: int = 0;
    if trim_bytes(s, false, true, &mut x, &mut y) {
        return crate::jsstr::byte_slice(s, x, y);
    }
    let cs = s.chars().collect::<Vec<char>>();
    let mut b: int = cs.len() as int;
    while b > 0 && is_js_space(cs[(b - 1) as usize]) {
        b -= 1;
    }
    let mut out = String::new();
    let mut i: int = 0;
    while i < b {
        out.push(cs[i as usize]);
        i += 1;
    }
    out
}

fn digit_of(c: char) -> int {
    if c >= '0' && c <= '9' {
        return (c as int) - 48;
    }
    if c >= 'a' && c <= 'z' {
        return (c as int) - 87;
    }
    if c >= 'A' && c <= 'Z' {
        return (c as int) - 55;
    }
    99
}

/// A decimal literal as StringNumericLiteral reads it; NaN when it is not.
fn decimal(s: &str) -> double {
    let cs = s.chars().collect::<Vec<char>>();
    let n = cs.len() as int;
    let mut i: int = 0;
    if i < n && (cs[0] == '+' || cs[0] == '-') {
        i += 1;
    }
    let body_start = i;
    let mut rest = String::new();
    let mut k = i;
    while k < n {
        rest.push(cs[k as usize]);
        k += 1;
    }
    if rest.as_str() == "Infinity" {
        return if cs[0] == '-' { -infinity() } else { infinity() };
    }
    let mut digits = 0;
    while i < n && cs[i as usize] >= '0' && cs[i as usize] <= '9' {
        i += 1;
        digits += 1;
    }
    if i < n && cs[i as usize] == '.' {
        i += 1;
        while i < n && cs[i as usize] >= '0' && cs[i as usize] <= '9' {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return nan();
    }
    if i < n && (cs[i as usize] == 'e' || cs[i as usize] == 'E') {
        i += 1;
        if i < n && (cs[i as usize] == '+' || cs[i as usize] == '-') {
            i += 1;
        }
        let mut ed = 0;
        while i < n && cs[i as usize] >= '0' && cs[i as usize] <= '9' {
            i += 1;
            ed += 1;
        }
        if ed == 0 {
            return nan();
        }
    }
    if i != n {
        return nan();
    }
    let _ = body_start;
    let mut text = String::from(s);
    if text.starts_with("+") {
        text = String::from(&text[1..]);
    }
    if text.starts_with(".") {
        text = format!("0{}", text);
    } else if text.starts_with("-.") {
        text = format!("-0{}", &text[1..]);
    }
    text.parse::<f64>().unwrap_or(nan())
}

/// ToNumber of a string.
/// Rust: a plain decimal literal (sign, digits, a point, an exponent; no
/// spaces, no other base, not Infinity) read by Rust's own correctly
/// rounded parser, without string_to_number's trimmed copy and char
/// vectors (JSON.parse's numbers, Number("12.5"), parseFloat's common
/// case). NaN when `s` is anything else (and on the other targets):
/// string_to_number's own way.
#[ranger::target(rust)]
pub fn quick_decimal(s: &str) -> double {
    let b = s.as_bytes();
    let n = b.len();
    if n == 0 || n > 64 {
        return nan();
    }
    let mut i = 0;
    if b[0] == b'+' || b[0] == b'-' {
        i = 1;
    }
    let mut digits = 0;
    while i < n && b[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < n && b[i] == b'.' {
        i += 1;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return nan();
    }
    if i < n && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < n && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let e0 = i;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == e0 {
            return nan();
        }
    }
    if i != n {
        return nan();
    }
    s.parse::<f64>().unwrap_or(f64::NAN)
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn quick_decimal(_s: &str) -> double {
    nan()
}

pub fn string_to_number(s: &str) -> double {
    let q = quick_decimal(s);
    if !is_nan(q) {
        return q;
    }
    let t = js_trim(s);
    if t.is_empty() {
        return 0.0;
    }
    if t.as_bytes().len() > 2 && t.as_bytes()[0] == 48 {
        let p = t.as_bytes()[1];
        let base: int = if p == 120 || p == 88 {
            16
        } else if p == 111 || p == 79 {
            8
        } else if p == 98 || p == 66 {
            2
        } else {
            0
        };
        if base > 0 {
            let mut v: double = 0.0;
            let mut first = true;
            for c in t.chars() {
                if first {
                    first = false;
                    continue;
                }
                if c == 'x' || c == 'X' || c == 'o' || c == 'O' || c == 'b' || c == 'B' {
                    if v == 0.0 {
                        continue;
                    }
                }
                let d = digit_of(c);
                if d >= base {
                    return nan();
                }
                v = v * (base as double) + (d as double);
            }
            return v;
        }
    }
    decimal(t.as_str())
}

/// parseFloat: the longest prefix that is a decimal literal.
pub fn parse_float(s: &str) -> double {
    let t = js_trim_start(s);
    let cs = t.chars().collect::<Vec<char>>();
    let n = cs.len() as int;
    let mut i: int = 0;
    if i < n && (cs[0] == '+' || cs[0] == '-') {
        i += 1;
    }
    let mut tail = String::new();
    let mut k = i;
    while k < n && k < i + 8 {
        tail.push(cs[k as usize]);
        k += 1;
    }
    if tail.starts_with("Infinity") {
        return if n > 0 && cs[0] == '-' { -infinity() } else { infinity() };
    }
    let mut end = i;
    let mut digits = 0;
    while end < n && cs[end as usize] >= '0' && cs[end as usize] <= '9' {
        end += 1;
        digits += 1;
    }
    if end < n && cs[end as usize] == '.' {
        let mut e2 = end + 1;
        let mut fd = 0;
        while e2 < n && cs[e2 as usize] >= '0' && cs[e2 as usize] <= '9' {
            e2 += 1;
            fd += 1;
        }
        if fd > 0 || digits > 0 {
            end = e2;
            digits += fd;
        }
    }
    if digits == 0 {
        return nan();
    }
    if end < n && (cs[end as usize] == 'e' || cs[end as usize] == 'E') {
        let mut e2 = end + 1;
        if e2 < n && (cs[e2 as usize] == '+' || cs[e2 as usize] == '-') {
            e2 += 1;
        }
        let mut ed = 0;
        while e2 < n && cs[e2 as usize] >= '0' && cs[e2 as usize] <= '9' {
            e2 += 1;
            ed += 1;
        }
        if ed > 0 {
            end = e2;
        }
    }
    let mut text = String::new();
    let mut j: int = 0;
    while j < end {
        text.push(cs[j as usize]);
        j += 1;
    }
    decimal(text.as_str())
}

/// parseInt(s, radix)
pub fn parse_int(s: &str, radix_in: int) -> double {
    if parse_int_ascii_ok(s) {
        return parse_int_ascii(s, radix_in);
    }
    let t = js_trim_start(s);
    let cs = t.chars().collect::<Vec<char>>();
    let n = cs.len() as int;
    let mut i: int = 0;
    let mut sign: double = 1.0;
    if i < n && (cs[0] == '+' || cs[0] == '-') {
        if cs[0] == '-' {
            sign = -1.0;
        }
        i += 1;
    }
    let mut radix = radix_in;
    let mut strip = true;
    if radix != 0 {
        if radix < 2 || radix > 36 {
            return nan();
        }
        if radix != 16 {
            strip = false;
        }
    } else {
        radix = 10;
    }
    if strip && i + 1 < n && cs[i as usize] == '0' && (cs[(i + 1) as usize] == 'x' || cs[(i + 1) as usize] == 'X') {
        i += 2;
        radix = 16;
    }
    let mut v: double = 0.0;
    let mut any = false;
    let start = i;
    while i < n {
        let d = digit_of(cs[i as usize]);
        if d >= radix {
            break;
        }
        v = v * (radix as double) + (d as double);
        any = true;
        i += 1;
    }
    if !any {
        return nan();
    }
    // past 15 decimal digits the running v * 10 + d rounds at every step:
    // the digits as a decimal literal, rounded once (as Number() does)
    if radix == 10 && i - start > 15 {
        let mut text = String::new();
        let mut j = start;
        while j < i {
            text.push(cs[j as usize]);
            j += 1;
        }
        return sign * decimal(text.as_str());
    }
    sign * v
}

fn floor(x: double) -> double {
    x.floor()
}

/// Rust: whether parse_int_ascii takes `s` (an ASCII text); false on the
/// other targets.
#[ranger::target(rust)]
fn parse_int_ascii_ok(s: &str) -> bool {
    s.is_ascii()
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
fn parse_int_ascii_ok(_s: &str) -> bool {
    false
}

/// Rust: parse_int of an ASCII text over its bytes (the same steps, no char
/// vectors).
#[ranger::target(rust)]
fn parse_int_ascii(s: &str, radix_in: int) -> double {
    let b = s.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    while i < n && (b[i] == b' ' || (b[i] >= 9 && b[i] <= 13)) {
        i += 1;
    }
    let mut sign: double = 1.0;
    if i < n && (b[i] == b'+' || b[i] == b'-') {
        if b[i] == b'-' {
            sign = -1.0;
        }
        i += 1;
    }
    let mut radix = radix_in;
    let mut strip = true;
    if radix != 0 {
        if radix < 2 || radix > 36 {
            return nan();
        }
        if radix != 16 {
            strip = false;
        }
    } else {
        radix = 10;
    }
    if strip && i + 1 < n && b[i] == b'0' && (b[i + 1] == b'x' || b[i + 1] == b'X') {
        i += 2;
        radix = 16;
    }
    let mut v: double = 0.0;
    let mut any = false;
    let start = i;
    while i < n {
        let c = b[i];
        let d: int = if c >= b'0' && c <= b'9' {
            (c - b'0') as int
        } else if c >= b'a' && c <= b'z' {
            (c - b'a') as int + 10
        } else if c >= b'A' && c <= b'Z' {
            (c - b'A') as int + 10
        } else {
            99
        };
        if d >= radix {
            break;
        }
        v = v * (radix as double) + (d as double);
        any = true;
        i += 1;
    }
    if !any {
        return nan();
    }
    // past 15 decimal digits: rounded once, as parse_int does
    if radix == 10 && i - start > 15 {
        return sign * decimal(&s[start..i]);
    }
    sign * v
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
fn parse_int_ascii(_s: &str, _radix_in: int) -> double {
    0.0
}

pub fn to_integer(x: double) -> double {
    if is_nan(x) {
        return 0.0;
    }
    if !is_finite(x) {
        return x;
    }
    if x < 0.0 {
        -floor(-x)
    } else {
        floor(x)
    }
}

pub fn to_uint32(x: double) -> double {
    if !is_finite(x) {
        return 0.0;
    }
    let t = to_integer(x);
    let m = t - floor(t / 4294967296.0) * 4294967296.0;
    m
}

pub fn to_int32(x: double) -> int {
    if x >= -2147483648.0 && x <= 2147483647.0 {
        // the common case: already in range
        return x as int;
    }
    let m = to_uint32(x);
    // in doubles: 2^31 and up does not fit a 32-bit int
    if m >= 2147483648.0 {
        (m - 4294967296.0) as int
    } else {
        m as int
    }
}

pub fn radix_string(x: double, radix: int) -> String {
    if radix == 10 {
        return number_to_string(x);
    }
    if is_nan(x) {
        return String::from("NaN");
    }
    if !is_finite(x) {
        return if x < 0.0 { String::from("-Infinity") } else { String::from("Infinity") };
    }
    let quick = quick_radix(x, radix);
    if !quick.is_empty() {
        return quick;
    }
    let neg = x < 0.0;
    let mut v = if neg { -x } else { x };
    let digits = "0123456789abcdefghijklmnopqrstuvwxyz".chars().collect::<Vec<char>>();
    let mut ip = floor(v);
    let mut fp = v - ip;
    let mut int_part: Vec<char> = Vec::new();
    if ip == 0.0 {
        int_part.push('0');
    }
    let r = radix as double;
    while ip > 0.0 {
        let q = floor(ip / r);
        let mut d = (ip - q * r) as int;
        // the product rounds for big doubles: keep the digit in range
        if d < 0 {
            d = 0;
        }
        if d >= radix {
            d = radix - 1;
        }
        int_part.push(digits[d as usize]);
        ip = q;
    }
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    let mut k = int_part.len() as int - 1;
    while k >= 0 {
        out.push(int_part[k as usize]);
        k -= 1;
    }
    if fp > 0.0 {
        out.push('.');
        let mut count = 0;
        while fp > 0.0 && count < 52 {
            fp = fp * r;
            let d = floor(fp) as int;
            out.push(digits[d as usize]);
            fp = fp - (d as double);
            count += 1;
        }
    }
    v = 0.0;
    let _ = v;
    out
}

/// Rust: radix_string's digits written as bytes into one string, no
/// char vectors (the same digits as its own way). Empty on the other
/// targets.
#[ranger::target(rust)]
fn quick_radix(x: double, radix: int) -> String {
    const DIG: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let neg = x < 0.0;
    let v = if neg { -x } else { x };
    if v < 9007199254740992.0 && v == v.floor() {
        // a safe integer: its digits by integer division, no big buffer
        let mut u = v as u64;
        let r = radix as u64;
        let mut small = [0u8; 66];
        let mut p = small.len();
        loop {
            p -= 1;
            small[p] = DIG[(u % r) as usize];
            u /= r;
            if u == 0 {
                break;
            }
        }
        if neg && v != 0.0 {
            p -= 1;
            small[p] = b'-';
        }
        return String::from(std::str::from_utf8(&small[p..]).unwrap_or(""));
    }
    // V8's DoubleToRadixCString: the fraction's digits only as far as
    // they tell this double from its neighbours (delta, half the gap to the
    // next double), rounded at the end; then the integer part, whose digits
    // below the double's precision are '0' (exact fmod and division)
    let r = radix as f64;
    let mut ip = v.floor();
    let mut fp = v - ip;
    let next = f64::from_bits(v.to_bits() + 1);
    let mut delta = 0.5 * (next - v);
    let tiny = f64::from_bits(1);
    if !(delta > tiny) {
        delta = tiny;
    }
    let mut frac: Vec<u8> = Vec::new();
    if fp >= delta {
        loop {
            fp *= r;
            delta *= r;
            let d = fp.floor();
            let di = d as usize;
            frac.push(DIG[if di < 36 { di } else { 35 }]);
            fp -= d;
            if fp > 0.5 || (fp == 0.5 && (di & 1) == 1) {
                if fp + delta > 1.0 {
                    // round up, carrying into the digits before
                    loop {
                        match frac.pop() {
                            None => {
                                ip += 1.0;
                                break;
                            }
                            Some(c) => {
                                let cd = if c > b'9' { (c - b'a' + 10) as i64 } else { (c - b'0') as i64 };
                                if cd + 1 < radix as i64 {
                                    frac.push(DIG[(cd + 1) as usize]);
                                    break;
                                }
                            }
                        }
                    }
                    break;
                }
            }
            if !(fp >= delta) {
                break;
            }
        }
    }
    let mut digits: Vec<u8> = Vec::new();
    while (ip / r) >= 9007199254740992.0 {
        ip /= r;
        digits.push(b'0');
    }
    loop {
        let rem = ip % r;
        let ri = rem as usize;
        digits.push(DIG[if ri < 36 { ri } else { 35 }]);
        ip = (ip - rem) / r;
        if !(ip > 0.0) {
            break;
        }
    }
    let mut out = String::with_capacity(digits.len() + frac.len() + 2);
    if neg {
        out.push('-');
    }
    let mut k = digits.len();
    while k > 0 {
        k -= 1;
        out.push(digits[k] as char);
    }
    if !frac.is_empty() {
        out.push('.');
        for b in frac.iter() {
            out.push(*b as char);
        }
    }
    out
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
fn quick_radix(_x: double, _radix: int) -> String {
    String::new()
}

/// Number.prototype.toFixed
pub fn to_fixed(x: double, d: int) -> String {
    if is_nan(x) {
        return String::from("NaN");
    }
    if x >= 1e21 || x <= -1e21 {
        return number_to_string(x);
    }
    let neg = x < 0.0;
    let v = if neg { -x } else { x };
    let mut scale: double = 1.0;
    let mut i = 0;
    while i < d {
        scale = scale * 10.0;
        i += 1;
    }
    let n = floor(v * scale + 0.5);
    // an integer past 2^31: its exact decimal digits
    let mut s = if n < 2147483647.0 { format!("{}", n as int) } else { crate::bigint::from_double(n) };
    if d > 0 {
        while (s.as_bytes().len() as int) <= d {
            s = format!("0{}", s);
        }
        let len = s.as_bytes().len() as int;
        let head = String::from(&s[0..((len - d) as usize)]);
        let tail = String::from(&s[((len - d) as usize)..]);
        s = format!("{}.{}", head, tail);
    }
    if neg && n != 0.0 {
        return format!("-{}", s);
    }
    if neg && d > 0 {
        return format!("-{}", s);
    }
    s
}

/// Rust: `x` as JavaScript writes it (Number::toString, ECMA-262
/// 6.1.6.1.20) for every finite x but 0: Ryu's shortest digits (d2s.rs)
/// placed by the spec's rules in one buffer, without the formatter (four
/// to five times faster; JSON.stringify of numbers and `n + "px"` spend
/// their time here). Whole numbers keep their fast path in
/// number_to_string. Empty for 0, NaN and the infinities (and on the
/// other targets): number_to_string's own way.
#[ranger::target(rust)]
pub fn quick_num_string(x: double) -> String {
    let mut b: Vec<u8> = Vec::with_capacity(24);
    if !write_num(x, &mut b) {
        return String::new();
    }
    // SAFETY: write_num writes only ASCII
    unsafe { String::from_utf8_unchecked(b) }
}

/// Rust: number_to_string(x) appended to `out` without a string of its
/// own (JSON.stringify's numbers).
#[ranger::target(rust)]
pub fn push_number(out: &mut String, x: double) {
    // SAFETY: write_num appends only ASCII, so `out` stays UTF-8
    let v = unsafe { out.as_mut_vec() };
    if !write_num(x, v) {
        out.push_str(number_to_string(x).as_str());
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn push_number(out: &mut String, x: double) {
    out.push_str(number_to_string(x).as_str());
}

/// quick_num_string's text appended to `b`; false (nothing written) for
/// 0, NaN and the infinities.
#[ranger::target(rust)]
fn write_num(x: f64, b: &mut Vec<u8>) -> bool {
    if x == 0.0 || !(x - x == 0.0) {
        return false;
    }
    let neg = x < 0.0;
    let a = if neg { -x } else { x };
    if neg {
        b.push(b'-');
    }
    // whole numbers below 2^53: their digits
    if a < 9007199254740992.0 && a == a.trunc() {
        push_u64(b, a as u64);
        return true;
    }
    let (m, e) = crate::d2s::shortest(a);
    // m's digits, most significant first, at the end of dig
    let mut dig = [0u8; 20];
    let mut p = 20;
    let mut v = m;
    while v >= 100 {
        let r = (v % 100) as usize;
        v /= 100;
        p -= 2;
        dig[p] = DIGIT_PAIRS[r * 2];
        dig[p + 1] = DIGIT_PAIRS[r * 2 + 1];
    }
    if v >= 10 {
        p -= 2;
        dig[p] = DIGIT_PAIRS[v as usize * 2];
        dig[p + 1] = DIGIT_PAIRS[v as usize * 2 + 1];
    } else {
        p -= 1;
        dig[p] = b'0' + v as u8;
    }
    let d = &dig[p..];
    let k = d.len() as i32;
    // x = 0.d1…dk × 10^n
    let n = e + k;
    if k <= n && n <= 21 {
        b.extend_from_slice(d);
        for _ in 0..(n - k) {
            b.push(b'0');
        }
    } else if 0 < n && n <= 21 {
        b.extend_from_slice(&d[..n as usize]);
        b.push(b'.');
        b.extend_from_slice(&d[n as usize..]);
    } else if -6 < n && n <= 0 {
        b.push(b'0');
        b.push(b'.');
        for _ in 0..(-n) {
            b.push(b'0');
        }
        b.extend_from_slice(d);
    } else {
        b.push(d[0]);
        if k > 1 {
            b.push(b'.');
            b.extend_from_slice(&d[1..]);
        }
        b.push(b'e');
        let ex = n - 1;
        b.push(if ex >= 0 { b'+' } else { b'-' });
        push_u64(b, if ex < 0 { -ex } else { ex } as u64);
    }
    true
}

#[ranger::target(rust)]
fn push_u64(b: &mut Vec<u8>, v: u64) {
    let mut buf = [0u8; 20];
    let mut p = 20;
    let mut v = v;
    loop {
        p -= 1;
        buf[p] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    b.extend_from_slice(&buf[p..]);
}

#[ranger::target(rust)]
const DIGIT_PAIRS: &[u8; 200] = b"0001020304050607080910111213141516171819\
2021222324252627282930313233343536373839\
4041424344454647484950515253545556575859\
6061626364656667686970717273747576777879\
8081828384858687888990919293949596979899";

/// The decimal digits of `n` (>= 0) appended to `s`, no temporary string.
#[ranger::target(rust)]
fn push_int(s: &mut String, n: i64) {
    let mut buf = [0u8; 20];
    let mut v = n as u64;
    let mut p = buf.len();
    loop {
        p -= 1;
        buf[p] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for b in &buf[p..] {
        s.push(*b as char);
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn quick_num_string(_x: double) -> String {
    String::new()
}

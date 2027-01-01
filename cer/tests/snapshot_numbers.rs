// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers in the unit and snapshot texts: every digit boundary both ways,
//! and the ends of a 32-bit `int` (what Ranger's C++ has), which the text
//! once held doubled.

use cer::unit::{put_num, Reader};
use cer::Engine;

#[test]
fn put_num_reads_back() {
    let mut ns: Vec<i64> = vec![0, 1, -1, 2, -2, 2147483647, -2147483647, -2147483648, 1073741823, 1073741824, -1073741824, -1073741825];
    for b in 3..53 {
        let p = 1i64 << b;
        ns.extend_from_slice(&[p - 1, p, p + 1, -p + 1, -p, -p - 1]);
    }
    let mut s = String::new();
    for n in ns.iter() {
        put_num(&mut s, *n);
    }
    let mut r = Reader::new(&s);
    for n in ns.iter() {
        assert_eq!(r.num(), *n);
    }
    assert!(!r.bad);
    assert_eq!(r.pos, r.len);
}

#[test]
fn digits_as_before() {
    // the text is the one earlier engines wrote: 2v (or -2v - 1) in 5-bit
    // digits, lowest first
    for v in [0i64, 7, 15, 16, -16, -17, 511, 512, 123456789, -987654321] {
        let mut want = String::new();
        let mut z = if v >= 0 { v * 2 } else { -v * 2 - 1 };
        while z >= 32 {
            want.push((80 + z % 32) as u8 as char);
            z /= 32;
        }
        want.push((48 + z) as u8 as char);
        let mut got = String::new();
        put_num(&mut got, v);
        assert_eq!(got, want, "{}", v);
    }
}

#[test]
fn large_numbers_in_a_snapshot() {
    let mut e = Engine::new();
    e.eval("var a = [2147483647, 2147483648, -2147483648, 1073741824, 9007199254740991, -9007199254740991, 1e300, -0]; Math.random()");
    let mut e2 = Engine::from_snapshot(&e.snapshot());
    assert_eq!(e2.error, "");
    assert_eq!(e2.eval("a.join() + ' ' + (1 / a[7])"), "2147483647,2147483648,-2147483648,1073741824,9007199254740991,-9007199254740991,1e+300,0 -Infinity");
    assert_eq!(e2.eval("Math.random()"), e.eval("Math.random()"));
}

#[test]
fn source_text_as_it_is() {
    // a program's source (every function shows it) is ASCII with line ends:
    // in the text as it is, not by code point
    let mut e = Engine::new();
    let src = format!("function f() {{\n\treturn 1;\n}}\n{}", "// a line of a comment\n".repeat(1000));
    let before = e.snapshot().len();
    e.eval(&src);
    let text = e.snapshot();
    assert!(text.contains("function f() {\n\treturn 1;\n}\n"));
    assert!(text.len() < before + src.len() + 2000);
    let mut e2 = Engine::from_snapshot(&text);
    assert_eq!(e2.eval("f() + String(f)"), "1function f() {\n\treturn 1;\n}");
}

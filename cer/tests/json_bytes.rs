// SPDX-License-Identifier: AGPL-3.0-or-later
//! JSON.parse has two byte parsers: json_parse_fast's in Rust and
//! Vm::jc_parse, which Ranger's C++ runs. They must agree, on good texts
//! and bad ones.

use cer::value::Val;
use cer::vm::json_parse_fast;
use cer::Engine;

fn both(e: &mut Engine, text: &str) -> (String, String) {
    let mut out: Vec<String> = Vec::new();
    for k in 0..2 {
        let vm = &mut e.vm;
        let mut v = Val::Undef();
        if k == 0 {
            json_parse_fast(vm, text, &mut v);
        } else {
            v = vm.jc_parse(text);
        }
        if vm.throwing {
            vm.throwing = false;
            out.push(String::from("throws"));
            continue;
        }
        let mut t = String::new();
        let none = Val::Undef();
        let mut stack: Vec<ranger::prelude::int> = Vec::new();
        vm.json_write(v, &none, &Vec::new(), "", "", &mut stack, &mut t);
        assert!(vm.temp_roots.is_empty(), "{}", text);
        out.push(t);
    }
    (out[0].clone(), out[1].clone())
}

#[test]
fn the_two_parsers_agree() {
    let mut e = Engine::new();
    let good = [
        "0", "-0", "-1.5e3", "12345678901234567890", "0.1", "1E+2", "1e-7", "123456789012345", "1234567890123456", "3.14159265358979323846",
        "true", "false", "null", "\"\"", "\"a\"", " \n\t\r[ ] ", "{}", "[1,2,[3,{\"a\":null}]]",
        "[{\"a\":1,\"b\":2},{\"a\":3,\"b\":4},{\"b\":5,\"a\":6},{\"a\":1,\"bb\":2},{\"a\":1}]",
        "{\"a\":1,\"a\":2,\"1\":3,\"0\":4,\"__proto__\":5}", "[{\"k\":{\"k\":{\"k\":1}}},{\"k\":{\"k\":{\"k\":1}}}]",
        "\"\\n\\t\\r\\b\\f\\/\\\\\\\"x\\u0041\\u00e4\\ud83d\\ude00y\"", "\"\\ud83d\"", "\"\\ude00\\ud83dz\"", "\"ääkköset 😀\"", "{\"ä\\u0041\":\"😀\\\"\"}",
    ];
    for t in good {
        let (a, b) = both(&mut e, t);
        assert_ne!(a, "throws", "{}", t);
        assert_eq!(a, b, "{}", t);
        // every text cut short: the same outcome
        for (i, _) in t.char_indices() {
            let (a, b) = both(&mut e, &t[..i]);
            assert_eq!(a, b, "{}", &t[..i]);
        }
    }
    let bad = [
        "", "01", "-", "-a", "1.", "1.e3", ".5", "+1", "1e", "1e+", "1-2", "1.2.3", "tru", "trues", "nul", "[1,]", "[,1]", "{\"a\"}", "{\"a\":}", "{\"a\":1,}", "{a:1}",
        "\"\\x\"", "\"\\u12g4\"", "\"a\nb\"", "\"a\\n\u{1}\"", "[1 2]", "1 2", "{\"a\":1 \"b\":2}", "é", "]", "[}", "'a'",
    ];
    for t in bad {
        let (a, b) = both(&mut e, t);
        assert_eq!(a, "throws", "{}", t);
        assert_eq!(b, "throws", "{}", t);
    }
}

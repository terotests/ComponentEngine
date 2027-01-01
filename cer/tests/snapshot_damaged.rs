// Engine::from_snapshot on damaged text: "not a snapshot", never a panic or
// an abort. Each case was a crash before (found with Ranger's -verify-all).
use cer::Engine;

/// a number as the snapshot writer puts it (unit::put_num)
fn enc(v: i64) -> String {
    let mut z = if v >= 0 { v * 2 } else { -v * 2 - 1 };
    let mut s = String::new();
    loop {
        let d = z % 32;
        z /= 32;
        if z == 0 {
            s.push((48 + d) as u8 as char);
            return s;
        }
        s.push((80 + d) as u8 as char);
    }
}

/// the format number, then the rest
fn text(rest: &str) -> String {
    format!("{}{}", enc(3), rest)
}

#[test]
fn too_many_digits() {
    // was: i64 overflow in Reader::num (a panic with overflow checks)
    let e = Engine::from_snapshot(&text(&format!("{}1", "P".repeat(20))));
    assert_eq!(e.error, "not a snapshot");
}

#[test]
fn huge_count() {
    // was: Vec::with_capacity(2^40) -> memory allocation failed, abort
    let e = Engine::from_snapshot(&text(&enc(1i64 << 40)));
    assert_eq!(e.error, "not a snapshot");
}

#[test]
fn cut_character() {
    // was: slicing inside a two-byte character -> panic
    let e = Engine::from_snapshot(&text(&format!("{}{}\u{e9}", enc(1), enc(3))));
    assert_eq!(e.error, "not a snapshot");
}

#[test]
fn good_snapshot_still_restores() {
    let mut e = Engine::new();
    e.eval("var o = {a: 1, s: 'h\u{e9}'};");
    let e2 = Engine::from_snapshot(&e.snapshot());
    assert_eq!(e2.error, "");
}

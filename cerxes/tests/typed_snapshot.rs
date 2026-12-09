// SPDX-License-Identifier: AGPL-3.0-or-later
//
// ArrayBuffers through a snapshot: bytes (fresh and written), a Float64
// buffer held as elements, shared views and a DataView come back with the
// same contents, and keep working.

use cerxes::Engine;

const SETUP: &str = "
var fresh = new Uint8Array(5);
var b = new ArrayBuffer(16), u8 = new Uint8Array(b), i32 = new Int32Array(b, 4, 2), dv = new DataView(b);
u8[0] = 250; i32[1] = -2; dv.setFloat32(4, 1.5, true);
var f64 = new Float64Array([1.25, -0, NaN]);
var i16 = new Int16Array([-1, 300, -32768]);
";
const CHECK: &str = "[Array.from(fresh).join(' '), Array.from(u8).join(' '), i32[0], i32[1], dv.getFloat32(4, true),
  Object.is(f64[1], -0), f64[0], isNaN(f64[2]), Array.from(i16).join(' '), (u8[15] = 9, u8[15]), (f64[2] = 4, f64.join(' '))].join('|')";
const WANT: &str = "0 0 0 0 0|250 0 0 0 0 0 192 63 254 255 255 255 0 0 0 0|1069547520|-2|1.5|true|1.25|true|-1 300 -32768|9|1.25 0 4";

#[test]
fn buffers_through_a_snapshot() {
    let mut e = Engine::new();
    e.eval(SETUP);
    assert_eq!(e.eval(CHECK), WANT);
    let mut e = Engine::new();
    e.eval(SETUP);
    let snap = e.snapshot();
    let mut r = Engine::from_snapshot(&snap);
    assert!(r.error.is_empty(), "{}", r.error);
    assert_eq!(r.eval(CHECK), WANT);
    // and again from the restored engine's own snapshot
    let mut r2 = Engine::from_snapshot(&r.snapshot());
    assert_eq!(r2.eval("Array.from(u8).slice(12).join(' ') + '|' + f64.join(' ')"), "0 0 0 9|1.25 0 4");
}

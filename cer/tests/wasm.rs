// WebAssembly in CEr (src/wasm.rs, src/wasmx.rs): tests/wasm_api.js runs a
// small module through the JS API; the expected text is what Node prints.
use cer::Engine;

const WANT: &str = "env.log:function,env.g:global|13|49 -7|6765 500500|log 105|6|15 1.4142135623730951|true|RuntimeError|hi!|1 0 131072|42|2 true -3|true|true|true false|9|65536 1 196608|true/false,true/false,true/false|async 55";

#[test]
fn wasm_api() {
    let src = include_str!("wasm_api.js");
    let mut e = Engine::new();
    e.eval(src);
    assert_eq!(e.eval("globalThis.done"), WANT);
}

#[test]
fn wasm_api_rc_checked() {
    let src = include_str!("wasm_api.js");
    let mut e = Engine::new();
    e.vm.rc_stress();
    e.eval(src);
    assert_eq!(e.eval("globalThis.done"), WANT);
    assert_eq!(e.vm.rc_errors, 0, "{}", e.vm.rc_log.join("; "));
}

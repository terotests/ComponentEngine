// Vm::clock_ahead: a host that skips the wait for a page's next timer moves
// the scripts' clock on by what it skipped; Date and new Date agree, and a
// deadline still counts the wall clock.
use cerxes::Engine;

#[test]
fn scripts_clock_ahead_of_the_wall() {
    let mut e = Engine::new();
    e.eval("var a = Date.now(), d = new Date().getTime();");
    e.vm.clock_ahead += 60000.0;
    let r = e.eval("var b = Date.now(), c = new Date().getTime(); [b - a >= 60000 && b - a < 70000, c - d >= 60000 && c - d < 70000, new Date(5).getTime()].join()");
    assert_eq!(e.error, "");
    assert_eq!(r, "true,true,5");
}

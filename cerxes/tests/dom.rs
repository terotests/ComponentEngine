// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The DOM's nodes (dom.rs): a tree no object reaches is freed, one that an
// object reaches lives as a whole, counts stay right under random changes,
// and the table goes through a snapshot.

use cerxes::Engine;

const DOM: &str = "
var D = __dom, H = 'http://www.w3.org/1999/xhtml', S = 'http://www.w3.org/2000/svg', docu = null;
class N { constructor() { this.x = null; } }
class El extends N { constructor(q, ns) { super(); D.make(this, 1, docu, q, ns); } }
class Tx extends N { constructor(t, k) { super(); D.make(this, k || 3, docu, t, null); } }
class Fr extends N { constructor() { super(); D.make(this, 11, docu, null, null); } }
class Do extends N { constructor() { super(); D.make(this, 9, null, null, null); } }
var gs = { parentNode: 'gParent', childNodes: 'gLiveKids', firstChild: 'gFirst', lastChild: 'gLast', nextSibling: 'gNext', data: 'gData', localName: 'gLocal', textContent: 'gText' };
for (var k in gs) Object.defineProperty(N.prototype, k, { get: D[gs[k]], configurable: true });
D.init(function (k, q, ns) { return k === 1 ? new El(q, ns) : k === 11 ? new Fr() : new Tx('', k); }, function (i) { return this[i]; }, H, S, []);
docu = new Do();
function add(p, n) { D.insert(p, n, null); return n; }
function used() { gc(); gc(); return D.stats()[0]; }
";

#[test]
fn trees_are_freed_whole() {
    let mut e = Engine::new();
    e.eval(DOM);
    let r = e.eval(
        "var a = used();
         (function () { for (var i = 0; i < 200; i++) { var r = new El('div', H); add(add(r, new El('b', H)), new Tx('t' + i)); r.childNodes; } })();
         var b = used();
         var kept = (function () { var r = new El('ul', H); r.x = { mark: 1 }; var l = add(r, new El('li', H)); D.setAttr(r, 'class', 'k' + 1); return add(l, new Tx('dee' + 'p')); })();
         var c = used();
         var up = kept.parentNode.parentNode;
         [a, b, c, up.localName, up.x.mark, D.attr(up, 'class'), up.textContent].join(' ')",
    );
    assert_eq!(r, "1 1 4 ul 1 k1 deep");
    assert_eq!(e.eval("kept = up = null; used()"), "1");
}

#[test]
fn counts_under_random_changes() {
    let mut e = Engine::new();
    e.vm.rc_check = true;
    e.vm.zct_min = 1;
    e.eval(DOM);
    let r = e.eval(
        "var rnd = 5; function R(n) { rnd = (rnd * 1103515245 + 12345) % 2147483648; return Math.floor(rnd / 65536) % n; }
         var pool = [docu];
         for (var i = 0; i < 4000; i++) {
           var w = R(12), p = pool[R(pool.length)];
           if (w < 4) { var n = new El('e' + R(4), H); n.x = [i]; pool.push(n); }
           else if (w < 6) pool.push(new Tx('text ' + i));
           else if (w < 9) { var c = pool[1 + R(pool.length - 1)]; if (c && !D.contains(c, p)) { D.remove(c); D.insert(p, c, R(2) ? p.firstChild : null); } }
           else if (w === 9) D.setAttr(p, 'a' + R(3), 'v' + i);
           else if (w === 10) { D.delAttr(p, 'a' + R(3)); p.childNodes; }
           else if (pool.length > 30) { D.remove(pool[pool.length - 1]); pool.length -= 10; }
           if (i % 500 === 0) gc();
         }
         gc(); pool.length > 1",
    );
    assert_eq!(e.error, "");
    assert_eq!(r, "true");
    assert_eq!(e.vm.rc_errors, 0, "{:?}", e.vm.rc_log);
}

#[test]
fn nodes_through_a_snapshot() {
    let mut e = Engine::new();
    e.eval(DOM);
    e.eval(
        "var r = add(docu, new El('div', H)); D.build(['h', 'p', 'id', 'a', '', 't', 'one', '/', 'e', 'svg:i', ''].join('\\u0001'), docu, r);
         var t = new Tx('loose'); var id = D.nextId();",
    );
    let snap = e.snapshot();
    assert!(!snap.is_empty());
    let mut b = Engine::from_snapshot(&snap);
    assert!(b.error.is_empty(), "{}", b.error);
    let r = b.eval(
        "add(r, t); add(r, new El('svg:g', S)); gc();
         [D.nextId() - id, r.textContent, D.find(docu, 'a').localName, r.childNodes.length, r.lastChild.localName, D.stats()[0]].join(' ')",
    );
    assert_eq!(b.error, "");
    assert_eq!(r, "1 oneloose p 4 g 7");
}

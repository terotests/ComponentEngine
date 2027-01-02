// SPDX-License-Identifier: AGPL-3.0-or-later
//! The DOM's nodes, for a DOM written in JS over this engine: one table,
//! links as numbers, and a JS object for a node only once a script asks for
//! it. `__dom` has the calls that change the tree and those that read it;
//! its `g…` functions are getters for the node classes' prototypes
//! (Object.defineProperty), answered without a call frame (rvm.rs).
//!
//! A node's object is a plain object (C_OBJECT) whose `pos` is the node's
//! slot + NODE_POS. The object of a node nobody has asked for is made by
//! the DOM's own function (`__dom.init`), whose constructor calls
//! `__dom.make`, which then takes the node that waits.
//!
//! Collection: a tree lives as a whole. Reaching one node's object marks
//! every node of its tree, and their objects (trace_node); the trees no
//! object is reached of are freed by the collection (dom_sweep). The table
//! counts one reference to each object, so a reclaim never frees one.

use ranger::prelude::*;

use std::collections::HashMap;

use crate::jsstr;
use crate::value::*;
use crate::vm::*;

/// every function of `__dom`: which one is in the function's `pos`
pub const NF_DOM: int = 985;
pub const NODE_POS: i32 = 16;

// getters (this: the node)
pub const DG_PARENT: int = 0;
pub const DG_KIDS: int = 1;
pub const DG_FIRST: int = 2;
pub const DG_LAST: int = 3;
pub const DG_NEXT: int = 4;
pub const DG_PREV: int = 5;
pub const DG_PARENT_EL: int = 6;
pub const DG_KIND: int = 7;
pub const DG_ID: int = 8;
pub const DG_DOC: int = 9;
pub const DG_DATA: int = 10;
pub const DG_LOCAL: int = 11;
pub const DG_QNAME: int = 12;
pub const DG_NS: int = 13;
pub const DG_PREFIX: int = 14;
pub const DG_CONNECTED: int = 15;
pub const DG_FIRST_EL: int = 16;
pub const DG_LAST_EL: int = 17;
pub const DG_NEXT_EL: int = 18;
pub const DG_PREV_EL: int = 19;
pub const DG_EL_COUNT: int = 20;
pub const DG_TEXT: int = 21;
pub const DG_ATTRS: int = 22;
pub const DG_LIVE_KIDS: int = 23;
pub const DG_TAG: int = 24;
pub const DG_TOLD: int = 25;
pub const DG_VERSION: int = 26;
pub const DG_COUNT: int = 27;
pub const DG_INDEX: int = 28;
/// the first op that is no getter
pub const DF_MAKE: int = 40;
pub const DF_INIT: int = 41;
pub const DF_INSERT: int = 42;
pub const DF_REMOVE: int = 43;
pub const DF_MOVE: int = 44;
pub const DF_CONTAINS: int = 45;
pub const DF_ROOT: int = 46;
pub const DF_ATTR: int = 47;
pub const DF_SET_ATTR: int = 48;
pub const DF_DEL_ATTR: int = 49;
pub const DF_ATTR_NAME: int = 50;
pub const DF_ATTR_VALUE: int = 51;
pub const DF_SET_DATA: int = 52;
pub const DF_SET_DOC: int = 53;
pub const DF_HOOKS: int = 54;
pub const DF_AFTER: int = 55;
pub const DF_AFTER_EL: int = 56;
pub const DF_BY_ID: int = 57;
pub const DF_FIND: int = 58;
pub const DF_BUILD: int = 59;
pub const DF_TELL: int = 60;
pub const DF_UNTELL: int = 61;
pub const DF_SET_HOST: int = 62;
pub const DF_SET_NAME: int = 63;
pub const DF_TAG_BITS: int = 64;
pub const DF_CONTENT: int = 65;
pub const DF_SET_CONTENT: int = 66;
pub const DF_CLONE: int = 67;
pub const DF_NEXT_ID: int = 68;
pub const DF_ELEMENTS: int = 69;
pub const DF_KID_ELEMENTS: int = 70;
pub const DF_STATS: int = 71;
pub const DF_KID: int = 72;
pub const DF_HAS: int = 73;
pub const DF_PAIRS: int = 74;
pub const DF_SELECT: int = 75;
pub const DF_ATTR_VALUES: int = 76;

// what a tag's bits say (the DOM sets them, __dom.tagBits)
/// its elements do something when put in the page or taken out of it
pub const TB_HOOK: int = 1;
/// the DOM has more to tell of them than their attributes (tell's list)
pub const TB_LATE: int = 2;
/// their objects are made at once when a parser makes them
pub const TB_EAGER: int = 4;
/// a clone of one is the DOM's to make
pub const TB_OWN_CLONE: int = 8;

/// An element name in a namespace.
pub struct DomTag {
    /// the name as written, its local part, its prefix, tagName (atoms; -1)
    pub q: int,
    pub l: int,
    pub p: int,
    pub up: int,
    /// the namespace's atom, -1 for none
    pub ns: int,
    pub bits: int,
}

pub struct DomNode {
    /// nodeType, 0 for a free slot
    pub kind: i32,
    /// its JS object, -1 when none was asked for
    pub obj: i32,
    pub up: i32,
    pub first: i32,
    pub last: i32,
    pub prev: i32,
    pub next: i32,
    /// its document's slot, -1 for none
    pub doc: i32,
    /// a shadow root's host, a host's shadow root, a template's content
    pub host: i32,
    pub shadow: i32,
    pub inner: i32,
    /// how many children it has
    pub n: i32,
    /// counts the changes of its children
    pub ver: i32,
    /// its childNodes array, -1 until asked for
    pub kids: i32,
    /// its `__id`
    pub id: i32,
    pub tag: i32,
    /// the session its element was told in (tell)
    pub told: i32,
    /// a shadow root whose slots are assigned by script
    pub manual: bool,
    pub mark: bool,
    /// a text's or comment's characters
    pub data: Val,
    /// its attributes: names (atoms) and values, in order
    pub an: Vec<i32>,
    pub av: Vec<Val>,
}

impl DomNode {
    pub fn new(kind: i32, id: i32) -> DomNode {
        DomNode {
            kind: kind,
            obj: -1,
            up: -1,
            first: -1,
            last: -1,
            prev: -1,
            next: -1,
            doc: -1,
            host: -1,
            shadow: -1,
            inner: -1,
            n: 0,
            ver: 0,
            kids: -1,
            id: id,
            tag: -1,
            told: 0,
            manual: false,
            mark: false,
            data: Val::Undef(),
            an: Vec::new(),
            av: Vec::new(),
        }
    }
}

/// The table.
pub struct Dom {
    pub nodes: Vec<DomNode>,
    pub free: Vec<i32>,
    /// slot of each `__id` given, -1 once it is gone
    pub slots: Vec<i32>,
    pub tags: Vec<DomTag>,
    /// "<namespace atom> <name atom>" -> its tag
    pub tag_of: HashMap<String, int>,
    /// the DOM's maker of node objects, and childNodes' `item`
    pub maker: int,
    pub item: int,
    /// what childNodes of a node without children reads inside the DOM
    pub none: int,
    /// HTML's namespace (an atom), and SVG's
    pub html: int,
    pub svg: int,
    /// own properties of an element's object that tell lists it for
    pub odd: Vec<int>,
    pub a_style: int,
    pub a_disabled: int,
    pub a_id: int,
    /// the node that make() takes next, -1 for a new one
    pub wrap: int,
}

impl Dom {
    pub fn new() -> Dom {
        Dom {
            nodes: Vec::new(),
            free: Vec::new(),
            slots: Vec::new(),
            tags: Vec::new(),
            tag_of: HashMap::new(),
            maker: -1,
            item: -1,
            none: -1,
            html: -1,
            svg: -1,
            odd: Vec::new(),
            a_style: -1,
            a_disabled: -1,
            a_id: -1,
            wrap: -1,
        }
    }
}

/// The text pushed without the two characters the style engine's records
/// are split at.
fn push_clean(out: &mut String, s: &str) {
    let n = jsstr::size(s);
    let mut i: int = 0;
    let mut bad = false;
    while i < n {
        if jsstr::byte_at(s, i) < 2 {
            bad = true;
            break;
        }
        i += 1;
    }
    if !bad {
        out.push_str(s);
        return;
    }
    let mut from: int = 0;
    i = 0;
    while i < n {
        if jsstr::byte_at(s, i) < 2 {
            let part = jsstr::byte_slice(s, from, i);
            out.push_str(part.as_str());
            out.push_str("\u{fffd}");
            from = i + 1;
        }
        i += 1;
    }
    let rest = jsstr::byte_slice(s, from, n);
    out.push_str(rest.as_str());
}

fn push_int(out: &mut String, n: int) {
    let s = format!("{}", n);
    out.push_str(s.as_str());
}

impl Vm {
    pub fn setup_dom(&mut self) {
        // (a ShadowRealm has no page: the nodes are the first realm's)
        if self.cur_realm > 0 {
            return;
        }
        let g = self.global;
        let d = self.new_object();
        let a = self.intern("__dom");
        self.add_own(g, a, Val::Obj(d), P_HIDDEN);
        let getters = vec![
            "gParent", "gKids", "gFirst", "gLast", "gNext", "gPrev", "gParentEl", "gKind", "gId", "gDoc", "gData", "gLocal", "gQname", "gNs",
            "gPrefix", "gConnected", "gFirstEl", "gLastEl", "gNextEl", "gPrevEl", "gElCount", "gText", "gAttrs", "gLiveKids", "gTag", "gTold",
            "gVersion", "gCount", "gIndex",
        ];
        let mut i: int = 0;
        for name in getters {
            let f = self.method(d, name, NF_DOM, 0);
            self.objs[f as usize].pos = i as i32;
            i += 1;
        }
        let fns = vec![
            "make", "init", "insert", "remove", "move", "contains", "root", "attr", "setAttr", "delAttr", "attrName", "attrValue", "setData",
            "setDoc", "hooks", "after", "afterEl", "byId", "find", "build", "tell", "untell", "setHost", "setName", "tagBits", "content",
            "setContent", "clone", "nextId", "elements", "kidElements", "stats", "kid", "has", "pairs", "select", "attrValues",
        ];
        i = DF_MAKE;
        for name in fns {
            let f = self.method(d, name, NF_DOM, 2);
            self.objs[f as usize].pos = i as i32;
            i += 1;
        }
    }

    /// The slot of the node `v` is the object of, -1 when it is none.
    #[inline(always)]
    pub fn node_of(&self, v: &Val) -> int {
        if let Some(o) = v.as_obj() {
            let ob = &self.objs[o as usize];
            if ob.class == C_OBJECT && ob.pos >= NODE_POS { (ob.pos - NODE_POS) as int } else { -1 }
        } else {
            -1
        }
    }

    fn dom_new(&mut self, kind: int) -> int {
        self.alloc_count += 1;
        self.made += 1;
        let id = self.dom.slots.len() as int;
        let n = DomNode::new(kind as i32, id as i32);
        let s = if self.dom.free.is_empty() {
            self.dom.nodes.push(n);
            self.dom.nodes.len() as int - 1
        } else {
            let k = self.dom.free.pop().unwrap() as int;
            self.dom.nodes[k as usize] = n;
            k
        };
        self.dom.slots.push(s as i32);
        s
    }

    /// The tag of `q` (an atom) in namespace `ns` (an atom, -1 for none).
    fn dom_tag(&mut self, q: int, ns: int) -> int {
        let key = format!("{} {}", ns, q);
        let have = *self.dom.tag_of.get(key.as_str()).unwrap_or(&-1);
        if have >= 0 {
            return have;
        }
        let name = self.atom_str(q);
        let at = jsstr::byte_index_of(name.as_str(), ":", 0);
        let mut l = q;
        let mut p: int = -1;
        if at > 0 {
            let n = jsstr::size(name.as_str());
            let local = jsstr::byte_slice(name.as_str(), at + 1, n);
            let pre = jsstr::byte_slice(name.as_str(), 0, at);
            l = self.intern(local.as_str());
            p = self.intern(pre.as_str());
        }
        let up = if ns == self.dom.html {
            let u = jsstr::to_upper(name.as_str());
            self.intern(u.as_str())
        } else {
            q
        };
        let t = self.dom.tags.len() as int;
        self.dom.tags.push(DomTag { q: q, l: l, p: p, up: up, ns: ns, bits: 0 });
        self.dom.tag_of.insert(key, t);
        t
    }

    /// A property key's atom for the string `v`.
    fn dom_atom(&mut self, v: &Val) -> int {
        let (i, a) = self.to_key(v);
        if i >= 0 { self.index_atom(i) } else { a }
    }

    /// The object of node `s`, made when it has none; null for -1.
    pub fn node_val(&mut self, s: int) -> Val {
        if s < 0 {
            return Val::Null();
        }
        let o = self.dom.nodes[s as usize].obj as int;
        if o >= 0 {
            return Val::Obj(o);
        }
        self.dom_wrap(s)
    }

    #[inline(never)]
    fn dom_wrap(&mut self, s: int) -> Val {
        if self.dom.maker < 0 || self.throwing {
            return Val::Null();
        }
        let was = self.dom.wrap;
        self.dom.wrap = s;
        let kind = self.dom.nodes[s as usize].kind as double;
        let t = self.dom.nodes[s as usize].tag as int;
        let mut q = Val::Undef();
        let mut ns = Val::Null();
        if t >= 0 {
            let qa = self.dom.tags[t as usize].q;
            q = self.atom_val(qa);
            let na = self.dom.tags[t as usize].ns;
            if na >= 0 {
                ns = self.atom_val(na);
            }
        }
        let f = Val::Obj(self.dom.maker);
        let r = self.call_fixed(f, Val::Undef(), 3, Val::Num(kind), q, ns);
        self.dom.wrap = was;
        if self.throwing {
            return Val::Undef();
        }
        let o = self.dom.nodes[s as usize].obj as int;
        if o >= 0 { Val::Obj(o) } else { r }
    }

    fn dom_bind(&mut self, s: int, o: int) {
        self.inc_o(o);
        self.objs[o as usize].pos = s as i32 + NODE_POS;
        self.dom.nodes[s as usize].obj = o as i32;
    }

    /// The node before or after `s` among its parent's that is an element.
    fn dom_side_el(&self, s: int, back: bool) -> int {
        let mut k = s;
        while k >= 0 {
            let n = &self.dom.nodes[k as usize];
            if n.kind == 1 {
                return k;
            }
            k = if back { n.prev as int } else { n.next as int };
        }
        -1
    }

    /// The node after `s` in tree order under `root`, -1 past the last.
    fn dom_after(&self, s: int, root: int) -> int {
        let f = self.dom.nodes[s as usize].first as int;
        if f >= 0 {
            return f;
        }
        self.dom_past(s, root)
    }

    /// The node after all of `s` in tree order under `root`.
    fn dom_past(&self, s: int, root: int) -> int {
        let mut k = s;
        while k >= 0 && k != root {
            let n = self.dom.nodes[k as usize].next as int;
            if n >= 0 {
                return n;
            }
            k = self.dom.nodes[k as usize].up as int;
        }
        -1
    }

    fn dom_connected(&self, s: int) -> bool {
        let mut k = s;
        loop {
            let n = &self.dom.nodes[k as usize];
            if n.up >= 0 {
                k = n.up as int;
            } else if n.kind == 9 {
                return true;
            } else if n.kind == 11 && n.host >= 0 {
                k = n.host as int;
            } else {
                return false;
            }
        }
    }

    fn dom_top(&self, s: int) -> int {
        let mut k = s;
        while self.dom.nodes[k as usize].up >= 0 {
            k = self.dom.nodes[k as usize].up as int;
        }
        k
    }

    fn dom_index(&self, s: int) -> int {
        // both ways at once: the nearer end is soon there
        let up = self.dom.nodes[s as usize].up as int;
        if up < 0 {
            return -1;
        }
        let mut i: int = 0;
        let mut k = self.dom.nodes[s as usize].prev as int;
        let mut j = self.dom.nodes[s as usize].next as int;
        while k >= 0 {
            if j < 0 {
                return self.dom.nodes[up as usize].n as int - 1 - i;
            }
            i += 1;
            k = self.dom.nodes[k as usize].prev as int;
            j = self.dom.nodes[j as usize].next as int;
        }
        i
    }

    /// node `s`'s childNodes array, made and then kept in step (insert,
    /// remove).
    fn dom_kids(&mut self, s: int) -> Val {
        let have = self.dom.nodes[s as usize].kids as int;
        if have >= 0 {
            return Val::Obj(have);
        }
        let a = self.new_array(Vec::new());
        let nr = self.temp_roots.len();
        self.temp_roots.push(Val::Obj(a));
        if self.dom.item >= 0 {
            let at = self.intern("item");
            let f = Val::Obj(self.dom.item);
            self.add_own(a, at, f, 0);
        }
        let mut k = self.dom.nodes[s as usize].first as int;
        while k >= 0 {
            let v = self.node_val(k);
            if self.throwing {
                break;
            }
            self.push_elem(a, v);
            k = self.dom.nodes[k as usize].next as int;
        }
        self.temp_roots.truncate(nr);
        self.inc_o(a);
        self.dom.nodes[s as usize].kids = a as i32;
        Val::Obj(a)
    }

    /// The text of `s`: of a parent its texts joined, else its own.
    fn dom_text(&self, s: int) -> String {
        let mut out = String::new();
        let mut k = self.dom.nodes[s as usize].first as int;
        while k >= 0 {
            let kind = self.dom.nodes[k as usize].kind;
            if kind == 3 || kind == 4 {
                let h = str_of(&self.dom.nodes[k as usize].data);
                out.push_str(self.sref(h));
            }
            k = self.dom_after(k, s);
        }
        out
    }

    fn atom_or_null(&mut self, a: int) -> Val {
        if a < 0 { Val::Null() } else { self.atom_val(a) }
    }

    /// A getter's answer when it needs no call (rvm.rs asks here first):
    /// undefined for one that does.
    #[inline(always)]
    pub fn dom_quick(&self, op: int, s: int) -> Val {
        let n = &self.dom.nodes[s as usize];
        let k = if op == DG_PARENT {
            n.up as int
        } else if op == DG_FIRST {
            n.first as int
        } else if op == DG_NEXT {
            n.next as int
        } else if op == DG_KIND {
            return Val::NumC(n.kind as double);
        } else if op == DG_ID {
            return Val::NumC(n.id as double);
        } else if op == DG_DATA {
            return n.data;
        } else if op == DG_KIDS || op == DG_LIVE_KIDS {
            if n.kids >= 0 {
                return Val::Obj(n.kids as int);
            }
            if op == DG_KIDS && n.first < 0 && self.dom.none >= 0 {
                return Val::Obj(self.dom.none);
            }
            return Val::Undef();
        } else if op == DG_LAST {
            n.last as int
        } else if op == DG_PREV {
            n.prev as int
        } else if op == DG_DOC {
            n.doc as int
        } else if op == DG_TOLD {
            return Val::NumC(n.told as double);
        } else if op == DG_VERSION {
            return Val::NumC(n.ver as double);
        } else if op == DG_COUNT {
            return Val::NumC(n.n as double);
        } else if op == DG_ATTRS {
            return Val::NumC(n.an.len() as double);
        } else {
            return Val::Undef();
        };
        if k < 0 {
            return Val::Null();
        }
        let o = self.dom.nodes[k as usize].obj as int;
        if o >= 0 { Val::Obj(o) } else { Val::Undef() }
    }

    fn dom_get(&mut self, op: int, s: int) -> Val {
        let q = self.dom_quick(op, s);
        if !q.is_undef() {
            return q;
        }
        if op == DG_KIDS || op == DG_LIVE_KIDS {
            return self.dom_kids(s);
        }
        if op == DG_TEXT {
            let t = self.dom_text(s);
            return self.string_val(t);
        }
        if op == DG_CONNECTED {
            return Val::Bool(self.dom_connected(s));
        }
        if op == DG_INDEX {
            return Val::NumC(self.dom_index(s) as double);
        }
        if op == DG_EL_COUNT {
            let mut c: int = 0;
            let mut k = self.dom.nodes[s as usize].first as int;
            while k >= 0 {
                if self.dom.nodes[k as usize].kind == 1 {
                    c += 1;
                }
                k = self.dom.nodes[k as usize].next as int;
            }
            return Val::NumC(c as double);
        }
        if op >= DG_LOCAL && op <= DG_PREFIX || op == DG_TAG {
            let t = self.dom.nodes[s as usize].tag as int;
            if t < 0 {
                return Val::Undef();
            }
            let tg = &self.dom.tags[t as usize];
            let a = if op == DG_LOCAL {
                tg.l
            } else if op == DG_QNAME {
                tg.q
            } else if op == DG_NS {
                tg.ns
            } else if op == DG_PREFIX {
                tg.p
            } else {
                tg.up
            };
            return self.atom_or_null(a);
        }
        let n = &self.dom.nodes[s as usize];
        let (up, first, last, prev, next, doc) = (n.up as int, n.first as int, n.last as int, n.prev as int, n.next as int, n.doc as int);
        let k = if op == DG_PARENT {
            up
        } else if op == DG_PARENT_EL {
            if up >= 0 && self.dom.nodes[up as usize].kind == 1 { up } else { -1 }
        } else if op == DG_FIRST {
            first
        } else if op == DG_LAST {
            last
        } else if op == DG_NEXT {
            next
        } else if op == DG_PREV {
            prev
        } else if op == DG_DOC {
            doc
        } else if op == DG_FIRST_EL {
            self.dom_side_el(first, false)
        } else if op == DG_LAST_EL {
            self.dom_side_el(last, true)
        } else if op == DG_NEXT_EL {
            self.dom_side_el(next, false)
        } else if op == DG_PREV_EL {
            self.dom_side_el(prev, true)
        } else {
            return Val::Undef();
        };
        self.node_val(k)
    }

    /// `c` (which has no parent) put into `p` before `at`, -1 for the end.
    fn dom_link(&mut self, p: int, c: int, at: int) {
        let prev = if at >= 0 { self.dom.nodes[at as usize].prev as int } else { self.dom.nodes[p as usize].last as int };
        {
            let n = &mut self.dom.nodes[c as usize];
            n.up = p as i32;
            n.prev = prev as i32;
            n.next = at as i32;
        }
        if prev >= 0 {
            self.dom.nodes[prev as usize].next = c as i32;
        } else {
            self.dom.nodes[p as usize].first = c as i32;
        }
        if at >= 0 {
            self.dom.nodes[at as usize].prev = c as i32;
        } else {
            self.dom.nodes[p as usize].last = c as i32;
        }
        self.dom.nodes[p as usize].n += 1;
        self.dom.nodes[p as usize].ver += 1;
        let kids = self.dom.nodes[p as usize].kids as int;
        if kids >= 0 {
            let v = self.node_val(c);
            if at < 0 {
                self.push_elem(kids, v);
            } else {
                let i = self.dom_kid_at(kids, self.dom.nodes[at as usize].obj as int);
                self.insert_elem(kids, i, v);
            }
        }
    }

    /// The place of object `o` in the childNodes array `kids`.
    fn dom_kid_at(&self, kids: int, o: int) -> int {
        let e = self.objs[kids as usize].elems as usize;
        let n = self.evecs[e].v.len();
        // (from the end: a script that empties a list takes its last)
        if n > 0 && obj_of(&self.evecs[e].v[n - 1]) == o {
            return n as int - 1;
        }
        let mut i: usize = 0;
        while i < n {
            if obj_of(&self.evecs[e].v[i]) == o {
                return i as int;
            }
            i += 1;
        }
        -1
    }

    /// `c` out of its parent's children.
    fn dom_unlink(&mut self, c: int) {
        let (p, prev, next) = {
            let n = &self.dom.nodes[c as usize];
            (n.up as int, n.prev as int, n.next as int)
        };
        if p < 0 {
            return;
        }
        if prev >= 0 {
            self.dom.nodes[prev as usize].next = next as i32;
        } else {
            self.dom.nodes[p as usize].first = next as i32;
        }
        if next >= 0 {
            self.dom.nodes[next as usize].prev = prev as i32;
        } else {
            self.dom.nodes[p as usize].last = prev as i32;
        }
        {
            let n = &mut self.dom.nodes[c as usize];
            n.up = -1;
            n.prev = -1;
            n.next = -1;
        }
        self.dom.nodes[p as usize].n -= 1;
        self.dom.nodes[p as usize].ver += 1;
        let kids = self.dom.nodes[p as usize].kids as int;
        if kids >= 0 {
            let i = self.dom_kid_at(kids, self.dom.nodes[c as usize].obj as int);
            if i >= 0 {
                self.remove_elem(kids, i);
            }
        }
    }

    fn dom_attr_at(&self, s: int, a: int) -> int {
        let n = &self.dom.nodes[s as usize];
        let c = n.an.len();
        let mut i: usize = 0;
        while i < c {
            if n.an[i] as int == a {
                return i as int;
            }
            i += 1;
        }
        -1
    }

    fn dom_add_attr(&mut self, s: int, a: int, v: Val) {
        self.inc(&v);
        self.dom.nodes[s as usize].an.push(a as i32);
        self.dom.nodes[s as usize].av.push(v);
    }

    fn dom_set_data(&mut self, s: int, v: Val) {
        self.inc(&v);
        let old = self.dom.nodes[s as usize].data;
        self.dom.nodes[s as usize].data = v;
        self.dec(&old);
    }

    /// Every node of `s`'s tree (with a template's content) in `doc`.
    fn dom_set_doc(&mut self, s: int, doc: int) {
        let mut k = s;
        while k >= 0 {
            self.dom.nodes[k as usize].doc = doc as i32;
            k = self.dom_after(k, s);
        }
    }

    /// The nodes of a parser's text (fields of U+0001: t a text, c a
    /// comment, d the doctype, h / s an HTML / SVG element with its name and
    /// attributes, its children up to "/", e / o one with no children) put
    /// into `into`; the elements whose objects are to be made now in `list`.
    fn dom_build(&mut self, f: &str, doc: int, into: int, list: &mut Vec<int>) {
        let n = jsstr::size(f);
        let mut i: int = 0;
        let mut open: Vec<int> = Vec::new();
        let mut cur = into;
        let tpl = self.intern("template");
        let (html, svg) = (self.dom.html, self.dom.svg);
        while i < n {
            let c = jsstr::byte_at(f, i);
            i += 2;
            if c == 47 {
                if !open.is_empty() {
                    open.pop();
                }
                cur = if open.is_empty() { into } else { open[open.len() - 1] };
                continue;
            }
            if c == 100 {
                let s = self.dom_new(10);
                self.dom.nodes[s as usize].doc = doc as i32;
                self.dom_link(cur, s, -1);
                continue;
            }
            // the field that follows
            let mut e = i;
            while e < n && jsstr::byte_at(f, e) != 1 {
                e += 1;
            }
            let word = jsstr::byte_slice(f, i, e);
            i = e + 1;
            if c == 116 || c == 99 {
                let s = self.dom_new(if c == 116 { 3 } else { 8 });
                self.dom.nodes[s as usize].doc = doc as i32;
                let v = self.string_val(word);
                self.dom_set_data(s, v);
                self.dom_link(cur, s, -1);
                continue;
            }
            let is_html = c == 104 || c == 101;
            let q = self.intern(word.as_str());
            let t = self.dom_tag(q, if is_html { html } else { svg });
            let s = self.dom_new(1);
            self.dom.nodes[s as usize].doc = doc as i32;
            self.dom.nodes[s as usize].tag = t as i32;
            loop {
                e = i;
                while e < n && jsstr::byte_at(f, e) != 1 {
                    e += 1;
                }
                if e == i {
                    i = e + 1;
                    break;
                }
                let name = jsstr::byte_slice(f, i, e);
                i = e + 1;
                e = i;
                while e < n && jsstr::byte_at(f, e) != 1 {
                    e += 1;
                }
                let value = jsstr::byte_slice(f, i, e);
                i = e + 1;
                let a = self.intern(name.as_str());
                let v = self.string_val(value);
                self.dom_add_attr(s, a, v);
            }
            self.dom_link(cur, s, -1);
            if (self.dom.tags[t as usize].bits & TB_EAGER) != 0 {
                list.push(s);
            }
            if c == 104 || c == 115 {
                cur = s;
                if is_html && q == tpl {
                    cur = self.dom_new(11);
                    self.dom.nodes[cur as usize].doc = doc as i32;
                    self.dom.nodes[s as usize].inner = cur as i32;
                }
                open.push(cur);
            }
        }
    }

    /// `s` and what is under it as the style engine reads them (DomStyle,
    /// style/src/dom_style.rs): e id ns name count (name value)… children /,
    /// R id manual children / a shadow root first, t id text. Each is of
    /// session `told` from now on. `list` gets the elements the DOM has more
    /// to tell of, and the shadow roots.
    fn dom_tell(&mut self, s: int, told: int, out: &mut String, list: &mut Vec<int>) {
        let sep = "\u{1}";
        let kind = self.dom.nodes[s as usize].kind;
        if kind == 3 {
            out.push_str("t");
            out.push_str(sep);
            push_int(out, self.dom.nodes[s as usize].id as int);
            out.push_str(sep);
            let h = str_of(&self.dom.nodes[s as usize].data);
            push_clean(out, self.sref(h));
            return;
        }
        // open ends: the slot whose "/" comes after its children
        let mut k = s;
        loop {
            let kind = self.dom.nodes[k as usize].kind;
            let mut into: int = -1;
            if kind == 1 {
                self.dom_tell_el(k, told, out, list);
                let sr = self.dom.nodes[k as usize].shadow as int;
                if sr >= 0 {
                    self.dom.nodes[sr as usize].told = told as i32;
                    list.push(sr);
                    out.push_str(sep);
                    out.push_str("R");
                    out.push_str(sep);
                    push_int(out, self.dom.nodes[sr as usize].id as int);
                    out.push_str(sep);
                    if self.dom.nodes[sr as usize].manual {
                        out.push_str("m");
                    }
                    let mut c = self.dom.nodes[sr as usize].first as int;
                    while c >= 0 {
                        let ck = self.dom.nodes[c as usize].kind;
                        if ck == 1 || ck == 3 {
                            out.push_str(sep);
                            self.dom_tell(c, told, out, list);
                        }
                        c = self.dom.nodes[c as usize].next as int;
                    }
                    out.push_str(sep);
                    out.push_str("/");
                }
                into = self.dom_told_kid(self.dom.nodes[k as usize].first as int);
            } else {
                out.push_str("t");
                out.push_str(sep);
                push_int(out, self.dom.nodes[k as usize].id as int);
                out.push_str(sep);
                let h = str_of(&self.dom.nodes[k as usize].data);
                push_clean(out, self.sref(h));
            }
            if into >= 0 {
                out.push_str(sep);
                k = into;
                continue;
            }
            // on to the next, closing what ends here
            if kind == 1 {
                out.push_str(sep);
                out.push_str("/");
            }
            let mut done = false;
            loop {
                if k == s {
                    done = true;
                    break;
                }
                let nx = self.dom_told_kid(self.dom.nodes[k as usize].next as int);
                if nx >= 0 {
                    out.push_str(sep);
                    k = nx;
                    break;
                }
                k = self.dom.nodes[k as usize].up as int;
                out.push_str(sep);
                out.push_str("/");
            }
            if done {
                break;
            }
        }
    }

    /// `k` or the first after it that is told: an element or a text.
    fn dom_told_kid(&self, k: int) -> int {
        let mut c = k;
        while c >= 0 {
            let kind = self.dom.nodes[c as usize].kind;
            if kind == 1 || kind == 3 {
                return c;
            }
            c = self.dom.nodes[c as usize].next as int;
        }
        -1
    }

    fn dom_tell_el(&mut self, k: int, told: int, out: &mut String, list: &mut Vec<int>) {
        let sep = "\u{1}";
        self.dom.nodes[k as usize].told = told as i32;
        let t = self.dom.nodes[k as usize].tag as usize;
        let (ns, l, bits) = (self.dom.tags[t].ns, self.dom.tags[t].l, self.dom.tags[t].bits);
        out.push_str("e");
        out.push_str(sep);
        push_int(out, self.dom.nodes[k as usize].id as int);
        out.push_str(sep);
        if ns != self.dom.html {
            out.push_str(if ns == self.dom.svg { "s" } else { "x" });
        }
        out.push_str(sep);
        push_clean(out, self.atom_names[l as usize].as_str());
        out.push_str(sep);
        let n = self.dom.nodes[k as usize].an.len();
        push_int(out, n as int);
        let mut late = (bits & TB_LATE) != 0;
        let mut i: usize = 0;
        while i < n {
            let a = self.dom.nodes[k as usize].an[i] as int;
            if a == self.dom.a_style || (a == self.dom.a_disabled && ns == self.dom.html) {
                late = true;
            }
            out.push_str(sep);
            push_clean(out, self.atom_names[a as usize].as_str());
            out.push_str(sep);
            let h = str_of(&self.dom.nodes[k as usize].av[i]);
            push_clean(out, self.sref(h));
            i += 1;
        }
        let o = self.dom.nodes[k as usize].obj as int;
        if !late && o >= 0 {
            let m = self.dom.odd.len();
            i = 0;
            while i < m && !late {
                let sl = self.find(o, self.dom.odd[i]);
                if sl >= 0 {
                    let v = self.objs[o as usize].get_slot(sl as usize);
                    late = self.truthy_v(&v);
                }
                i += 1;
            }
        }
        if late {
            list.push(k);
        }
    }

    /// A copy of `s` with everything under it; -1 when an element in it is
    /// one the DOM copies itself (TB_OWN_CLONE).
    fn dom_clone(&mut self, s: int) -> int {
        let mut k = s;
        while k >= 0 {
            let n = &self.dom.nodes[k as usize];
            if n.kind == 1 && (self.dom.tags[n.tag as usize].bits & TB_OWN_CLONE) != 0 {
                return -1;
            }
            if n.kind != 1 && n.kind != 3 && n.kind != 8 && n.kind != 11 {
                return -1;
            }
            k = self.dom_after(k, s);
        }
        let top = self.dom_copy_one(s);
        // walked side by side: `to` is the copy of `k`
        let mut to = top;
        k = s;
        loop {
            let f = self.dom.nodes[k as usize].first as int;
            if f >= 0 {
                let c = self.dom_copy_one(f);
                self.dom_link(to, c, -1);
                k = f;
                to = c;
                continue;
            }
            let mut done = false;
            loop {
                if k == s {
                    done = true;
                    break;
                }
                let nx = self.dom.nodes[k as usize].next as int;
                let up = self.dom.nodes[to as usize].up as int;
                if nx >= 0 {
                    let c = self.dom_copy_one(nx);
                    self.dom_link(up, c, -1);
                    k = nx;
                    to = c;
                    break;
                }
                k = self.dom.nodes[k as usize].up as int;
                to = up;
            }
            if done {
                break;
            }
        }
        top
    }

    fn dom_copy_one(&mut self, s: int) -> int {
        let kind = self.dom.nodes[s as usize].kind as int;
        let c = self.dom_new(kind);
        self.dom.nodes[c as usize].doc = self.dom.nodes[s as usize].doc;
        self.dom.nodes[c as usize].tag = self.dom.nodes[s as usize].tag;
        if kind != 1 {
            let v = self.dom.nodes[s as usize].data;
            self.dom_set_data(c, v);
            return c;
        }
        let n = self.dom.nodes[s as usize].an.len();
        let mut i: usize = 0;
        while i < n {
            let a = self.dom.nodes[s as usize].an[i] as int;
            let v = self.dom.nodes[s as usize].av[i];
            self.dom_add_attr(c, a, v);
            i += 1;
        }
        c
    }

    /// The elements under `s` that have one of `f`'s [tag, id, class,
    /// attribute, tag, …] (null: any): what the subjects of selectors have
    /// before they are matched.
    fn dom_select(&mut self, s: int, f: &Val) -> Vec<int> {
        let mut list: Vec<int> = Vec::new();
        let fo = obj_of(f);
        if fo < 0 {
            return list;
        }
        let e = self.objs[fo as usize].elems as usize;
        let n = self.evecs[e].v.len() / 4;
        // tags and attributes as atoms, ids and classes as text
        let mut tags: Vec<int> = Vec::new();
        let mut attrs: Vec<int> = Vec::new();
        let mut ids: Vec<Val> = Vec::new();
        let mut classes: Vec<Val> = Vec::new();
        let mut i: usize = 0;
        while i < n {
            let t = self.evecs[e].v[i * 4];
            let a = self.evecs[e].v[i * 4 + 3];
            tags.push(if t.as_str().is_some() { self.dom_atom(&t) } else { -1 });
            attrs.push(if a.as_str().is_some() { self.dom_atom(&a) } else { -1 });
            ids.push(self.evecs[e].v[i * 4 + 1]);
            classes.push(self.evecs[e].v[i * 4 + 2]);
            i += 1;
        }
        let ca = self.intern("class");
        let ia = self.dom.a_id;
        let html = self.dom.html;
        let mut k = self.dom_after(s, s);
        while k >= 0 {
            if self.dom.nodes[k as usize].kind == 1 {
                let t = self.dom.nodes[k as usize].tag as usize;
                let (l, ns) = (self.dom.tags[t].l, self.dom.tags[t].ns);
                i = 0;
                while i < n {
                    let mut ok = tags[i] < 0 || tags[i] == l;
                    if !ok && ns != html {
                        let low = jsstr::to_lower(self.atom_names[l as usize].as_str());
                        ok = low == self.atom_names[tags[i] as usize];
                    }
                    if ok && ids[i].as_str().is_some() {
                        let at = self.dom_attr_at(k, ia);
                        ok = false;
                        if at >= 0 {
                            let v = self.dom.nodes[k as usize].av[at as usize];
                            ok = self.strict_equals(&v, &ids[i]);
                        }
                    }
                    if ok && classes[i].as_str().is_some() {
                        let at = self.dom_attr_at(k, ca);
                        ok = false;
                        if at >= 0 {
                            let h = str_of(&self.dom.nodes[k as usize].av[at as usize]);
                            let c = str_of(&classes[i]);
                            ok = jsstr::index_of(self.sref(h), self.sref(c), 0) >= 0;
                        }
                    }
                    if ok && attrs[i] >= 0 && ns == html {
                        ok = self.dom_attr_at(k, attrs[i]) >= 0;
                    }
                    if ok {
                        list.push(k);
                        break;
                    }
                    i += 1;
                }
            }
            k = self.dom_after(k, s);
        }
        list
    }

    /// the values attribute a has on s and the elements under it, each once
    fn dom_attr_values(&mut self, s: int, a: int) -> Val {
        let mut seen: HashMap<String, bool> = HashMap::new();
        let mut vs: Vec<Val> = Vec::new();
        let mut k = s;
        while k >= 0 {
            if self.dom.nodes[k as usize].kind == 1 {
                let at = self.dom_attr_at(k, a);
                if at >= 0 {
                    let v = self.dom.nodes[k as usize].av[at as usize];
                    if v.as_str().is_some() {
                        let h = str_of(&v);
                        if !seen.contains_key(self.sref(h)) {
                            let t = self.sref(h).to_string();
                            seen.insert(t, true);
                            vs.push(v);
                        }
                    }
                }
            }
            k = self.dom_after(k, s);
        }
        Val::Obj(self.new_array(vs))
    }

    fn dom_list(&mut self, l: &Vec<int>) -> Val {
        let mut vs: Vec<Val> = Vec::new();
        for s in l.iter() {
            let v = self.node_val(*s);
            if self.throwing {
                return Val::Undef();
            }
            vs.push(v);
        }
        Val::Obj(self.new_array(vs))
    }

    /// `__dom`'s function `op`.
    pub fn dom_call(&mut self, op: int, this: Val, args: &Vec<Val>) -> Val {
        if op < DF_MAKE {
            let s = self.node_of(&this);
            return if s < 0 { Val::Undef() } else { self.dom_get(op, s) };
        }
        let na = args.len();
        let a0 = if na > 0 { args[0] } else { Val::Undef() };
        let a1 = if na > 1 { args[1] } else { Val::Undef() };
        let a2 = if na > 2 { args[2] } else { Val::Undef() };
        if op == DF_MAKE {
            return self.dom_make(args);
        }
        if op == DF_INIT {
            return self.dom_init(args);
        }
        if op == DF_NEXT_ID {
            return Val::NumC(self.dom.slots.len() as double);
        }
        if op == DF_STATS {
            let mut objs: int = 0;
            let mut used: int = 0;
            for n in self.dom.nodes.iter() {
                if n.kind != 0 {
                    used += 1;
                    if n.obj >= 0 {
                        objs += 1;
                    }
                }
            }
            return Val::Obj(self.new_array(vec![Val::Num(used as double), Val::Num(objs as double), Val::Num(self.dom.nodes.len() as double)]));
        }
        if op == DF_BY_ID {
            let id = self.to_number(&a0) as int;
            if id < 0 || id >= self.dom.slots.len() as int {
                return Val::Undef();
            }
            let s = self.dom.slots[id as usize] as int;
            return if s < 0 { Val::Undef() } else { self.node_val(s) };
        }
        if op == DF_TAG_BITS {
            // (name, namespace, the bits it has too)
            let q = self.dom_atom(&a0);
            let ns = if a1.as_str().is_some() { self.dom_atom(&a1) } else { -1 };
            let t = self.dom_tag(q, ns) as usize;
            let b = self.to_number(&a2) as int;
            self.dom.tags[t].bits = self.dom.tags[t].bits | b;
            return Val::Undef();
        }
        if op == DF_BUILD {
            // (fields, document, parent): the eager elements
            let text = self.to_str(&a0);
            let d = self.node_of(&a1);
            let p = self.node_of(&a2);
            let mut list: Vec<int> = Vec::new();
            if p >= 0 {
                self.dom_build(text.as_str(), d, p, &mut list);
            }
            return self.dom_list(&list);
        }
        let s = self.node_of(&a0);
        if s < 0 {
            return if op == DF_CONTAINS || op == DF_HAS { Val::Bool(false) } else { Val::Undef() };
        }
        if op == DF_ATTR {
            let a = self.dom_atom(&a1);
            let i = self.dom_attr_at(s, a);
            return if i < 0 { Val::Null() } else { self.dom.nodes[s as usize].av[i as usize] };
        }
        if op == DF_HAS {
            let a = self.dom_atom(&a1);
            return Val::Bool(self.dom_attr_at(s, a) >= 0);
        }
        if op == DF_SET_ATTR {
            // (node, name, value): the value it had, null for none
            let a = self.dom_atom(&a1);
            let i = self.dom_attr_at(s, a);
            if i < 0 {
                self.dom_add_attr(s, a, a2);
                return Val::Null();
            }
            let old = self.dom.nodes[s as usize].av[i as usize];
            self.inc(&a2);
            self.dom.nodes[s as usize].av[i as usize] = a2;
            self.dec(&old);
            return old;
        }
        if op == DF_DEL_ATTR {
            let a = self.dom_atom(&a1);
            let i = self.dom_attr_at(s, a);
            if i < 0 {
                return Val::Null();
            }
            let old = self.dom.nodes[s as usize].av[i as usize];
            self.dom.nodes[s as usize].an.remove(i as usize);
            self.dom.nodes[s as usize].av.remove(i as usize);
            self.dec(&old);
            return old;
        }
        if op == DF_ATTR_NAME || op == DF_ATTR_VALUE {
            let i = self.to_number(&a1) as int;
            if i < 0 || i >= self.dom.nodes[s as usize].an.len() as int {
                return Val::Undef();
            }
            if op == DF_ATTR_VALUE {
                return self.dom.nodes[s as usize].av[i as usize];
            }
            let a = self.dom.nodes[s as usize].an[i as usize] as int;
            return self.atom_val(a);
        }
        if op == DF_ATTR_VALUES {
            let a = self.dom_atom(&a1);
            return self.dom_attr_values(s, a);
        }
        if op == DF_PAIRS {
            // its attributes: name, value, name, value…
            let mut vs: Vec<Val> = Vec::new();
            let n = self.dom.nodes[s as usize].an.len();
            let mut i: usize = 0;
            while i < n {
                let a = self.dom.nodes[s as usize].an[i] as int;
                let name = self.atom_val(a);
                vs.push(name);
                vs.push(self.dom.nodes[s as usize].av[i]);
                i += 1;
            }
            return Val::Obj(self.new_array(vs));
        }
        if op == DF_INSERT {
            let c = self.node_of(&a1);
            let at = self.node_of(&a2);
            if c >= 0 && self.dom.nodes[c as usize].up < 0 {
                self.dom_link(s, c, at);
            }
            return Val::Undef();
        }
        if op == DF_REMOVE {
            self.dom_unlink(s);
            return Val::Undef();
        }
        if op == DF_MOVE {
            // the children of one into another (before a node)
            let p = self.node_of(&a1);
            let at = self.node_of(&a2);
            let mut c = self.dom.nodes[s as usize].first as int;
            while c >= 0 && p >= 0 {
                let nx = self.dom.nodes[c as usize].next as int;
                self.dom_unlink(c);
                self.dom_link(p, c, at);
                c = nx;
            }
            return Val::Undef();
        }
        if op == DF_CONTAINS {
            let mut k = self.node_of(&a1);
            while k >= 0 && k != s {
                k = self.dom.nodes[k as usize].up as int;
            }
            return Val::Bool(k >= 0);
        }
        if op == DF_ROOT {
            let t = self.dom_top(s);
            return self.node_val(t);
        }
        if op == DF_SET_DATA {
            self.dom_set_data(s, a1);
            return Val::Undef();
        }
        if op == DF_SET_DOC {
            let d = self.node_of(&a1);
            self.dom_set_doc(s, d);
            return Val::Undef();
        }
        if op == DF_AFTER {
            let r = self.node_of(&a1);
            let k = self.dom_after(s, r);
            return self.node_val(k);
        }
        if op == DF_AFTER_EL {
            let r = self.node_of(&a1);
            let mut k = self.dom_after(s, r);
            while k >= 0 && self.dom.nodes[k as usize].kind != 1 {
                k = self.dom_past(k, r);
            }
            return self.node_val(k);
        }
        if op == DF_KID {
            let mut i = self.to_number(&a1) as int;
            let mut k = self.dom.nodes[s as usize].first as int;
            while k >= 0 && i > 0 {
                k = self.dom.nodes[k as usize].next as int;
                i -= 1;
            }
            return self.node_val(k);
        }
        if op == DF_FIND {
            // the first element under the node whose id is the text
            let h = a1.as_str().unwrap_or(-1);
            if h < 0 {
                return Val::Null();
            }
            let ida = self.dom.a_id;
            let mut k = self.dom_after(s, s);
            while k >= 0 {
                if self.dom.nodes[k as usize].kind == 1 {
                    let i = self.dom_attr_at(k, ida);
                    if i >= 0 {
                        let v = self.dom.nodes[k as usize].av[i as usize];
                        if self.strict_equals(&v, &a1) {
                            return self.node_val(k);
                        }
                    }
                }
                k = self.dom_after(k, s);
            }
            return Val::Null();
        }
        if op == DF_ELEMENTS || op == DF_HOOKS {
            // elements: those under the node in tree order, of a local
            // name when one is given. hooks: the node and those under it
            // whose tag has the bits; null when there are none
            let mut list: Vec<int> = Vec::new();
            let bits = if op == DF_HOOKS { self.to_number(&a1) as int } else { 0 };
            let name = if op == DF_ELEMENTS && a1.as_str().is_some() { self.dom_atom(&a1) } else { -1 };
            let mut k = if op == DF_HOOKS { s } else { self.dom_after(s, s) };
            while k >= 0 {
                let n = &self.dom.nodes[k as usize];
                if n.kind == 1 {
                    let t = &self.dom.tags[n.tag as usize];
                    if op == DF_HOOKS {
                        if (t.bits & bits) != 0 {
                            list.push(k);
                        }
                    } else if name < 0 || t.l == name {
                        list.push(k);
                    } else {
                    }
                }
                k = self.dom_after(k, s);
            }
            if op == DF_HOOKS && list.is_empty() {
                return Val::Null();
            }
            return self.dom_list(&list);
        }
        if op == DF_SELECT {
            let list = self.dom_select(s, &a1);
            return self.dom_list(&list);
        }
        if op == DF_KID_ELEMENTS {
            let mut list: Vec<int> = Vec::new();
            let mut k = self.dom.nodes[s as usize].first as int;
            while k >= 0 {
                if self.dom.nodes[k as usize].kind == 1 {
                    list.push(k);
                }
                k = self.dom.nodes[k as usize].next as int;
            }
            return self.dom_list(&list);
        }
        if op == DF_TELL {
            // (node, session, a list): the text, the list filled
            let told = self.to_number(&a1) as int;
            let mut out = String::new();
            let mut list: Vec<int> = Vec::new();
            self.dom_tell(s, told, &mut out, &mut list);
            let l = obj_of(&a2);
            if l >= 0 {
                for k in list.iter() {
                    let v = self.node_val(*k);
                    if self.throwing {
                        return Val::Undef();
                    }
                    self.push_elem(l, v);
                }
            }
            return self.string_val(out);
        }
        if op == DF_UNTELL {
            self.dom_untell(s);
            return Val::Undef();
        }
        if op == DF_SET_HOST {
            // (shadow root, host, its slots are assigned by script)
            let h = self.node_of(&a1);
            self.dom.nodes[s as usize].host = h as i32;
            self.dom.nodes[s as usize].manual = self.truthy_v(&a2);
            if h >= 0 {
                self.dom.nodes[h as usize].shadow = s as i32;
                self.dom.nodes[s as usize].told = self.dom.nodes[h as usize].told;
            }
            return Val::Undef();
        }
        if op == DF_SET_NAME {
            let q = self.dom_atom(&a1);
            let ns = if a2.as_str().is_some() { self.dom_atom(&a2) } else { -1 };
            let t = self.dom_tag(q, ns);
            self.dom.nodes[s as usize].tag = t as i32;
            return Val::Undef();
        }
        if op == DF_CONTENT {
            let k = self.dom.nodes[s as usize].inner as int;
            return self.node_val(k);
        }
        if op == DF_SET_CONTENT {
            let k = self.node_of(&a1);
            self.dom.nodes[s as usize].inner = k as i32;
            return Val::Undef();
        }
        if op == DF_CLONE {
            // (node, with what is under it): null when it is the DOM's
            let k = self.dom_clone(s);
            return self.node_val(k);
        }
        Val::Undef()
    }

    fn dom_untell(&mut self, s: int) {
        let mut k = s;
        while k >= 0 {
            self.dom.nodes[k as usize].told = 0;
            let sr = self.dom.nodes[k as usize].shadow as int;
            if sr >= 0 {
                self.dom_untell(sr);
            }
            k = self.dom_after(k, s);
        }
    }

    /// make(object, nodeType, document, name or characters, namespace): the
    /// object is a node from now on: the one that waits for its object
    /// (dom_wrap), else a new one.
    fn dom_make(&mut self, args: &Vec<Val>) -> Val {
        if args.len() < 5 {
            return Val::Undef();
        }
        let o = obj_of(&args[0]);
        if o < 0 || self.objs[o as usize].class != C_OBJECT || self.objs[o as usize].pos >= NODE_POS {
            return Val::Undef();
        }
        let kind = self.to_number(&args[1]) as int;
        let w = self.dom.wrap;
        if w >= 0 && self.dom.nodes[w as usize].kind as int == kind {
            self.dom.wrap = -1;
            self.dom_bind(w, o);
            return Val::Undef();
        }
        let s = self.dom_new(kind);
        let d = self.node_of(&args[2]);
        self.dom.nodes[s as usize].doc = d as i32;
        if kind == 1 {
            let q = self.dom_atom(&args[3]);
            let ns = if args[4].as_str().is_some() { self.dom_atom(&args[4]) } else { -1 };
            let t = self.dom_tag(q, ns);
            self.dom.nodes[s as usize].tag = t as i32;
        } else if args[3].as_str().is_some() {
            self.dom_set_data(s, args[3]);
        } else {
        }
        self.dom_bind(s, o);
        Val::Undef()
    }

    /// init(maker, item, HTML's namespace, SVG's, odd names)
    fn dom_init(&mut self, args: &Vec<Val>) -> Val {
        if args.len() < 5 {
            return Val::Undef();
        }
        self.dom.maker = obj_of(&args[0]);
        self.dom.item = obj_of(&args[1]);
        self.dom.html = self.dom_atom(&args[2]);
        self.dom.svg = self.dom_atom(&args[3]);
        self.dom.a_style = self.intern("style");
        self.dom.a_disabled = self.intern("disabled");
        self.dom.a_id = self.intern("id");
        let none = self.new_array(Vec::new());
        let at = self.intern("item");
        self.add_own(none, at, args[1], 0);
        self.objs[none as usize].extensible = false;
        self.dom.none = none;
        let (m, it) = (self.dom.maker, self.dom.item);
        self.roots.push(m);
        self.roots.push(it);
        self.roots.push(none);
        // (an `__id` is never 0)
        if self.dom.slots.is_empty() {
            self.dom.slots.push(-1);
        }
        self.dom.odd = Vec::new();
        let l = obj_of(&args[4]);
        if l >= 0 {
            let n = self.evecs[self.objs[l as usize].elems as usize].v.len();
            let mut i: usize = 0;
            while i < n {
                let v = self.evecs[self.objs[l as usize].elems as usize].v[i];
                let a = self.dom_atom(&v);
                self.dom.odd.push(a);
                i += 1;
            }
        }
        Val::Undef()
    }

    // ---- collection

    /// A node's object is live: so is its whole tree (see above). `count`
    /// as trace's.
    #[inline(never)]
    pub fn trace_node(&mut self, s: int, count: bool, work: &mut Vec<int>) {
        if self.dom.nodes[s as usize].mark {
            return;
        }
        let mut trees: Vec<int> = vec![s];
        while !trees.is_empty() {
            let t = trees.pop().unwrap();
            if self.dom.nodes[t as usize].mark {
                continue;
            }
            let top = self.dom_top(t);
            let mut k = top;
            while k >= 0 {
                let (obj, kids, doc, inner, host, shadow, data) = {
                    let n = &self.dom.nodes[k as usize];
                    (n.obj as int, n.kids as int, n.doc as int, n.inner as int, n.host as int, n.shadow as int, n.data)
                };
                self.dom.nodes[k as usize].mark = true;
                self.trace_ref(obj, count, work);
                self.trace_ref(kids, count, work);
                for x in [doc, inner, host, shadow] {
                    if x >= 0 && !self.dom.nodes[x as usize].mark {
                        trees.push(x);
                    }
                }
                if count {
                    self.smark_count(data);
                    let na = self.dom.nodes[k as usize].av.len();
                    let mut i: usize = 0;
                    while i < na {
                        let v = self.dom.nodes[k as usize].av[i];
                        self.smark_count(v);
                        i += 1;
                    }
                }
                k = self.dom_after(k, top);
            }
        }
    }

    /// The marks off again; with `free`, the nodes without one are freed
    /// (the end of a collection).
    pub fn dom_sweep(&mut self, free: bool) {
        let n = self.dom.nodes.len();
        let mut i: usize = 0;
        while i < n {
            if self.dom.nodes[i].mark {
                self.dom.nodes[i].mark = false;
            } else if free && self.dom.nodes[i].kind != 0 {
                let id = self.dom.nodes[i].id as usize;
                self.dom.slots[id] = -1;
                self.dom.nodes[i] = DomNode::new(0, 0);
                self.dom.free.push(i as i32);
            } else {
            }
            i += 1;
        }
    }

    /// The references the table holds, counted (recount).
    pub fn dom_recount(&mut self, strings: bool) {
        let n = self.dom.nodes.len();
        let mut i: usize = 0;
        while i < n {
            if self.dom.nodes[i].kind != 0 {
                if strings {
                    let v = self.dom.nodes[i].data;
                    self.sinc(str_of(&v));
                    let na = self.dom.nodes[i].av.len();
                    let mut k: usize = 0;
                    while k < na {
                        let a = self.dom.nodes[i].av[k];
                        self.sinc(str_of(&a));
                        k += 1;
                    }
                } else {
                    let (o, k) = (self.dom.nodes[i].obj as int, self.dom.nodes[i].kids as int);
                    self.inc_o(o);
                    self.inc_o(k);
                }
            }
            i += 1;
        }
    }
}

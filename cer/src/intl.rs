// SPDX-License-Identifier: AGPL-3.0-or-later
//! The native half of Intl (ECMA-402); the rest is JavaScript in
//! `prelude.rs` and `cer/src/intl/*.js` (built into `intl_js.rs` by
//! `tools/gen-intl-js.cjs`). Three functions, which the prelude takes off the global
//! object before any script runs:
//!
//! - `__cerIntlTable(name)`: a table of `intl_data` as an array (of
//!   strings or numbers), for the number, date, plural and list formatting
//!   written in the prelude;
//! - `__cerIntlCollate(a, b, tag, flags)`: Intl.Collator's comparison and
//!   localeCompare's, here because a sort calls it n log n times;
//! - `__cerIntlSource()`: `intl_js::INTL` compiled, a function the prelude calls
//!   with its helpers the first time a script reaches for Intl.
//!
//! The collation is ComponentEngine's (engine/ComponentEngine.rgr,
//! D-COLLATE): three levels in the shape of UTS #10 — base letters, then
//! accents, then case — over the decomposed text, with the per-locale
//! tailorings of UnicodeTailor (Swedish å ä ö after z, Czech ch after h,
//! Spanish ñ after n, …) and, at full strength, code units as the last
//! word so that two different strings never compare equal.

use ranger::prelude::*;
use std::collections::HashMap;

use crate::value::*;
use crate::vm::*;

pub const NF_INTL_TABLE: int = 960;
pub const NF_INTL_COLLATE: int = 961;
pub const NF_INTL_SOURCE: int = 962;
pub const NF_TEMPORAL_SOURCE: int = 963;
/// __cerIntlData(n): intl_js's INTL_DATA_n, a locale table of Intl's script
pub const NF_INTL_DATA: int = 964;

/// flags of __cerIntlCollate
pub const CO_ACCENT: int = 1;
pub const CO_CASE: int = 2;
pub const CO_NUMERIC: int = 4;
pub const CO_IGNORE_PUNCT: int = 8;
pub const CO_UPPER_FIRST: int = 16;
/// Turkish and Azerbaijani casing: I is the capital of ı, İ of i
pub const CO_TURKISH: int = 32;

/// a primary weight is (100000 + code point) * 1000, or a punctuation rank
/// * 1000: the gaps are where a tailoring puts its letters
const LETTER_BASE: int = 100000;
const SCALE: int = 1000;

pub struct Intl {
    pub loaded: bool,
    pub punct: Vec<int>,
    pub expand: Vec<int>,
    pub marks: Vec<int>,
    pub bases: Vec<int>,
    pub tailor_locales: Vec<int>,
    pub tailor_entries: Vec<int>,
    /// where each code point's entry is in `bases` and `expand`
    pub base_at: HashMap<int, int>,
    pub expand_at: HashMap<int, int>,
    /// the tag the tailoring in use was selected for
    pub tag: String,
    /// the tailoring in use: where its entries start, and how many
    pub tailor_off: int,
    pub tailor_count: int,
    /// sort keys made for (key_tag, key_flags), by string: a sort compares
    /// each string many times
    pub key_index: HashMap<String, int>,
    pub key_store: Vec<Vec<int>>,
    pub key_tag: String,
    pub key_flags: int,
}

impl Intl {
    pub fn new() -> Intl {
        Intl {
            loaded: false,
            punct: Vec::new(),
            expand: Vec::new(),
            marks: Vec::new(),
            bases: Vec::new(),
            tailor_locales: Vec::new(),
            tailor_entries: Vec::new(),
            base_at: HashMap::new(),
            expand_at: HashMap::new(),
            tag: String::from("-"),
            tailor_off: 0,
            tailor_count: 0,
            key_index: HashMap::new(),
            key_store: Vec::new(),
            key_tag: String::from("-"),
            key_flags: -1,
        }
    }
}

fn numbers(s: &str) -> Vec<int> {
    let mut out: Vec<int> = Vec::new();
    let mut v: int = 0;
    let mut any = false;
    for b in s.bytes() {
        if b >= 48 && b <= 57 {
            v = v * 10 + ((b as int) - 48);
            any = true;
        } else {
            if any {
                out.push(v);
            }
            v = 0;
            any = false;
        }
    }
    if any {
        out.push(v);
    }
    out
}

fn load(t: &mut Intl) {
    if t.loaded {
        return;
    }
    t.loaded = true;
    t.punct = numbers(crate::intl_data::punct_runs().as_str());
    t.expand = numbers(crate::intl_data::expansions().as_str());
    t.marks = numbers(crate::intl_data::mark_ranks().as_str());
    t.bases = numbers(crate::intl_data::base_letters().as_str());
    t.tailor_locales = numbers(crate::intl_data::tailor_locales().as_str());
    t.tailor_entries = numbers(crate::intl_data::tailor_entries().as_str());
    let mut i: usize = 0;
    while i + 2 < t.bases.len() {
        t.base_at.insert(t.bases[i], i as int);
        i += 3 + (t.bases[i + 2] as usize);
    }
    let mut k: usize = 0;
    while k + 1 < t.expand.len() {
        t.expand_at.insert(t.expand[k], k as int);
        k += 2 + (t.expand[k + 1] as usize);
    }
}

/// Punctuation and symbols sort before digits and letters, in an order of
/// their own; -1 for anything else.
fn punct_rank(t: &Intl, cp: int) -> int {
    let mut lo: int = 0;
    let mut hi: int = (t.punct.len() as int) / 3 - 1;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let b = (mid * 3) as usize;
        if cp < t.punct[b] {
            hi = mid - 1;
        } else if cp > t.punct[b + 1] {
            lo = mid + 1;
        } else {
            return t.punct[b + 2] + (cp - t.punct[b]);
        }
    }
    -1
}

/// a combining mark's secondary rank, or -1
fn mark_rank(t: &Intl, cp: int) -> int {
    let mut lo: int = 0;
    let mut hi: int = (t.marks.len() as int) / 2 - 1;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let b = (mid * 2) as usize;
        if cp < t.marks[b] {
            hi = mid - 1;
        } else if cp > t.marks[b] {
            lo = mid + 1;
        } else {
            return t.marks[b + 1];
        }
    }
    -1
}

/// (secondary rank, base points…) of a letter filed under a simpler one
/// (ø under o), empty when there is none
fn base_for(t: &Intl, cp: int) -> Vec<int> {
    let mut out: Vec<int> = Vec::new();
    if let Some(at) = t.base_at.get(&cp) {
        let i = *at as usize;
        let cnt = t.bases[i + 2] as usize;
        out.push(t.bases[i + 1]);
        let mut k: usize = 0;
        while k < cnt {
            out.push(t.bases[i + 3 + k]);
            k += 1;
        }
    }
    out
}

/// the sequence a character compares as (ß as ss), empty for itself
fn expand_for(t: &Intl, cp: int) -> Vec<int> {
    let mut out: Vec<int> = Vec::new();
    if let Some(at) = t.expand_at.get(&cp) {
        let i = *at as usize;
        let cnt = t.expand[i + 1] as usize;
        let mut k: usize = 0;
        while k < cnt {
            out.push(t.expand[i + 2 + k]);
            k += 1;
        }
    }
    out
}

/// Selects the tailoring of a BCP 47 tag: the exact tag ("sr-latn"), else
/// its language ("sv-FI" → "sv"), else none.
fn select_locale(t: &mut Intl, tag: &str) {
    if t.tag.as_str() == tag {
        return;
    }
    t.tag = String::from(tag);
    t.tailor_off = 0;
    t.tailor_count = 0;
    if tag.is_empty() {
        return;
    }
    let want = crate::jsstr::to_lower(tag);
    let mut short = want.clone();
    let dash = crate::jsstr::index_of(want.as_str(), "-", 0);
    if dash > 0 {
        short = crate::jsstr::slice(want.as_str(), 0, dash);
    }
    let mut pass: int = 0;
    while pass < 2 {
        let probe = if pass == 0 { want.clone() } else { short.clone() };
        let mut cps: Vec<int> = Vec::new();
        for c in probe.chars() {
            cps.push(c as int);
        }
        let n = t.tailor_locales.len();
        let mut i: usize = 0;
        while i < n {
            let tlen = t.tailor_locales[i] as usize;
            let mut same = tlen == cps.len();
            let mut k: usize = 0;
            while same && k < tlen {
                if t.tailor_locales[i + 1 + k] != cps[k] {
                    same = false;
                }
                k += 1;
            }
            if same {
                t.tailor_off = t.tailor_locales[i + 1 + tlen];
                t.tailor_count = t.tailor_locales[i + 2 + tlen];
                return;
            }
            i += 3 + tlen;
        }
        pass += 1;
    }
}

/// The longest tailored element at `i` of the lowercased points, as
/// (weight, length); empty when none matches. Longest wins, so Hungarian
/// dzs beats dz.
fn tailor_match(t: &Intl, cps: &Vec<int>, i: usize) -> Vec<int> {
    let mut out: Vec<int> = Vec::new();
    if t.tailor_count == 0 {
        return out;
    }
    let n = cps.len();
    let mut best_len: usize = 0;
    let mut best_w: int = 0;
    let mut p = t.tailor_off as usize;
    let mut k: int = 0;
    while k < t.tailor_count {
        let anchor = t.tailor_entries[p];
        let off = t.tailor_entries[p + 1];
        let elen = t.tailor_entries[p + 2] as usize;
        if elen > best_len && i + elen <= n {
            let mut ok = true;
            let mut q: usize = 0;
            while ok && q < elen {
                if cps[i + q] != t.tailor_entries[p + 3 + q] {
                    ok = false;
                }
                q += 1;
            }
            if ok {
                best_len = elen;
                best_w = (LETTER_BASE + anchor) * SCALE + off;
            }
        }
        p += 3 + elen;
        k += 1;
    }
    if best_len > 0 {
        out.push(best_w);
        out.push(best_len as int);
    }
    out
}

fn lower_cp(cp: int) -> int {
    if cp >= 65 && cp <= 90 {
        return cp + 32;
    }
    if cp < 128 {
        return cp;
    }
    let mut s = String::new();
    crate::jsstr::push_cp(&mut s, cp);
    let low = crate::jsstr::to_lower(s.as_str());
    for c in low.chars() {
        return c as int;
    }
    cp
}

fn is_digit(cp: int) -> bool {
    cp >= 48 && cp <= 57
}

/// The three sort keys of a string, laid end to end as (primary count,
/// primaries…, secondary count, secondaries…, tertiary count, tertiaries…).
fn keys(t: &Intl, norm: &mut crate::normalize::Norm, s: &str, flags: int) -> Vec<int> {
    let mut prim: Vec<int> = Vec::new();
    let mut sec: Vec<int> = Vec::new();
    let mut ter: Vec<int> = Vec::new();
    let d = crate::normalize::normalize(norm, s, false);
    let mut cps: Vec<int> = Vec::new();
    let mut low: Vec<int> = Vec::new();
    let turkish = (flags & CO_TURKISH) != 0;
    for c in d.chars() {
        let cp = c as int;
        if turkish && cp == 0x307 && !cps.is_empty() && cps[cps.len() - 1] == 0x49 {
            // İ, decomposed: I and a dot above, the capital of i
            let last = low.len() - 1;
            low[last] = 0x69;
            continue;
        }
        cps.push(cp);
        low.push(if turkish && cp == 0x49 { 0x131 } else { lower_cp(cp) });
    }
    let upper_first = (flags & CO_UPPER_FIRST) != 0;
    let n = cps.len();
    let mut i: usize = 0;
    while i < n {
        let cp = cps[i];
        let lo = low[i];
        let upper: int = if (lo != cp) != upper_first { 1 } else { 0 };
        // a tailored element first: it may cover several points (Czech ch,
        // Swedish a + ring), and none of them reaches the steps below
        let tm = tailor_match(t, &low, i);
        if !tm.is_empty() {
            prim.push(tm[0]);
            let len = tm[1] as usize;
            let mut k: usize = 0;
            while k < len {
                ter.push(if k == 0 { upper } else { 0 });
                k += 1;
            }
            i += len;
            continue;
        }
        if (flags & CO_NUMERIC) != 0 && is_digit(cp) {
            // a run of digits by value: its length (leading zeros off)
            // in the gap after '0', then the digits
            let mut j = i;
            while j < n && cps[j] == 48 {
                j += 1;
            }
            let start = j;
            while j < n && is_digit(cps[j]) {
                j += 1;
            }
            if j == start && start > i {
                // all zeros: the number 0
                prim.push((LETTER_BASE + 48) * SCALE + 1);
                prim.push((LETTER_BASE + 48) * SCALE);
            } else {
                let mut end = start;
                while end < n && is_digit(cps[end]) {
                    end += 1;
                }
                prim.push((LETTER_BASE + 48) * SCALE + ((end - start) as int));
                let mut k = start;
                while k < end {
                    prim.push((LETTER_BASE + cps[k]) * SCALE);
                    k += 1;
                }
                j = end;
            }
            ter.push(0);
            i = j;
            continue;
        }
        let mr = mark_rank(t, cp);
        if mr >= 0 {
            sec.push(mr);
            i += 1;
            continue;
        }
        if lo == 0x131 {
            // dotless ı is a letter of its own, after every i
            prim.push((LETTER_BASE + 105) * SCALE + 900);
            ter.push(upper);
            i += 1;
            continue;
        }
        let mut points: Vec<int> = Vec::new();
        let mut base = base_for(t, cp);
        if base.is_empty() && lo != cp {
            base = base_for(t, lo);
        }
        if !base.is_empty() {
            sec.push(base[0]);
            let mut k: usize = 1;
            while k < base.len() {
                points.push(base[k]);
                k += 1;
            }
        } else {
            let ex = expand_for(t, cp);
            if !ex.is_empty() {
                points = ex;
            } else {
                points.push(lo);
            }
        }
        let mut k: usize = 0;
        while k < points.len() {
            let pr = punct_rank(t, points[k]);
            if pr >= 0 {
                if (flags & CO_IGNORE_PUNCT) == 0 {
                    prim.push(pr * SCALE);
                    ter.push(upper);
                }
            } else {
                prim.push((LETTER_BASE + points[k]) * SCALE);
                ter.push(upper);
            }
            k += 1;
        }
        i += 1;
    }
    let mut out: Vec<int> = Vec::new();
    out.push(prim.len() as int);
    out.extend(prim);
    out.push(sec.len() as int);
    out.extend(sec);
    out.push(ter.len() as int);
    out.extend(ter);
    out
}

/// one level of two keys, from where it starts in each
fn level_cmp(ka: &Vec<int>, ia: usize, kb: &Vec<int>, ib: usize) -> int {
    let na = ka[ia] as usize;
    let nb = kb[ib] as usize;
    let m = if na < nb { na } else { nb };
    let mut i: usize = 0;
    while i < m {
        let x = ka[ia + 1 + i];
        let y = kb[ib + 1 + i];
        if x < y {
            return -1;
        }
        if x > y {
            return 1;
        }
        i += 1;
    }
    if na < nb {
        return -1;
    }
    if na > nb {
        return 1;
    }
    0
}

fn without_punct(t: &Intl, s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if punct_rank(t, c as int) < 0 {
            out.push(c);
        }
    }
    out
}

fn cached_keys(t: &mut Intl, norm: &mut crate::normalize::Norm, s: &str, flags: int) -> Vec<int> {
    let at = match t.key_index.get(s) {
        Some(i) => *i,
        None => -1,
    };
    if at >= 0 {
        return t.key_store[at as usize].clone();
    }
    let k = keys(t, norm, s, flags);
    if s.as_bytes().len() <= 64 {
        if t.key_store.len() >= 4096 {
            t.key_index = HashMap::new();
            t.key_store = Vec::new();
        }
        t.key_index.insert(String::from(s), t.key_store.len() as int);
        t.key_store.push(k.clone());
    }
    k
}

pub fn collate(t: &mut Intl, norm: &mut crate::normalize::Norm, a: &str, b: &str, tag: &str, flags: int) -> int {
    if a == b {
        return 0;
    }
    load(t);
    select_locale(t, tag);
    if t.key_flags != flags || t.key_tag.as_str() != tag {
        t.key_index = HashMap::new();
        t.key_store = Vec::new();
        t.key_tag = String::from(tag);
        t.key_flags = flags;
    }
    let ka = cached_keys(t, norm, a, flags);
    let kb = cached_keys(t, norm, b, flags);
    let c = level_cmp(&ka, 0, &kb, 0);
    if c != 0 {
        return c;
    }
    let sa = 1 + (ka[0] as usize);
    let sb = 1 + (kb[0] as usize);
    if (flags & CO_ACCENT) != 0 {
        let c2 = level_cmp(&ka, sa, &kb, sb);
        if c2 != 0 {
            return c2;
        }
    }
    if (flags & CO_CASE) != 0 {
        let ta = sa + 1 + (ka[sa] as usize);
        let tb = sb + 1 + (kb[sb] as usize);
        let c3 = level_cmp(&ka, ta, &kb, tb);
        if c3 != 0 {
            return c3;
        }
    }
    // equal at every level asked for: a cut-short comparison answers
    // equal, which is what sensitivity 'base' is for; a full one falls
    // back to code units, since a sort needs a strict total order
    if (flags & CO_ACCENT) == 0 || (flags & CO_CASE) == 0 {
        return 0;
    }
    // ignoring punctuation, the code units of what is left
    let r = if (flags & CO_IGNORE_PUNCT) != 0 {
        let x = without_punct(t, a);
        let y = without_punct(t, b);
        crate::jsstr::compare(x.as_str(), y.as_str())
    } else {
        crate::jsstr::compare(a, b)
    };
    if r < 0 {
        return -1;
    }
    if r > 0 {
        return 1;
    }
    0
}

impl Vm {
    pub fn setup_intl(&mut self) {
        let g = self.global;
        self.method(g, "__cerIntlTable", NF_INTL_TABLE, 1);
        self.method(g, "__cerIntlCollate", NF_INTL_COLLATE, 4);
        self.method(g, "__cerIntlSource", NF_INTL_SOURCE, 0);
        self.method(g, "__cerIntlData", NF_INTL_DATA, 1);
        self.method(g, "__cerTemporalSource", NF_TEMPORAL_SOURCE, 0);
        self.method(g, "__cerTz", crate::builtins::NF_TZ, 3);
    }

    /// __cerTz(op, name, t): 0 the database's spelling of a zone name
    /// (undefined: no such zone), 1 a zone's offset at t in ms ("" the local
    /// zone), 2 the local zone's name, 3 every zone name, 4 the en-US
    /// [long, short] names of a zone's offset at t, 5 a zone name's primary
    /// name ("" none), 6 / 7 the next / previous change of a zone's offset
    /// after / before t seconds (NaN none), 8 a zone name as the database
    /// spells it ("" none), 9 / 10 keep / put back the last RegExp match
    /// behind RegExp's legacy statics (Intl's own regexps leave them as
    /// they were)
    pub fn call_native_tz(&mut self, args: &Vec<Val>) -> Val {
        let op = if args.is_empty() { 0 } else { self.to_number(&args[0]) as int };
        if op == 9 {
            self.rx_kept_s.push(self.rx_last_s.clone());
            self.rx_kept_caps.push(self.rx_last_caps.clone());
            self.rx_kept_uo.push(self.rx_last_uo);
            return Val::Undef();
        }
        if op == 10 {
            if let Some(s) = self.rx_kept_s.pop() {
                self.rx_last_s = s;
            }
            if let Some(c) = self.rx_kept_caps.pop() {
                self.rx_last_caps = c;
            }
            if let Some(u) = self.rx_kept_uo.pop() {
                self.rx_last_uo = u;
            }
            return Val::Undef();
        }
        if op == 2 {
            let n = self.time_zone();
            return self.string_val(n);
        }
        if op == 8 {
            let name = if args.len() > 1 { self.to_string(&args[1]) } else { String::new() };
            let p = self.tz.spelling(name.as_str());
            return self.string_val(p);
        }
        if op == 5 {
            let name = if args.len() > 1 { self.to_string(&args[1]) } else { String::new() };
            let p = self.tz.primary(name.as_str());
            return self.string_val(p);
        }
        if op == 3 {
            let names = self.tz.names();
            let mut elems: Vec<Val> = Vec::new();
            for n in names.iter() {
                elems.push(self.str_val(n.as_str()));
            }
            let a = self.new_array(elems);
            return Val::Obj(a);
        }
        let name = if args.len() > 1 && !args[1].is_undef() { self.to_string(&args[1]) } else { String::new() };
        if self.throwing {
            return Val::Undef();
        }
        let z = if name.is_empty() { self.tz.local } else { self.tz.find(name.as_str()) };
        if z < 0 {
            return Val::Undef();
        }
        if op == 0 {
            let n = self.tz.name_of(z);
            return self.string_val(n);
        }
        let t = if args.len() > 2 { self.to_number(&args[2]) } else { 0.0 };
        if op == 1 {
            return Val::Num(self.tz.offset(z, t));
        }
        if op == 6 {
            return Val::Num(self.tz.next_change(z, t));
        }
        if op == 7 {
            return Val::Num(self.tz.prev_change(z, t));
        }
        let (long, short) = self.tz.names_at(z, t);
        let lv = self.string_val(long);
        let sv = self.string_val(short);
        let a = self.new_array(vec![lv, sv]);
        Val::Obj(a)
    }

    /// from intl_js's INTL_DATA_n: the value of key, or with key "" the
    /// keys, one a line ("" past the last table or for a missing key)
    fn intl_data_val(&mut self, n: int, key: &str) -> Val {
        let r = if n == 0 {
            intl_data_pick(crate::intl_js::INTL_DATA_0, key)
        } else if n == 1 {
            intl_data_pick(crate::intl_js::INTL_DATA_1, key)
        } else if n == 2 {
            intl_data_pick(crate::intl_js::INTL_DATA_2, key)
        } else if n == 3 {
            intl_data_pick(crate::intl_js::INTL_DATA_3, key)
        } else if n == 4 {
            intl_data_pick(crate::intl_js::INTL_DATA_4, key)
        } else {
            String::new()
        };
        self.str_val(r.as_str())
    }

    pub fn call_native_intl(&mut self, id: int, args: &Vec<Val>) -> Val {
        if id == NF_INTL_SOURCE {
            return self.eval_source(crate::intl_js::INTL, false, false);
        }
        if id == NF_TEMPORAL_SOURCE {
            return self.eval_source(crate::temporal::TEMPORAL, false, false);
        }
        if id == NF_INTL_DATA {
            let n = if args.is_empty() { -1 } else { self.to_number(&args[0]) as int };
            let key = if args.len() < 2 { String::new() } else { self.to_str(&args[1]).as_str().to_string() };
            return self.intl_data_val(n, key.as_str());
        }
        let mut s: Vec<String> = Vec::new();
        let mut i: usize = 0;
        while i < args.len() && i < 3 {
            let v = self.to_string(&args[i]);
            s.push(v);
            i += 1;
        }
        if self.throwing {
            return Val::Undef();
        }
        while s.len() < 3 {
            s.push(String::new());
        }
        if id == NF_INTL_TABLE {
            let name = s[0].clone();
            let text = crate::intl_data::table(name.as_str());
            let mut elems: Vec<Val> = Vec::new();
            if crate::intl_data::is_strings(name.as_str()) {
                for line in text.split('\n') {
                    elems.push(self.str_val(line));
                }
                elems.pop();
            } else {
                for v in numbers(text.as_str()) {
                    elems.push(Val::Num(v as double));
                }
            }
            let a = self.new_array(elems);
            return Val::Obj(a);
        }
        let flags = if args.len() > 3 { self.to_number(&args[3]) as int } else { CO_ACCENT | CO_CASE };
        let r = collate(&mut self.intl, &mut self.norm, s[0].as_str(), s[1].as_str(), s[2].as_str(), flags);
        Val::Num(r as double)
    }
}


/// a table of gen-intl-js.cjs: lines of key, tab, value; the value of
/// key, or with key "" every key, one a line
pub fn intl_data_pick(text: &str, key: &str) -> String {
    let mut keys = String::new();
    for e in text.split('\n') {
        // every line has its tab (gen-intl-js.cjs checks)
        let c = match e.find('\t') {
            Some(i) => i,
            None => continue,
        };
        let k = &e[0..c];
        if key.is_empty() {
            if !keys.is_empty() {
                keys.push('\n');
            }
            keys.push_str(k);
        } else if k == key {
            return String::from(&e[(c + 1)..]);
        }
    }
    keys
}

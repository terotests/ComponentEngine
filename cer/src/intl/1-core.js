// ---- locale identifiers (ECMA-402 §6.2, UTS #35 Annex C, Likely Subtags)
// and Intl.Locale, over the CLDR tables of 1-data.js
var SLOTS = new WeakMap();
function slotsOf(o, brand, what) {
  var s = isObject(o) ? SLOTS.get(o) : undefined;
  if (!s || s.brand !== brand) throw new TypeError(what + ' called on incompatible receiver');
  return s;
}
var GETTER_HOST = {};
function getter(proto, name, fn) {
  hide(GETTER_HOST, 'g', fn);
  defineProperty(fn, 'name', { value: 'get ' + name, writable: false, enumerable: false, configurable: true });
  defineProperty(proto, name, { get: fn, set: undefined, enumerable: false, configurable: true });
}
// a locale table that gen-intl-js.cjs kept out of the script, its values
// read on first use; a nested table's keys are "outer\3inner"
function intlTableOf(i) {
  var list = intlDataText(i).split('\u0002'), o = {};
  for (var j = 0; j < list.length; j++) {
    var k = list[j], n = k.indexOf('\u0003');
    if (n >= 0) { var a = k.slice(0, n); if (!o[a]) o[a] = {}; lazyEntry(o[a], k.slice(n + 1), i, k); }
    else lazyEntry(o, k, i, k);
  }
  return o;
}
function lazyEntry(o, k, i, full) {
  defineProperty(o, k, { configurable: true, enumerable: true, get: function () {
    var v = intlDataText(i, full);
    defineProperty(o, k, { value: v, writable: true, configurable: true, enumerable: true });
    return v;
  } });
}
function slotRec(brand) { var s = create(null); s.brand = brand; return s; }
function toStr(v) { if (typeof v === 'symbol') throw new TypeError('Cannot convert a Symbol value to a string'); return String(v); }
function dataProp(o, k, v) { defineProperty(o, k, { value: v, writable: true, enumerable: true, configurable: true }); }
function coerceOptions(o) {
  if (o === undefined) return create(null);
  if (o === null) throw new TypeError('Cannot convert null to an options object');
  return Object(o);
}
function optionsObject(o) { return coerceOptions(o); }
function getOptionsObject(o) {
  if (o === undefined) return create(null);
  if (!isObject(o)) throw new TypeError('Options must be an object');
  return o;
}
// GetOption: 'boolean', 'string' or 'number' values, allowed list, default
function getOption(o, name, type, allowed, dflt) {
  var v = o[name];
  if (v === undefined) return dflt;
  if (type === 'boolean') v = Boolean(v);
  else if (type === 'number') { v = Number(v); if (v !== v) throw new RangeError(name + ' value is out of range.'); }
  else { if (typeof v === 'symbol') throw new TypeError('Cannot convert a Symbol value to a string'); v = String(v); }
  if (allowed && allowed.indexOf(v) < 0) throw new RangeError('Value ' + v + ' out of range for Intl options property ' + name);
  return v;
}

var RE_L = /^([a-z]{2,3}|[a-z]{5,8})$/, RE_S = /^[a-z]{4}$/, RE_R = /^([a-z]{2}|[0-9]{3})$/;
var RE_V = /^([a-z0-9]{5,8}|[0-9][a-z0-9]{3})$/, RE_38 = /^[a-z0-9]{3,8}$/;
// a Unicode locale nonterminal "type": (3-8 alphanum) ("-" 3-8 alphanum)*
var RE_TYPE = /^[A-Za-z0-9]{3,8}(-[A-Za-z0-9]{3,8})*$/;
function title(s) { return s.charAt(0).toUpperCase() + s.slice(1); }

function parseLangId(p, i, r) {
  if (i >= p.length || !RE_L.test(p[i])) return -1;
  r.lang = p[i++]; r.script = ''; r.region = ''; r.variants = [];
  if (i < p.length && RE_S.test(p[i])) r.script = title(p[i++]);
  if (i < p.length && RE_R.test(p[i])) r.region = p[i++].toUpperCase();
  while (i < p.length && RE_V.test(p[i])) {
    if (r.variants.indexOf(p[i]) >= 0) return -1;
    r.variants.push(p[i++]);
  }
  return i;
}
// IsStructurallyValidLanguageTag: the parts of a unicode_locale_id, or null
function parseLocale(s) {
  if (typeof s !== 'string' || /[^A-Za-z0-9-]/.test(s)) return null;
  var p = s.toLowerCase().split('-'), r = {}, i = parseLangId(p, 0, r), seen = '';
  if (i < 0) return null;
  r.u = null; r.t = null; r.other = []; r.priv = '';
  while (i < p.length && p[i].length === 1 && p[i] !== 'x') {
    var c = p[i++];
    if (seen.indexOf(c) >= 0) return null;
    seen += c;
    if (c === 'u') {
      var u = { attrs: [], kw: [] };
      while (i < p.length && RE_38.test(p[i])) u.attrs.push(p[i++]);
      while (i < p.length && /^[a-z0-9][a-z]$/.test(p[i])) {
        var k = p[i++], v = [];
        while (i < p.length && RE_38.test(p[i])) v.push(p[i++]);
        u.kw.push([k, v.join('-')]);
      }
      if (!u.attrs.length && !u.kw.length) return null;
      r.u = u;
    } else if (c === 't') {
      var t = { lang: null, fields: [] };
      if (i < p.length && RE_L.test(p[i])) { t.lang = {}; i = parseLangId(p, i, t.lang); if (i < 0) return null; }
      while (i < p.length && /^[a-z][0-9]$/.test(p[i])) {
        var k2 = p[i++], v2 = [];
        while (i < p.length && RE_38.test(p[i])) v2.push(p[i++]);
        if (!v2.length) return null;
        t.fields.push([k2, v2.join('-')]);
      }
      if (!t.lang && !t.fields.length) return null;
      r.t = t;
    } else {
      var o = [];
      while (i < p.length && /^[a-z0-9]{2,8}$/.test(p[i])) o.push(p[i++]);
      if (!o.length) return null;
      r.other.push(c + '-' + o.join('-'));
    }
  }
  if (i < p.length && p[i] === 'x') {
    i++;
    var x = [];
    while (i < p.length && /^[a-z0-9]{1,8}$/.test(p[i])) x.push(p[i++]);
    if (!x.length) return null;
    r.priv = 'x-' + x.join('-');
  }
  return i === p.length ? r : null;
}

// ---- the alias rules, indexed by the first field each one names
var AL = null;
function idParts(s) {
  var p = s.split('-'), r = { lang: p[0] === 'und' ? '' : p[0], script: '', region: '', variants: [] }, i = 1;
  if (i < p.length && /^[A-Z][a-z]{3}$/.test(p[i])) r.script = p[i++];
  if (i < p.length && /^([A-Z]{2}|[0-9]{3})$/.test(p[i])) r.region = p[i++];
  while (i < p.length) r.variants.push(p[i++]);
  return r;
}
function aliasData() {
  if (AL) return AL;
  var rules = [], idx = create(null), list = ALIAS_RULES.split(';');
  for (var i = 0; i < list.length; i++) {
    var kv = list[i].split('>'), t = idParts(kv[0]), reps = kv[1].split(' ').map(idParts);
    rules.push({ t: t, reps: reps });
    var key = t.lang ? 'L' + t.lang : t.region ? 'R' + t.region : t.script ? 'S' + t.script : 'V' + t.variants[0];
    (idx[key] || (idx[key] = [])).push(i);
  }
  AL = { rules: rules, idx: idx };
  return AL;
}
function ruleMatches(t, r, L) {
  if (t.lang && t.lang !== L) return false;
  if (t.script && t.script !== r.script) return false;
  if (t.region && t.region !== r.region) return false;
  for (var i = 0; i < t.variants.length; i++) if (r.variants.indexOf(t.variants[i]) < 0) return false;
  return true;
}
function applyAliases(r) {
  var d = aliasData();
  for (var guard = 0; guard < 64; guard++) {
    var L = r.lang === 'und' ? '' : r.lang, cand = [], a;
    if (L && (a = d.idx['L' + L])) cand = cand.concat(a);
    if (r.script && (a = d.idx['S' + r.script])) cand = cand.concat(a);
    if (r.region && (a = d.idx['R' + r.region])) cand = cand.concat(a);
    for (var v = 0; v < r.variants.length; v++) if ((a = d.idx['V' + r.variants[v]])) cand = cand.concat(a);
    if (!cand.length) return;
    cand.sort(function (x, y) { return x - y; });
    var hit = null;
    for (var c = 0; c < cand.length && !hit; c++) if (ruleMatches(d.rules[cand[c]].t, r, L)) hit = d.rules[cand[c]];
    if (!hit) return;
    var t = hit.t, rep = hit.reps[0];
    if (t.lang) r.lang = rep.lang || 'und';
    else if (!L && rep.lang) r.lang = rep.lang;
    if (t.script) r.script = rep.script;
    else if (!r.script && rep.script) r.script = rep.script;
    if (t.region) {
      var region = rep.region;
      if (hit.reps.length > 1) {
        // the territory exception: the likely region if it is one of them
        var lk = addLikely({ lang: r.lang, script: r.script, region: '' });
        if (lk) for (var k = 0; k < hit.reps.length; k++) if (hit.reps[k].region === lk.region) region = lk.region;
      }
      r.region = region;
    } else if (!r.region && rep.region) r.region = rep.region;
    if (t.variants.length) {
      r.variants = r.variants.filter(function (x) { return t.variants.indexOf(x) < 0; });
      for (var w = 0; w < rep.variants.length; w++) if (r.variants.indexOf(rep.variants[w]) < 0) r.variants.push(rep.variants[w]);
    } else if (!r.variants.length && rep.variants.length) r.variants = rep.variants.slice();
    r.variants.sort();
  }
}

// ---- Likely Subtags
// LIKELY's entry for a key, read straight from the string (splitting its
// 7,800 entries up front costs more than a page's whole use of Intl)
var LK_ENDS = null;
function likelyGet(key) {
  var at = LIKELY.indexOf(';' + key + '>');
  if (at < 0) { if (LIKELY.slice(0, key.length + 1) !== key + '>') return undefined; at = -1; }
  var from = at + key.length + 2, end = LIKELY.indexOf(';', from), to = LIKELY.slice(from, end < 0 ? LIKELY.length : end);
  if (!LK_ENDS) LK_ENDS = LIKELY_ENDS.split(',');
  var c = to.indexOf(':'), lang = c < 0 ? key.split('-')[0] : to.slice(0, c);
  return lang + '-' + LK_ENDS[parseInt(c < 0 ? to : to.slice(c + 1), 36)];
}
// {lang, script, region} filled in, or null when the table has nothing
function addLikely(r) {
  var L = r.lang || 'und', S = r.script === 'Zzzz' ? '' : r.script, R = r.region === 'ZZ' ? '' : r.region;
  if (L !== 'und' && S && R) return { lang: L, script: S, region: R };
  var keys = [];
  if (S && R) keys.push(L + '-' + S + '-' + R);
  if (S) keys.push(L + '-' + S);
  if (R) keys.push(L + '-' + R);
  keys.push(L);
  for (var i = 0; i < keys.length; i++) {
    var hit = likelyGet(keys[i]);
    if (hit) {
      var p = hit.split('-');
      return { lang: L !== 'und' ? L : p[0], script: S || p[1], region: R || p[2] };
    }
  }
  return null;
}
function removeLikely(r) {
  var max = addLikely(r);
  if (!max) return null;
  var trials = [{ lang: max.lang, script: '', region: '' }, { lang: max.lang, script: '', region: max.region }, { lang: max.lang, script: max.script, region: '' }];
  for (var i = 0; i < trials.length; i++) {
    var x = addLikely(trials[i]);
    if (x && x.lang === max.lang && x.script === max.script && x.region === max.region) return trials[i];
  }
  return max;
}

// ---- canonical form
function valueAliases(table) {
  var m = create(null), keys = table ? table.split(';') : [];
  for (var i = 0; i < keys.length; i++) {
    var c = keys[i].indexOf(':'), k = keys[i].slice(0, c), pairs = keys[i].slice(c + 1).split(','), o = m[k] = create(null);
    for (var j = 0; j < pairs.length; j++) { var kv = pairs[j].split('>'); o[kv[0]] = kv[1]; }
  }
  return m;
}
var UVA = null, TVA = null, SDA = null;
function uValueCanon(k, v) {
  if (!UVA) { UVA = valueAliases(U_VALUE_ALIAS); TVA = valueAliases(T_VALUE_ALIAS); SDA = valueAliases('x:' + SUBDIVISION_ALIAS.split(';').join(',')).x; }
  if (v === 'true') return '';
  var a = UVA[k];
  if (a && a[v] !== undefined) v = a[v];
  if ((k === 'rg' || k === 'sd') && SDA[v] !== undefined) {
    v = SDA[v].toLowerCase();
    if (v.length === 2) v += 'zzzz';
  }
  return v === 'true' ? '' : v;
}
function tValueCanon(k, v) {
  uValueCanon('', '');
  var a = TVA[k];
  return a && a[v] !== undefined ? a[v] : v;
}
function byKey(x, y) { return x[0] < y[0] ? -1 : x[0] > y[0] ? 1 : 0; }
function canonU(u) {
  var attrs = [], kw = [], seen = create(null);
  for (var i = 0; i < u.attrs.length; i++) if (attrs.indexOf(u.attrs[i]) < 0) attrs.push(u.attrs[i]);
  for (var j = 0; j < u.kw.length; j++) {
    var k = u.kw[j][0];
    if (seen[k]) continue;
    seen[k] = true;
    kw.push([k, uValueCanon(k, u.kw[j][1])]);
  }
  attrs.sort();
  kw.sort(byKey);
  u.attrs = attrs;
  u.kw = kw;
}
function canonRec(r) {
  applyAliases(r);
  r.variants.sort();
  if (r.u) canonU(r.u);
  if (r.t) {
    if (r.t.lang) { applyAliases(r.t.lang); r.t.lang.variants.sort(); }
    for (var i = 0; i < r.t.fields.length; i++) r.t.fields[i][1] = tValueCanon(r.t.fields[i][0], r.t.fields[i][1]);
    r.t.fields.sort(byKey);
  }
  r.other.sort();
  return r;
}
function langIdStr(r) {
  var s = r.lang;
  if (r.script) s += '-' + r.script;
  if (r.region) s += '-' + r.region;
  for (var i = 0; i < r.variants.length; i++) s += '-' + r.variants[i];
  return s;
}
function uStr(u) {
  var s = 'u';
  for (var i = 0; i < u.attrs.length; i++) s += '-' + u.attrs[i];
  for (var j = 0; j < u.kw.length; j++) s += '-' + u.kw[j][0] + (u.kw[j][1] ? '-' + u.kw[j][1] : '');
  return s;
}
function extStr(r) {
  var ex = r.other.slice();
  if (r.t) {
    var s = 't';
    if (r.t.lang) s += '-' + langIdStr(r.t.lang).toLowerCase();
    for (var i = 0; i < r.t.fields.length; i++) s += '-' + r.t.fields[i][0] + '-' + r.t.fields[i][1];
    ex.push(s);
  }
  if (r.u && (r.u.attrs.length || r.u.kw.length)) ex.push(uStr(r.u));
  ex.sort();
  var out = '';
  for (var e = 0; e < ex.length; e++) out += '-' + ex[e];
  if (r.priv) out += '-' + r.priv;
  return out;
}
function localeStr(r) { return langIdStr(r) + extStr(r); }
function canonTag(s) {
  var r = parseLocale(s);
  if (!r) throw new RangeError('Incorrect locale information provided');
  return localeStr(canonRec(r));
}
var CANON_CACHE = create(null), CANON_COUNT = 0;
function canonLocale(tag) {
  if (typeof tag !== 'string') {
    if (!isObject(tag)) throw new TypeError('Language ID should be string or object.');
    var ls = SLOTS.get(tag);
    if (ls && ls.brand === 'Locale') return ls.locale;
    tag = String(tag);
  }
  var c = CANON_CACHE[tag];
  if (c !== undefined) return c;
  c = canonTag(tag);
  if (++CANON_COUNT > 256) { CANON_CACHE = create(null); CANON_COUNT = 1; }
  CANON_CACHE[tag] = c;
  return c;
}
// CanonicalizeLocaleList
function localeList(locales) {
  if (locales === undefined) return [];
  if (locales === null) throw new TypeError('Cannot convert null to a locale list');
  var out = [], o, n;
  if (typeof locales === 'string' || (isObject(locales) && SLOTS.get(locales) && SLOTS.get(locales).brand === 'Locale')) {
    o = [locales];
    n = 1;
  } else {
    o = Object(locales);
    n = toIntegerOrInfinity(o.length);
    if (n > 9007199254740991) n = 9007199254740991;
  }
  for (var i = 0; i < n; i++) {
    if (!(i in o)) continue;
    var v = o[i];
    if (typeof v !== 'string' && !isObject(v)) throw new TypeError('Language ID should be string or object.');
    var c = canonLocale(v), dup = false;
    for (var j = 0; j < out.length; j++) if (out[j] === c) dup = true;
    if (!dup) defineProperty(out, out.length, { value: c, writable: true, enumerable: true, configurable: true });
  }
  return out;
}
// the -u- keywords of a canonical tag, as a map
function uKeywords(tag) {
  var i = tag.indexOf('-u-');
  var m = create(null);
  if (i < 0) return m;
  var r = parseLocale(tag);
  if (r && r.u) for (var j = 0; j < r.u.kw.length; j++) m[r.u.kw[j][0]] = r.u.kw[j][1];
  return m;
}

// ---- Intl.Locale
var LOCALE_KEYS = ['ca', 'co', 'fw', 'hc', 'kf', 'kn', 'nu'];
var WEEKDAYS = { mon: 1, tue: 2, wed: 3, thu: 4, fri: 5, sat: 6, sun: 7 };
function weekdayToString(fw) {
  var m = { '0': 'sun', '1': 'mon', '2': 'tue', '3': 'wed', '4': 'thu', '5': 'fri', '6': 'sat', '7': 'sun' };
  return m[fw] !== undefined ? m[fw] : fw;
}
function asciiTest(re, v) { return !/[^A-Za-z0-9-]/.test(v) && re.test(v.toLowerCase()); }
function Locale(tagArg) {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  var options = arguments[1];
  if (new.target === undefined) throw new TypeError("Constructor Intl.Locale requires 'new'");
  var proto = new.target.prototype;
  if (!isObject(proto)) proto = LocaleP;
  if (typeof tagArg !== 'string' && !isObject(tagArg)) throw new TypeError('First argument to Intl.Locale constructor can\'t be empty or missing');
  var ts = isObject(tagArg) ? SLOTS.get(tagArg) : undefined;
  var tag = ts && ts.brand === 'Locale' ? ts.locale : String(tagArg);
  options = coerceOptions(options);
  var r = parseLocale(tag);
  if (!r) throw new RangeError('Incorrect locale information provided');
  canonRec(r);
  // UpdateLanguageId
  var lang = getOption(options, 'language', 'string', null, r.lang);
  if (!asciiTest(RE_L, lang)) throw new RangeError('Incorrect language subtag: ' + lang);
  var script = getOption(options, 'script', 'string', null, r.script || undefined);
  if (script !== undefined && !asciiTest(RE_S, script)) throw new RangeError('Incorrect script subtag: ' + script);
  var region = getOption(options, 'region', 'string', null, r.region || undefined);
  if (region !== undefined && !asciiTest(RE_R, region)) throw new RangeError('Incorrect region subtag: ' + region);
  var variants = getOption(options, 'variants', 'string', null, r.variants.length ? r.variants.join('-') : undefined);
  if (variants !== undefined) {
    if (variants === '') throw new RangeError('Incorrect variants: ');
    var vs = variants.toLowerCase().split('-');
    for (var i = 0; i < vs.length; i++) {
      if (!asciiTest(RE_V, vs[i])) throw new RangeError('Incorrect variant subtag: ' + vs[i]);
      for (var j = 0; j < i; j++) if (vs[j] === vs[i]) throw new RangeError('Duplicate variant subtag: ' + vs[i]);
    }
  }
  var newTag = lang + (script !== undefined ? '-' + script : '') + (region !== undefined ? '-' + region : '') + (variants !== undefined ? '-' + variants : '') + extStr(r);
  r = parseLocale(newTag);
  if (!r) throw new RangeError('Incorrect locale information provided');
  canonRec(r);
  var opt = create(null);
  var ca = getOption(options, 'calendar', 'string', null, undefined);
  if (ca !== undefined && !RE_TYPE.test(ca)) throw new RangeError('Incorrect calendar: ' + ca);
  opt.ca = ca;
  var co = getOption(options, 'collation', 'string', null, undefined);
  if (co !== undefined && !RE_TYPE.test(co)) throw new RangeError('Incorrect collation: ' + co);
  opt.co = co;
  var fw = getOption(options, 'firstDayOfWeek', 'string', null, undefined);
  if (fw !== undefined) {
    fw = weekdayToString(fw);
    if (!RE_TYPE.test(fw)) throw new RangeError('Incorrect firstDayOfWeek: ' + fw);
  }
  opt.fw = fw;
  opt.hc = getOption(options, 'hourCycle', 'string', ['h11', 'h12', 'h23', 'h24'], undefined);
  opt.kf = getOption(options, 'caseFirst', 'string', ['upper', 'lower', 'false'], undefined);
  var kn = getOption(options, 'numeric', 'boolean', null, undefined);
  opt.kn = kn === undefined ? undefined : String(kn);
  var nu = getOption(options, 'numberingSystem', 'string', null, undefined);
  if (nu !== undefined && !RE_TYPE.test(nu)) throw new RangeError('Incorrect numberingSystem: ' + nu);
  opt.nu = nu;
  // MakeLocaleRecord
  var u = r.u || { attrs: [], kw: [] };
  for (var k = 0; k < LOCALE_KEYS.length; k++) {
    var key = LOCALE_KEYS[k], ov = opt[key];
    if (ov === undefined) continue;
    ov = ov.toLowerCase();
    var found = false;
    for (var e = 0; e < u.kw.length; e++) if (u.kw[e][0] === key) { u.kw[e][1] = ov; found = true; }
    if (!found) u.kw.push([key, ov]);
  }
  canonU(u);
  r.u = u;
  var s = slotRec('Locale');
  s.locale = localeStr(r);
  s.rec = r;
  for (var q = 0; q < u.kw.length; q++) if (LOCALE_KEYS.indexOf(u.kw[q][0]) >= 0) s[u.kw[q][0]] = u.kw[q][1];
  var o = create(proto);
  SLOTS.set(o, s);
  return o;
  } finally { intlTz(10); }
}
var LocaleP = Locale.prototype;
defineProperty(Locale, 'prototype', { writable: false, enumerable: false, configurable: false });
function locSlots(o, what) { return slotsOf(o, 'Locale', 'Intl.Locale.prototype.' + what); }
function newLocale(tag) { return new Locale(tag); }
function withBase(s, base) {
  var r = s.rec, c = { lang: base.lang, script: base.script, region: base.region, variants: r.variants, u: r.u, t: r.t, other: r.other, priv: r.priv };
  return localeStr(c);
}
hide(LocaleP, 'maximize', function maximize() {
  var s = locSlots(this, 'maximize'), m = addLikely(s.rec);
  return newLocale(m ? withBase(s, m) : s.locale);
});
hide(LocaleP, 'minimize', function minimize() {
  var s = locSlots(this, 'minimize'), m = removeLikely(s.rec);
  return newLocale(m ? withBase(s, m) : s.locale);
});
hide(LocaleP, 'toString', function toString() { return locSlots(this, 'toString').locale; });
getter(LocaleP, 'baseName', function () { return langIdStr(locSlots(this, 'baseName').rec); });
getter(LocaleP, 'calendar', function () { return locSlots(this, 'calendar').ca; });
getter(LocaleP, 'caseFirst', function () { return locSlots(this, 'caseFirst').kf; });
getter(LocaleP, 'collation', function () { return locSlots(this, 'collation').co; });
getter(LocaleP, 'firstDayOfWeek', function () { return locSlots(this, 'firstDayOfWeek').fw; });
getter(LocaleP, 'hourCycle', function () { return locSlots(this, 'hourCycle').hc; });
getter(LocaleP, 'numeric', function () { var kn = locSlots(this, 'numeric').kn; return kn === '' || kn === 'true'; });
getter(LocaleP, 'numberingSystem', function () { return locSlots(this, 'numberingSystem').nu; });
getter(LocaleP, 'language', function () { return locSlots(this, 'language').rec.lang; });
getter(LocaleP, 'script', function () { return locSlots(this, 'script').rec.script || undefined; });
getter(LocaleP, 'region', function () { return locSlots(this, 'region').rec.region || undefined; });
getter(LocaleP, 'variants', function () { var v = locSlots(this, 'variants').rec.variants; return v.length ? v.join('-') : undefined; });
tag(LocaleP, 'Intl.Locale');

function keyedTable(src) {
  var m = create(null), list = src ? src.split(';') : [];
  for (var i = 0; i < list.length; i++) { var c = list[i].indexOf(':'); m[list[i].slice(0, c)] = list[i].slice(c + 1); }
  return m;
}
// CLDR's supplemental tables, each split on first use
var INFO = null;
function info() {
  if (INFO) return INFO;
  INFO = {};
  function lazy(name, make) {
    defineProperty(INFO, name, { configurable: true, get: function () { var v = make(); defineProperty(INFO, name, { value: v }); return v; } });
  }
  function week(i) { return function () { return keyedTable(WEEK_DATA.split(';')[i].split(',').join(';')); }; }
  lazy('cal', function () { return keyedTable(CAL_PREF); });
  lazy('time', function () { return keyedTable(TIME_DATA); });
  lazy('first', week(0)); lazy('wkStart', week(1)); lazy('wkEnd', week(2)); lazy('minDays', week(3));
  lazy('tz', function () { return keyedTable(TZ_BY_REGION); });
  lazy('nums', function () { return keyedTable(NUMBERING); });
  lazy('colls', function () { return keyedTable(COLLATIONS); });
  lazy('rtl', function () { return RTL_SCRIPTS.split(',').concat(['Aran']); });
  lazy('ltr', function () { return LTR_SCRIPTS.split(','); });
  return INFO;
}
// RegionPreference: rg override, region subtag, sd subdivision, likely region, 001
function regionOf(s, table) {
  var kw = uKeywords(s.locale);
  if (kw.rg && /^[a-z]{2}zzzz$/.test(kw.rg)) {
    var rg = kw.rg.slice(0, 2).toUpperCase();
    if (!table || table[rg] !== undefined) return rg;
  }
  if (s.rec.region) return s.rec.region;
  if (kw.sd && /^[a-z]{2}/.test(kw.sd)) return kw.sd.slice(0, 2).toUpperCase();
  var lk = addLikely({ lang: s.rec.lang, script: s.rec.script, region: '' });
  return lk ? lk.region : '001';
}
function listOf(a) {
  var out = [];
  for (var i = 0; i < a.length; i++) defineProperty(out, i, { value: a[i], writable: true, enumerable: true, configurable: true });
  return out;
}
hide(LocaleP, 'getCalendars', function getCalendars() {
  var s = locSlots(this, 'getCalendars');
  if (s.ca !== undefined) return listOf([s.ca]);
  var t = info().cal, r = regionOf(s, t);
  return listOf((t[r] !== undefined ? t[r] : t['001']).split(','));
});
hide(LocaleP, 'getCollations', function getCollations() {
  var s = locSlots(this, 'getCollations');
  if (s.co !== undefined) return listOf([s.co]);
  var c = info().colls[s.rec.lang];
  return listOf((c || 'emoji,eor').split(','));
});
hide(LocaleP, 'getHourCycles', function getHourCycles() {
  var s = locSlots(this, 'getHourCycles');
  if (s.hc !== undefined) return listOf([s.hc]);
  var t = info().time, r = regionOf(s, t), c = t[s.rec.lang + '-' + r];
  if (c === undefined) c = t[r];
  if (c === undefined) c = t['001'];
  return listOf([{ h: 'h12', H: 'h23', K: 'h11', k: 'h24' }[c.charAt(0)]]);
});
hide(LocaleP, 'getNumberingSystems', function getNumberingSystems() {
  var s = locSlots(this, 'getNumberingSystems');
  if (s.nu !== undefined) return listOf([s.nu]);
  var t = info().nums, p = langIdStr(s.rec).split('-');
  for (var n = p.length; n > 0; n--) {
    var v = t[p.slice(0, n).join('-')];
    if (v !== undefined) return listOf(v.split(','));
  }
  return listOf(['latn']);
});
hide(LocaleP, 'getTimeZones', function getTimeZones() {
  var s = locSlots(this, 'getTimeZones');
  if (!s.rec.region) return undefined;
  var z = info().tz[s.rec.region];
  return listOf(z ? z.split(',') : []);
});
hide(LocaleP, 'getTextInfo', function getTextInfo() {
  var s = locSlots(this, 'getTextInfo'), sc = s.rec.script;
  if (!sc) {
    var lk = addLikely({ lang: s.rec.lang, script: '', region: s.rec.region });
    sc = lk ? lk.script : '';
  }
  var o = {};
  dataProp(o, 'direction', info().rtl.indexOf(sc) >= 0 ? 'rtl' : info().ltr.indexOf(sc) >= 0 ? 'ltr' : undefined);
  return o;
});
hide(LocaleP, 'getWeekInfo', function getWeekInfo() {
  var s = locSlots(this, 'getWeekInfo'), d = info(), r = regionOf(s, d.first);
  var pick = function (t) { return Number(t[r] !== undefined ? t[r] : t['001']); };
  var first = s.fw && WEEKDAYS[s.fw] ? WEEKDAYS[s.fw] : pick(d.first);
  var a = pick(d.wkStart), b = pick(d.wkEnd), we = [a];
  while (a !== b) { a = a % 7 + 1; we.push(a); }
  we.sort();
  var o = {};
  dataProp(o, 'firstDay', first);
  dataProp(o, 'weekend', listOf(we));
  return o;
});

// ---- locale negotiation (ECMA-402 §9.2)
var DEFAULT_LOCALE = 'en-US';
function baseTag(tag) {
  var parts = tag.split('-');
  for (var i = 1; i < parts.length; i++) if (parts[i].length === 1) return parts.slice(0, i).join('-');
  return tag;
}
// BestAvailableLocale: the tag or its longest available prefix
function bestAvailable(has, tag) {
  var c = tag;
  for (;;) {
    if (has(c)) return c;
    var pos = c.lastIndexOf('-');
    if (pos < 0) return undefined;
    if (pos >= 2 && c.charAt(pos - 2) === '-') pos -= 2;
    c = c.slice(0, pos);
  }
}
// LookupMatchingLocaleByPrefix / ResolveLocale's matching step
function matchLocale(has, requested) {
  for (var i = 0; i < requested.length; i++) {
    var b = baseTag(requested[i]), a = bestAvailable(has, b);
    if (a !== undefined) return { locale: a, ext: requested[i].slice(b.length) };
  }
  return { locale: DEFAULT_LOCALE, ext: '' };
}
// ResolveLocale: relevant -u- keys from the request, checked against
// allowed(key, locale) → list of values (first is the default), and options
function resolveLocale(has, locales, options, keys, allowed) {
  var requested = localeList(locales);
  var m = matchLocale(has, requested), kw = create(null);
  if (m.ext) {
    var r = parseLocale('und' + m.ext);
    if (r && r.u) for (var i = 0; i < r.u.kw.length; i++) if (kw[r.u.kw[i][0]] === undefined) kw[r.u.kw[i][0]] = r.u.kw[i][1];
  }
  var result = create(null), supported = [];
  result.dataLocale = m.locale;
  for (var k = 0; k < keys.length; k++) {
    var key = keys[k], list = allowed(key, m.locale), value = list[0], sup = '';
    if (kw[key] !== undefined) {
      var rv = kw[key];
      if (rv !== '') { if (list.indexOf(rv) >= 0) { value = rv; sup = key + '-' + rv; } }
      else if (list.indexOf('true') >= 0) { value = 'true'; sup = key; }
    }
    var ov = options ? options[key] : undefined;
    if (ov !== undefined) {
      if (list.indexOf(ov) >= 0 && ov !== value) { value = ov; sup = ''; }
    }
    if (sup) supported.push(sup);
    result[key] = value;
  }
  var loc = m.locale;
  if (supported.length) loc = canonTag(loc + '-u-' + supported.join('-'));
  result.locale = loc;
  return result;
}
function filterLocales(has, locales, options) {
  var requested = localeList(locales);
  options = coerceOptions(options);
  getOption(options, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var out = [];
  for (var i = 0; i < requested.length; i++) if (bestAvailable(has, baseTag(requested[i])) !== undefined) defineProperty(out, out.length, { value: requested[i], writable: true, enumerable: true, configurable: true });
  return out;
}

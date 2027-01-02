// ---- Intl.PluralRules, Intl.ListFormat, Intl.RelativeTimeFormat and
// Intl.Collator per ECMA-402, over 1-miscdata.js
function newIntl(nt, dflt) {
  var proto = nt === undefined ? dflt : nt.prototype;
  return create(isObject(proto) ? proto : dflt);
}
function needNew(nt, name) { if (nt === undefined) throw new TypeError("Constructor Intl." + name + " requires 'new'"); }
function sealProto(C) { defineProperty(C, 'prototype', { writable: false, enumerable: false, configurable: false }); return C.prototype; }

// ---- plural rules: CLDR's rules compiled to functions of the operands
var PLURAL_ORDER = ['zero', 'one', 'two', 'few', 'many', 'other'];
var PR_CACHE = create(null);
function pluralLang(table, tag) {
  var p = tag.split('-');
  for (var n = p.length; n > 0; n--) { var k = p.slice(0, n).join('-'); if (table[k] !== undefined) return k; }
  return 'root';
}
// a relation list: "i = 1 and v = 0 or n % 10 = 2..4"
function compilePlural(src) {
  var ors = src.split(' or ');
  var alts = ors.map(function (and) {
    return and.split(' and ').map(function (rel) {
      var m = /^\s*([niftvwce])\s*(?:%\s*(\d+))?\s*(!=|=)\s*(.+?)\s*$/.exec(rel);
      var op = m[1], mod = m[2] ? Number(m[2]) : 0, neg = m[3] === '!=', ranges = m[4].split(',').map(function (r) {
        var ab = r.split('..');
        return [Number(ab[0]), Number(ab.length > 1 ? ab[1] : ab[0])];
      });
      return function (o) {
        var x = o[op];
        if (mod) x = x % mod;
        var hit = false;
        for (var i = 0; i < ranges.length; i++) if (x >= ranges[i][0] && x <= ranges[i][1] && (ranges[i][0] === ranges[i][1] || x === Math.floor(x))) hit = true;
        return neg ? !hit : hit;
      };
    });
  });
  return function (o) {
    for (var i = 0; i < alts.length; i++) {
      var ok = true;
      for (var j = 0; j < alts[i].length && ok; j++) ok = alts[i][j](o);
      if (ok) return true;
    }
    return false;
  };
}
function pluralRulesFor(tag, ordinal) {
  var table = ordinal ? PLURAL_ORDINAL : PLURAL_CARDINAL, lang = pluralLang(table, tag), key = (ordinal ? 'o:' : 'c:') + lang;
  var r = PR_CACHE[key];
  if (r) return r;
  var src = table[lang] || '', list = [];
  if (src) src.split(';').forEach(function (e) { var c = e.indexOf(':'); list.push([e.slice(0, c), compilePlural(e.slice(c + 1))]); });
  var cats = list.map(function (e) { return e[0]; }).concat(['other']);
  cats.sort(function (a, b) { return PLURAL_ORDER.indexOf(a) - PLURAL_ORDER.indexOf(b); });
  r = PR_CACHE[key] = { rules: list, categories: cats, lang: lang };
  return r;
}
// the operands of a formatted number "1.50" (and the compact exponent)
function pluralOperands(s, e) {
  var dot = s.indexOf('.'), i = dot < 0 ? s : s.slice(0, dot), f = dot < 0 ? '' : s.slice(dot + 1), t = f.replace(/0+$/, '');
  var n = Number(s);
  return { n: n, i: Number(i), v: f.length, w: t.length, f: f ? Number(f) : 0, t: t ? Number(t) : 0, c: e || 0, e: e || 0 };
}
function pluralSelect(tag, ordinal, digits, e) {
  var r = pluralRulesFor(tag, ordinal), o = pluralOperands(digits, e);
  if (e) o.n = o.n * Math.pow(10, e), o.i = Math.floor(o.n);
  for (var k = 0; k < r.rules.length; k++) if (r.rules[k][1](o)) return r.rules[k][0];
  return 'other';
}
// for NumberFormat's compact and unit patterns
function pluralCategory(tag, digits) { return pluralSelect(tag, false, digits, 0); }
function pluralHas(t) { return PLURAL_CARDINAL[t.split('-')[0]] !== undefined; }

function PluralRules() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  needNew(new.target, 'PluralRules');
  var pr = newIntl(new.target, PluralRulesP), s = slotRec('PluralRules');
  var requested = localeList(arguments[0]), o = coerceOptions(arguments[1]);
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  s.type = getOption(o, 'type', 'string', ['cardinal', 'ordinal'], 'cardinal');
  s.notation = getOption(o, 'notation', 'string', ['standard', 'scientific', 'engineering', 'compact'], 'standard');
  var cd = getOption(o, 'compactDisplay', 'string', ['short', 'long'], 'short');
  if (s.notation === 'compact') s.compactDisplay = cd;
  digitOptions(s, o, 0, 3, s.notation);
  var r = resolveLocale(pluralHas, requested, null, [], null);
  s.locale = r.locale;
  s.dataTag = dataTag(NUM_LOCALES, r.dataLocale) || 'en';
  s.useGrouping = false;
  SLOTS.set(pr, s);
  return pr;
  } finally { intlTz(10); }
}
var PluralRulesP = sealProto(PluralRules);
function resolvePlural(s, n) {
  var x;
  if (typeof n === 'string') { x = toIntlMV(n); if (x.nan || x.inf) return { cat: 'other', str: x.nan ? 'NaN' : 'Infinity' }; }
  else if (n !== n || n === Infinity || n === -Infinity) return { cat: 'other', str: String(n) };
  else x = numberMV(n);
  var e = 0;
  if (s.notation !== 'standard') e = computeExponent(s, x)[0];
  var f = formatDigits(s, scaled(x, e)), digits = f.int + (f.frac ? '.' + f.frac : '');
  return { cat: pluralSelect(s.locale, s.type === 'ordinal', digits, s.notation === 'compact' ? e : 0), str: (x.n ? '-' : '') + digits + 'e' + e };
}
hide(PluralRulesP, 'select', function select(n) {
  var s = slotsOf(this, 'PluralRules', 'Intl.PluralRules.prototype.select');
  return resolvePlural(s, typeof n === 'string' ? n : Number(n)).cat;
});
hide(PluralRulesP, 'selectRange', function selectRange(a, b) {
  var s = slotsOf(this, 'PluralRules', 'Intl.PluralRules.prototype.selectRange');
  if (a === undefined || b === undefined) throw new TypeError('start or end is undefined');
  var x = Number(a), y = Number(b);
  if (x !== x || y !== y) throw new RangeError('Invalid range: NaN');
  var px = resolvePlural(s, x), py = resolvePlural(s, y);
  if (px.str === py.str) return px.cat;
  var lang = pluralLang(PLURAL_RANGES, s.locale), table = PLURAL_RANGES[lang];
  if (table) {
    var m = new RegExp('(?:^|;)' + px.cat + '\\+' + py.cat + '>(\\w+)').exec(table);
    if (m) return m[1];
  }
  return py.cat;
});
hide(PluralRulesP, 'resolvedOptions', function resolvedOptions() {
  var s = slotsOf(this, 'PluralRules', 'Intl.PluralRules.prototype.resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'type', s.type);
  dataProp(r, 'notation', s.notation);
  if (s.compactDisplay !== undefined) dataProp(r, 'compactDisplay', s.compactDisplay);
  dataProp(r, 'minimumIntegerDigits', s.minID);
  if (s.roundingType !== 'significantDigits') { dataProp(r, 'minimumFractionDigits', s.minFD); dataProp(r, 'maximumFractionDigits', s.maxFD); }
  if (s.roundingType !== 'fractionDigits') { dataProp(r, 'minimumSignificantDigits', s.minSD); dataProp(r, 'maximumSignificantDigits', s.maxSD); }
  dataProp(r, 'pluralCategories', listOf(pluralRulesFor(s.locale, s.type === 'ordinal').categories));
  dataProp(r, 'roundingIncrement', s.inc);
  dataProp(r, 'roundingMode', s.roundingMode);
  dataProp(r, 'roundingPriority', s.computedPriority);
  dataProp(r, 'trailingZeroDisplay', s.trailingZeroDisplay);
  return r;
});
tag(PluralRulesP, 'Intl.PluralRules');

// ---- lists
function miscHas(table) { return function (t) { return dataTag(table, t) !== undefined; }; }
function ListFormat() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  needNew(new.target, 'ListFormat');
  var lf = newIntl(new.target, ListFormatP), s = slotRec('ListFormat');
  var requested = localeList(arguments[0]), o = getOptionsObject(arguments[1]);
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var r = resolveLocale(miscHas(LIST_DATA), requested, null, [], null);
  s.locale = r.locale;
  s.dataTag = dataTag(LIST_DATA, r.dataLocale);
  s.type = getOption(o, 'type', 'string', ['conjunction', 'disjunction', 'unit'], 'conjunction');
  s.style = getOption(o, 'style', 'string', ['long', 'short', 'narrow'], 'long');
  SLOTS.set(lf, s);
  return lf;
  } finally { intlTz(10); }
}
var ListFormatP = sealProto(ListFormat);
// StringListFromIterable
function stringList(list) {
  var out = [];
  if (list === undefined) return out;
  var it = list[Symbol.iterator]();
  if (!isObject(it)) throw new TypeError('Result of the Symbol.iterator method is not an object');
  var next = it.next;
  for (;;) {
    var r = next.call(it);
    if (!isObject(r)) throw new TypeError('Iterator result is not an object');
    if (r.done) return out;
    var v = r.value;
    if (typeof v !== 'string') {
      var ret = it['return'];
      if (ret !== undefined && ret !== null) ret.call(it);
      throw new TypeError('Iterable yielded ' + String(v) + ' which is not a string');
    }
    out.push(v);
  }
}
function listPartsOf(s, items) {
  var seps = LIST_DATA[s.dataTag][s.type + '-' + s.style].split('|'), P = [], n = items.length;
  for (var i = 0; i < n; i++) {
    if (i) P.push({ type: 'literal', value: n === 2 ? seps[0] : i === 1 ? seps[1] : i === n - 1 ? seps[3] : seps[2] });
    P.push({ type: 'element', value: items[i] });
  }
  return P;
}
hide(ListFormatP, 'format', function format(list) {
  var s = slotsOf(this, 'ListFormat', 'Intl.ListFormat.prototype.format');
  return partsString(listPartsOf(s, stringList(list)));
});
hide(ListFormatP, 'formatToParts', function formatToParts(list) {
  var s = slotsOf(this, 'ListFormat', 'Intl.ListFormat.prototype.formatToParts');
  return partsArray(listPartsOf(s, stringList(list)));
});
hide(ListFormatP, 'resolvedOptions', function resolvedOptions() {
  var s = slotsOf(this, 'ListFormat', 'Intl.ListFormat.prototype.resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'type', s.type);
  dataProp(r, 'style', s.style);
  return r;
});
tag(ListFormatP, 'Intl.ListFormat');

// ---- relative times
var REL_UNITS = ['second', 'minute', 'hour', 'day', 'week', 'month', 'quarter', 'year'];
var REL_PARSED = create(null);
function relData(tag) { return REL_PARSED[tag] || (REL_PARSED[tag] = JSON.parse(REL_DATA[tag])); }
function nuAllowed(key, loc) {
  var t = dataTag(NUM_LOCALES, loc), dflt = t ? numData(t).nu || 'latn' : 'latn', list;
  // CLDR's default numbering of the locale itself (ar-EG: arab)
  var nums = info().nums, p = baseTag(loc).split('-');
  for (var n = p.length; n > 1; n--) { var v = nums[p.slice(0, n).join('-')]; if (v !== undefined) { dflt = v.split(',')[0]; break; } }
  list = [dflt];
  for (var k in NUM_DIGITS) if (k !== dflt) list.push(k);
  return list;
}
function RelativeTimeFormat() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  needNew(new.target, 'RelativeTimeFormat');
  var rf = newIntl(new.target, RelativeTimeFormatP), s = slotRec('RelativeTimeFormat');
  var requested = localeList(arguments[0]), o = coerceOptions(arguments[1]);
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var nu = getOption(o, 'numberingSystem', 'string', null, undefined);
  if (nu !== undefined && !RE_TYPE.test(nu)) throw new RangeError('Invalid numberingSystem : ' + nu);
  var r = resolveLocale(miscHas(REL_DATA), requested, { nu: nu === undefined ? undefined : nu.toLowerCase() }, ['nu'], nuAllowed);
  s.locale = r.locale;
  s.dataTag = dataTag(REL_DATA, r.dataLocale);
  s.nu = r.nu;
  s.style = getOption(o, 'style', 'string', ['long', 'short', 'narrow'], 'long');
  s.numeric = getOption(o, 'numeric', 'string', ['always', 'auto'], 'always');
  s.nf = new NumberFormat(s.locale.indexOf('-u-') < 0 && s.nu !== 'latn' ? s.locale + '-u-nu-' + s.nu : s.locale);
  SLOTS.set(rf, s);
  return rf;
  } finally { intlTz(10); }
}
var RelativeTimeFormatP = sealProto(RelativeTimeFormat);
function relParts(s, value, unit) {
  value = Number(value);
  unit = toStr(unit);
  if (value !== value || value === Infinity || value === -Infinity) throw new RangeError('Invalid number value');
  var u = unit;
  if (REL_UNITS.indexOf(u) < 0 && u.charAt(u.length - 1) === 's' && REL_UNITS.indexOf(u.slice(0, -1)) >= 0) u = u.slice(0, -1);
  if (REL_UNITS.indexOf(u) < 0) throw new RangeError('Invalid unit argument for format() \'' + unit + '\'');
  var e = relData(s.dataTag)[s.style + '-' + u];
  if (s.numeric === 'auto') {
    var key = value === 0 ? '0' : String(value);
    if (e[2][key] !== undefined) return [{ type: 'literal', value: e[2][key] }];
  }
  var past = value < 0 || (value === 0 && 1 / value < 0);
  var abs = past ? -value : value, ns = SLOTS.get(s.nf);
  var num = numberPartsOf(ns, numberMV(abs), false), f = formatDigits(ns, numberMV(abs));
  var cat = pluralCategory(s.locale, f.int + (f.frac ? '.' + f.frac : ''));
  var pat = byCategory(e[past ? 1 : 0], cat), at = pat.indexOf('#'), out = [];
  if (at > 0) out.push({ type: 'literal', value: pat.slice(0, at) });
  for (var i = 0; i < num.length; i++) out.push({ type: num[i].type, value: num[i].value, unit: u });
  if (at >= 0 && at < pat.length - 1) out.push({ type: 'literal', value: pat.slice(at + 1) });
  if (at < 0) return [{ type: 'literal', value: pat }];
  return out;
}
hide(RelativeTimeFormatP, 'format', function format(value, unit) {
  return partsString(relParts(slotsOf(this, 'RelativeTimeFormat', 'Intl.RelativeTimeFormat.prototype.format'), value, unit));
});
hide(RelativeTimeFormatP, 'formatToParts', function formatToParts(value, unit) {
  var parts = relParts(slotsOf(this, 'RelativeTimeFormat', 'Intl.RelativeTimeFormat.prototype.formatToParts'), value, unit), out = [];
  for (var i = 0; i < parts.length; i++) {
    var o = parts[i].unit !== undefined ? { type: parts[i].type, value: parts[i].value, unit: parts[i].unit } : { type: parts[i].type, value: parts[i].value };
    defineProperty(out, i, { value: o, writable: true, enumerable: true, configurable: true });
  }
  return out;
});
hide(RelativeTimeFormatP, 'resolvedOptions', function resolvedOptions() {
  var s = slotsOf(this, 'RelativeTimeFormat', 'Intl.RelativeTimeFormat.prototype.resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'style', s.style);
  dataProp(r, 'numeric', s.numeric);
  dataProp(r, 'numberingSystem', s.nu);
  return r;
});
tag(RelativeTimeFormatP, 'Intl.RelativeTimeFormat');

// ---- collation: the native comparison (intl.rs) with the locale's tailoring
function Collator() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  var nt = new.target === undefined ? Collator : new.target;
  var c = newIntl(nt, CollatorP), s = slotRec('Collator');
  var requested = localeList(arguments[0]), o = coerceOptions(arguments[1]);
  s.usage = getOption(o, 'usage', 'string', ['sort', 'search'], 'sort');
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var co = getOption(o, 'collation', 'string', null, undefined);
  if (co !== undefined && !RE_TYPE.test(co)) throw new RangeError('Invalid collation : ' + co);
  var kn = getOption(o, 'numeric', 'boolean', null, undefined);
  if (kn !== undefined) kn = String(kn);
  var kf = getOption(o, 'caseFirst', 'string', ['upper', 'lower', 'false'], undefined);
  var r = resolveLocale(collatorSupports, requested, { co: co === undefined ? undefined : co.toLowerCase(), kn: kn, kf: kf }, ['co', 'kf', 'kn'], function (key, loc) {
    if (key === 'co') {
      return [null].concat(localeCollations(loc));
    }
    if (key === 'kf') return loc.split('-')[0] === 'da' ? ['upper', 'false', 'lower'] : ['false', 'lower', 'upper'];
    return ['false', 'true'];
  });
  s.locale = r.locale;
  s.collation = r.co === null || r.co === undefined ? 'default' : r.co;
  s.numeric = r.kn === 'true';
  s.caseFirst = r.kf;
  var sens = getOption(o, 'sensitivity', 'string', ['base', 'accent', 'case', 'variant'], undefined);
  s.sensitivity = sens === undefined ? 'variant' : sens;
  s.ignorePunctuation = getOption(o, 'ignorePunctuation', 'boolean', null, r.dataLocale.split('-')[0] === 'th');
  var tagBase = baseTag(r.dataLocale), lang = tagBase.split('-')[0];
  var flags = { base: 0, accent: 1, case: 2, variant: 3 }[s.sensitivity];
  if (s.numeric) flags |= 4;
  if (s.ignorePunctuation) flags |= 8;
  if (s.caseFirst === 'upper') flags |= 16;
  if (lang === 'tr' || lang === 'az') flags |= 32;
  s.tag = tagBase;
  s.flags = flags;
  SLOTS.set(c, s);
  return c;
  } finally { intlTz(10); }
}
var CollatorP = sealProto(Collator);
function localeCollations(loc) {
  var lang = loc.split('-')[0], e = COLLATIONS.split(';');
  for (var i = 0; i < e.length; i++) if (e[i].split(':')[0] === lang) return e[i].split(':')[1].split(',');
  return ['emoji', 'eor'];
}
function allCollations() {
  var all = [];
  COLLATIONS.split(';').forEach(function (e) { e.split(':')[1].split(',').forEach(function (c) { if (all.indexOf(c) < 0) all.push(c); }); });
  if (all.indexOf('emoji') < 0) all.push('emoji', 'eor');
  return all.sort();
}
var NON_ASCII = /[^\u0000-\u007f]/;
// German phone book order: the umlauts as their two-letter spellings
function phonebook(x) { return x.replace(/[äöüÄÖÜ]/g, function (c) { return { 'ä': 'ae', 'ö': 'oe', 'ü': 'ue', 'Ä': 'Ae', 'Ö': 'Oe', 'Ü': 'Ue' }[c]; }); }
function collateStrings(s, a, b) {
  a = String(a);
  b = String(b);
  if (NON_ASCII.test(a)) a = a.normalize('NFC');
  if (NON_ASCII.test(b)) b = b.normalize('NFC');
  if (s.collation === 'phonebk' && s.tag.split('-')[0] === 'de') { a = phonebook(a); b = phonebook(b); }
  return intlCollate(a, b, s.tag, s.flags);
}
getter(CollatorP, 'compare', function () {
  var s = slotsOf(this, 'Collator', 'Intl.Collator.prototype.compare');
  if (!s.bound) s.bound = [(a, b) => collateStrings(s, a, b)][0];
  return s.bound;
});
hide(CollatorP, 'resolvedOptions', function resolvedOptions() {
  var s = slotsOf(this, 'Collator', 'Intl.Collator.prototype.resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'usage', s.usage);
  dataProp(r, 'sensitivity', s.sensitivity);
  dataProp(r, 'ignorePunctuation', s.ignorePunctuation);
  dataProp(r, 'collation', s.collation);
  dataProp(r, 'numeric', s.numeric);
  dataProp(r, 'caseFirst', s.caseFirst);
  return r;
});
tag(CollatorP, 'Intl.Collator');

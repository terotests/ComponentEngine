var LD = null;
function ld() {
  if (LD) return LD;
  var d = {};
  ['supplement', 'tags', 'num_strings', 'num_ints', 'names', 'pattern_ints', 'pattern_strings', 'currency_strings', 'currency_ints', 'currency_count',
    'plural_keys', 'plural_entries', 'plural_pairs', 'list_separators', 'tailor_locales'].forEach(function (n) { d[n] = intlTable(n); });
  // where each date pattern starts, six per locale
  d.patAt = [];
  for (var p = 0, pi = d.pattern_ints; p < pi.length; p += 1 + pi[p] * 3) d.patAt.push(p);
  d.keyId = create(null);
  for (var k = 0; k < d.plural_keys.length; k++) d.keyId[d.plural_keys[k]] = k;
  d.plurals = [];
  // the tags with a collation tailoring (UnicodeTailor), which a Collator
  // supports whether or not the formatting tables carry them
  d.tailored = [];
  for (var t = 0, tl = d.tailor_locales; t < tl.length; t += 3 + tl[t]) {
    var s = '';
    for (var c = 0; c < tl[t]; c++) s += String.fromCharCode(tl[t + 1 + c]);
    d.tailored.push(s);
  }
  LD = d;
  return d;
}
// The row of the tables a tag reads: the tag itself ("en-GB", "pt-BR"),
// language and region without the script, Traditional Chinese for zh-Hant,
// Norwegian Bokmål for no, the language; -1 when none is carried.
function localeIndex(tag) {
  var tags = ld().tags, want = baseTag(tag).toLowerCase(), i = tags.indexOf(want);
  if (i >= 0) return i;
  var parts = want.split('-'), lang = parts[0];
  if (lang === 'no' || lang === 'nn') lang = 'nb';
  if (lang === 'zh' && (parts.indexOf('hant') > 0 || parts.indexOf('tw') > 0 || parts.indexOf('hk') > 0 || parts.indexOf('mo') > 0)) return tags.indexOf('zh-tw');
  for (var k = 1; k < parts.length; k++) if (parts[k].length === 2 && tags.indexOf(lang + '-' + parts[k]) >= 0) return tags.indexOf(lang + '-' + parts[k]);
  return tags.indexOf(lang);
}
function collatorSupports(tag) {
  if (localeIndex(tag) >= 0) return true;
  var want = baseTag(tag).toLowerCase(), t = ld().tailored;
  return t.indexOf(want) >= 0 || t.indexOf(want.split('-')[0]) >= 0;
}
// the first requested tag there are tables for, without extensions, else en-US
function pickLocale(locales, supports) {
  var list = localeList(locales);
  for (var i = 0; i < list.length; i++) if ((supports || function (t) { return localeIndex(t) >= 0; })(list[i])) return baseTag(list[i]);
  return 'en-US';
}
function option(o, name, allowed, dflt) {
  var v = o[name];
  if (v === undefined) return dflt;
  v = typeof dflt === 'boolean' ? Boolean(v) : String(v);
  if (allowed && allowed.indexOf(v) < 0) throw new RangeError('Value ' + v + ' out of range for Intl options property ' + name);
  return v;
}
function numOption(o, name, min, max, dflt) {
  var v = o[name];
  if (v === undefined) return dflt;
  v = Number(v);
  if (v !== v || v < min || v > max) throw new RangeError(name + ' value is out of range.');
  return Math.floor(v);
}
function supportedLocalesOf(locales, supports, options) { return filterLocales(supports || function (l) { return localeIndex(l) >= 0; }, locales, options); }
function intlBrand(o, brand, what) { if (!isObject(o) || o.__intl !== brand) throw new TypeError('Method ' + what + ' called on incompatible receiver'); }
function str22(loc, k) { return ld().num_strings[loc * 22 + k]; }
function int5(loc, k) { return ld().num_ints[loc * 5 + k]; }
// the host-ICU supplement: 0 NaN, 1 H or HH, 2 AM|PM, 3 and 4 the short and
// medium date patterns, 5 the stand-alone month names
function sup(loc, k) { return ld().supplement[loc * 9 + k]; }

// ---- numbers: the digits as a decimal string, rounded half away from zero
// as ICU rounds them -- on the shortest representation of the double, so
// 1.005 to two places is 1.01, where toFixed answers 1.00
function decimalDigits(a) {
  var s = String(a), e = s.indexOf('e'), exp = 0;
  if (e >= 0) { exp = Number(s.slice(e + 1)); s = s.slice(0, e); }
  var dot = s.indexOf('.');
  var digits = dot < 0 ? s : s.slice(0, dot) + s.slice(dot + 1);
  var point = (dot < 0 ? s.length : dot) + exp;
  var lead = 0;
  while (lead < digits.length - 1 && digits.charAt(lead) === '0') lead++;
  return { d: digits.slice(lead), p: point - lead };
}
// keep `keep` digits of x (x.d, x.p): round, carry
function roundDigits(x, keep) {
  var d = x.d, p = x.p;
  if (keep < 0) return { d: '0', p: 1 };
  if (d.length <= keep) return x;
  var up = d.charCodeAt(keep) >= 53;
  d = d.slice(0, keep);
  if (up) {
    var i = d.length - 1;
    while (i >= 0 && d.charAt(i) === '9') i--;
    if (i < 0) { d = '1' + d.replace(/9/g, '0'); p++; }
    else d = d.slice(0, i) + String.fromCharCode(d.charCodeAt(i) + 1) + d.slice(i + 1).replace(/9/g, '0');
  }
  if (d === '') { d = '0'; p = 1; }
  return { d: d, p: p };
}
// ---- plural rules: CLDR's answers, keyed on just enough of the operands
// (LocalePlural.rgr says which)
function pluralKey(s) {
  var dot = s.indexOf('.'), i = Number(dot < 0 ? s : s.slice(0, dot)), f = dot < 0 ? '' : s.slice(dot + 1);
  if (!f) {
    if (i < 1001) return 's' + i;
    return 'b|' + (i % 100) + '|' + (i % 10) + '|' + (i % 1000000 === 0 ? 1 : 0);
  }
  return 'd|' + Math.min(i, 3) + '|' + Math.min(f.length, 3) + '|' + Math.min(Number(f), 3);
}
var PLURAL_NAMES = ['zero', 'one', 'two', 'few', 'many', 'other'];
function pluralTable(loc, ordinal) {
  var d = ld(), slot = loc * 2 + (ordinal ? 1 : 0);
  if (d.plurals[slot]) return d.plurals[slot];
  var e = d.plural_entries, off = e[slot * 3], cnt = e[slot * 3 + 1], map = create(null), cats = [PLURAL_NAMES[e[slot * 3 + 2]]];
  for (var j = 0; j < cnt; j++) {
    var cat = PLURAL_NAMES[d.plural_pairs[(off + j) * 2 + 1]];
    map[d.plural_pairs[(off + j) * 2]] = cat;
    if (cats.indexOf(cat) < 0) cats.push(cat);
  }
  cats.sort();
  if (cats.indexOf('other') >= 0) { cats.splice(cats.indexOf('other'), 1); cats.push('other'); }
  return (d.plurals[slot] = { map: map, fallback: PLURAL_NAMES[e[slot * 3 + 2]], categories: cats });
}
function pluralOf(loc, ordinal, digits) {
  var t = pluralTable(loc, ordinal), id = ld().keyId[pluralKey(digits)];
  return id !== undefined && t.map[id] ? t.map[id] : t.fallback;
}
function PluralRules(locales, options) {
  if (!(this instanceof PluralRules)) throw new TypeError("Constructor Intl.PluralRules requires 'new'");
  var o = optionsObject(options);
  var loc = pickLocale(locales);
  var type = option(o, 'type', ['cardinal', 'ordinal'], 'cardinal');
  var minF = numOption(o, 'minimumFractionDigits', 0, 100, undefined), maxF = numOption(o, 'maximumFractionDigits', 0, 100, undefined);
  if (minF === undefined && maxF === undefined) { minF = 0; maxF = 3; }
  else if (minF === undefined) minF = Math.min(0, maxF);
  else if (maxF === undefined) maxF = Math.max(3, minF);
  var r = { locale: loc, type: type, minimumIntegerDigits: numOption(o, 'minimumIntegerDigits', 1, 21, 1), minimumFractionDigits: minF, maximumFractionDigits: maxF };
  var minS = numOption(o, 'minimumSignificantDigits', 1, 21, undefined), maxS = numOption(o, 'maximumSignificantDigits', 1, 21, undefined);
  if (minS !== undefined || maxS !== undefined) { delete r.minimumFractionDigits; delete r.maximumFractionDigits; r.minimumSignificantDigits = minS || 1; r.maximumSignificantDigits = maxS || 21; }
  hide(this, '__intl', 'PluralRules');
  hide(this, '__loc', localeIndex(loc) < 0 ? 0 : localeIndex(loc));
  r.pluralCategories = pluralTable(this.__loc, type === 'ordinal').categories;
  r.roundingMode = 'halfExpand';
  hide(this, '__o', r);
}
hide(PluralRules.prototype, 'select', function select(n) {
  intlBrand(this, 'PluralRules', 'Intl.PluralRules.prototype.select');
  n = Number(n);
  if (n !== n || !isFinite(n)) return 'other';
  var o = this.__o, sd = o.maximumSignificantDigits !== undefined;
  var dg = formatDigits({ roundingType: sd ? 'significantDigits' : 'fractionDigits', minSD: o.minimumSignificantDigits, maxSD: o.maximumSignificantDigits,
    minFD: o.minimumFractionDigits, maxFD: o.maximumFractionDigits, minID: o.minimumIntegerDigits || 1, roundingMode: 'halfExpand', inc: 1 }, numberMV(Math.abs(n)));
  return pluralOf(this.__loc, o.type === 'ordinal', dg.int + (dg.frac ? '.' + dg.frac : ''));
});
hide(PluralRules.prototype, 'selectRange', function selectRange(a, b) {
  intlBrand(this, 'PluralRules', 'Intl.PluralRules.prototype.selectRange');
  if (a === undefined || b === undefined) throw new TypeError('start or end is undefined');
  return this.select(b);
});
hide(PluralRules.prototype, 'resolvedOptions', function resolvedOptions() { intlBrand(this, 'PluralRules', 'Intl.PluralRules.prototype.resolvedOptions'); var r = {}; for (var k in this.__o) r[k] = this.__o[k]; r.pluralCategories = this.__o.pluralCategories.slice(); return r; });

// ---- dates: six patterns per locale (numeric date, long date, full date,
// short time, time, date and time), each a list of fields and literals in
// the locale's order; the fields asked for are kept, with the literals that
// join them
var DT_FIELDS = ['weekday', 'era', 'year', 'month', 'day', 'hour', 'minute', 'second'];
var DT_CODE = [null, 'year', 'month', 'day', 'weekday', 'hour', 'minute', 'second', 'dayPeriod', 'era', 'timeZoneName'];
function pattern(loc, which) {
  var d = ld(), p = d.patAt[loc * 6 + which], pi = d.pattern_ints, out = [];
  for (var i = 0; i < pi[p]; i++) {
    var f = pi[p + 1 + i * 3];
    if (f === 0) { var lit = d.pattern_strings[pi[p + 2 + i * 3]]; if (lit) out.push({ lit: lit }); }
    else out.push({ f: DT_CODE[f], w: pi[p + 3 + i * 3] });
  }
  return out;
}
// the fields of `pat` that `keep` names, with the literal after each kept
// field that another kept field follows, and a closing literal that is
// letters (年, 日) or ends the pattern (Hungarian "1.")
function keepFields(pat, keep) {
  var out = [], pending = null, firstKept = -1;
  for (var i = 0; i < pat.length; i++) {
    var it = pat[i];
    if (it.lit !== undefined) { if (out.length && pending === null && out[out.length - 1].f) pending = { lit: it.lit, end: i === pat.length - 1 }; continue; }
    if (!keep(it.f)) continue;
    if (firstKept < 0) { firstKept = i; if (i > 0 && pat[i - 1].lit !== undefined && i === 1) out.push(pat[0]); }
    // fields dropped between: the literal after the field before, except
    // before a day period, which keeps its own (3 PM, not 3: PM)
    if (out.length && pending) out.push({ lit: it.f === 'dayPeriod' && pat[i - 1].lit !== undefined ? pat[i - 1].lit : pending.lit });
    pending = null;
    out.push(it);
  }
  if (pending && (pending.end || (!/\s/.test(pending.lit) && /[^\u0000-@]/.test(pending.lit)))) out.push({ lit: pending.lit });
  return out;
}
function DateTimeFormat(locales, options) {
  if (!(this instanceof DateTimeFormat) || this.__intl) return new DateTimeFormat(locales, options);
  var o = optionsObject(options);
  var loc = pickLocale(locales);
  var tz = o.timeZone === undefined ? undefined : String(o.timeZone);
  // a zone of the database (tz.rs), as it spells it; none: the local zone
  if (tz !== undefined) {
    var known = intlTz(0, tz);
    if (known === undefined) throw new RangeError('Invalid time zone specified: ' + tz);
    tz = known;
  } else tz = intlTz(2);
  var li = localeIndex(loc) < 0 ? 0 : localeIndex(loc);
  var r = { locale: loc, calendar: int5(li, 4) ? 'buddhist' : 'gregory', numberingSystem: 'latn', timeZone: tz };
  var vals = { weekday: ['narrow', 'short', 'long'], era: ['narrow', 'short', 'long'], year: ['2-digit', 'numeric'], month: ['2-digit', 'numeric', 'narrow', 'short', 'long'], day: ['2-digit', 'numeric'], hour: ['2-digit', 'numeric'], minute: ['2-digit', 'numeric'], second: ['2-digit', 'numeric'] };
  var hour12 = o.hour12 === undefined ? undefined : Boolean(o.hour12);
  var hc = option(o, 'hourCycle', ['h11', 'h12', 'h23', 'h24'], undefined);
  var any = false, f = {};
  for (var i = 0; i < DT_FIELDS.length; i++) { var k = DT_FIELDS[i]; var v = option(o, k, vals[k], undefined); if (v !== undefined) { f[k] = v; any = true; } }
  var tzn = option(o, 'timeZoneName', ['short', 'long', 'shortOffset', 'longOffset', 'shortGeneric', 'longGeneric'], undefined);
  if (tzn) any = true;
  var ds = option(o, 'dateStyle', ['full', 'long', 'medium', 'short'], undefined), ts = option(o, 'timeStyle', ['full', 'long', 'medium', 'short'], undefined);
  if ((ds || ts) && any) throw new TypeError("Can't set option " + (ds ? 'dateStyle' : 'timeStyle') + ' when ' + DT_FIELDS.filter(function (k) { return f[k]; }).concat(tzn ? ['timeZoneName'] : [])[0] + ' is used');
  var dflt = o.__dflt || 'date';
  if (!any && !ds && !ts) {
    if (dflt === 'date' || dflt === 'all') { f.year = 'numeric'; f.month = 'numeric'; f.day = 'numeric'; }
    if (dflt === 'time' || dflt === 'all') { f.hour = 'numeric'; f.minute = '2-digit'; f.second = '2-digit'; }
  }
  if (ds) {
    f.year = ds === 'short' ? '2-digit' : 'numeric'; f.month = ds === 'short' ? 'numeric' : ds === 'medium' ? 'short' : 'long'; f.day = 'numeric';
    if (ds === 'full') f.weekday = 'long';
  }
  if (ts) { f.hour = 'numeric'; f.minute = '2-digit'; if (ts !== 'short') f.second = '2-digit'; if (ts === 'long' || ts === 'full') tzn = ts === 'long' ? 'short' : 'long'; }
  var h12 = hour12 !== undefined ? hour12 : hc !== undefined ? (hc === 'h12' || hc === 'h11') : int5(li, 3) === 1;
  for (var q = 0; q < DT_FIELDS.length; q++) if (f[DT_FIELDS[q]]) r[DT_FIELDS[q]] = f[DT_FIELDS[q]];
  if (f.hour) { r.hourCycle = h12 ? (hc === 'h11' ? 'h11' : 'h12') : (hc === 'h24' ? 'h24' : 'h23'); r.hour12 = h12; }
  if (tzn) r.timeZoneName = tzn;
  if (ds) r.dateStyle = ds;
  if (ts) r.timeStyle = ts;
  // the plan: date fields from the long or numeric pattern, time fields from
  // the time pattern, joined as the date-and-time pattern joins them
  var hasDate = f.year || f.month || f.day, hasTime = f.hour || f.minute || f.second;
  var textMonth = f.month === 'long' || f.month === 'short' || f.month === 'narrow';
  var plan = [];
  if (ds === 'short' || ds === 'medium') {
    // dateStyle short and medium: the locale's own pattern
    var src = sup(li, ds === 'short' ? 3 : 4), re = /\{(y+|M+|d+)\}|[^{]+/g, m;
    var OPT = { y: 'numeric', yy: '2-digit', M: 'numeric', MM: '2-digit', MMM: 'short', d: 'numeric', dd: '2-digit' };
    while ((m = re.exec(src))) plan.push(m[1] ? { f: m[1].charAt(0) === 'y' ? 'year' : m[1].charAt(0) === 'M' ? 'month' : 'day', opt: OPT[m[1]] } : { lit: m[0] });
  } else if (hasDate || f.weekday) {
    var dp = pattern(li, textMonth ? (f.weekday ? 2 : 1) : 0);
    if (f.weekday && !textMonth) {
      // a weekday before a numeric date, joined as the full date joins it
      var full = pattern(li, 2), at = -1;
      for (var w = 0; w < full.length; w++) if (full[w].f === 'weekday') at = w;
      var wk = [{ f: 'weekday', w: 0 }], sep = at >= 0 && full[at + 1] && full[at + 1].lit !== undefined ? full[at + 1].lit : ' ';
      dp = at === full.length - 1 ? dp.concat([{ lit: sep === ' ' ? ' ' : sep }], wk) : wk.concat([{ lit: sep }], dp);
    }
    plan = keepFields(dp, function (k) { return !!f[k]; });
  }
  if (hasTime) {
    var tp = keepFields(pattern(li, f.second ? 4 : 3), function (k) { return k === 'dayPeriod' ? !!f.hour && h12 : !!f[k]; });
    var hasPeriod = false;
    for (var z = 0; z < tp.length; z++) if (tp[z].f === 'dayPeriod') hasPeriod = true;
    if (f.hour && h12 && !hasPeriod) tp.push({ lit: ' ' }, { f: 'dayPeriod', w: 0 });
    // the space next to the day period is ICU's U+202F where ICU has it
    // (formatToParts keeps it, format() writes a plain space as V8 does)
    for (var z = 0; z < tp.length; z++) if (tp[z].f === 'dayPeriod') {
      var nb = sup(li, 8).split('|')[f.minute ? 0 : 1], at = z > 0 && tp[z - 1].lit !== undefined ? z - 1 : tp[z + 1] && tp[z + 1].lit !== undefined ? z + 1 : -1;
      if (nb && at >= 0 && nb !== tp[at].lit && nb.replace(/\u202f/g, ' ') === tp[at].lit) tp[at] = { lit: nb };
    }
    if (plan.length) {
      var dt = pattern(li, 5), glue = ', ';
      for (var g = 1; g < dt.length; g++) if (dt[g].lit !== undefined && dt[g - 1].f && /year|month|day/.test(dt[g - 1].f) && dt[g + 1] && /hour|minute|second|dayPeriod/.test(dt[g + 1].f)) glue = dt[g].lit;
      // a written-out month joins its time as ICU's atTime pattern does
      // (English "May 5, 2024 at 3:04 PM", German "um")
      if (f.month === 'long' && sup(li, 7)) glue = sup(li, 7);
      // the date-and-time pattern's glue may repeat the date's closing
      // literal (Hungarian "05. 15:04", Bulgarian "г., 15:04")
      var last = plan[plan.length - 1];
      if (last.lit !== undefined && glue.indexOf(last.lit) === 0) glue = glue.slice(last.lit.length);
      plan.push({ lit: glue });
    }
    plan = plan.concat(tp);
  }
  if (tzn) plan.push({ lit: ' ' }, { f: 'timeZoneName', w: 0 });
  hide(this, '__intl', 'DateTimeFormat');
  hide(this, '__o', r);
  hide(this, '__loc', li);
  hide(this, '__plan', plan);
  hide(this, '__dfltHour', !!ts || (!any && !ds && (dflt === 'time' || dflt === 'all')));
}
// a zone's name: en-US's from the database (tz.rs), else its offset
// (GMT+2, GMT+02:00); UTC as ICU names it
function zoneName(o, li, t, off) {
  var st = o.timeZoneName, m = Math.round(off / 60000), a = m < 0 ? -m : m, sg = m < 0 ? '-' : '+';
  var hm = Math.floor(a / 60), mm = a % 60;
  var shortOff = 'GMT' + sg + hm + (mm ? ':' + padTo(mm, 2) : ''), longOff = 'GMT' + sg + padTo(hm, 2) + ':' + padTo(mm, 2);
  if (st === 'shortOffset') return shortOff;
  if (st === 'longOffset') return longOff;
  var en = /^en(-|$)/.test(o.locale);
  if (o.timeZone === 'UTC') return st === 'long' || st === 'longGeneric' ? (en ? 'Coordinated Universal Time' : longOff) : 'UTC';
  var nm = en ? intlTz(4, o.timeZone, t) : null;
  if (st === 'long' || st === 'longGeneric') return nm && nm[0] ? nm[0] : longOff;
  return nm && nm[1] ? nm[1] : shortOff;
}
function padTo(n, w) { var s = String(n); while (s.length < w) s = '0' + s; return s; }
function dateParts(dtf, date) {
  var t = date === undefined ? Date.now() : typeof date === 'number' ? date : DP.getTime.call(date instanceof Date ? date : new Date(date));
  if (t !== t) throw new RangeError('Invalid time value');
  // the fields of the time in the format's zone
  var o = dtf.__o, off = intlTz(1, o.timeZone, t), d = new Date(t + off), li = dtf.__loc, names = ld().names, base = li * 38;
  var Y = d.getUTCFullYear() + int5(li, 4), M = d.getUTCMonth(), D = d.getUTCDate(), W = d.getUTCDay(), h = d.getUTCHours(), mi = d.getUTCMinutes(), s = d.getUTCSeconds();
  var P = [], plan = dtf.__plan;
  for (var i = 0; i < plan.length; i++) {
    var it = plan[i], v;
    if (it.lit !== undefined) { if (P.length && P[P.length - 1].type === 'literal') P[P.length - 1].value += it.lit; else P.push({ type: 'literal', value: it.lit }); continue; }
    switch (it.f) {
      case 'year': v = (it.opt || o.year) === '2-digit' ? padTo(Y % 100, 2) : String(Y); break;
      case 'month':
        var mo = it.opt || o.month;
        // a month name with no day stands alone (Finnish tammikuu, not tammikuuta)
        if (mo === 'long') v = o.day || o.dateStyle ? names[base + M] : sup(li, 5).split('|')[M];
        else if (mo === 'short') v = names[base + 12 + M];
        else if (mo === 'narrow') v = names[base + M].charAt(0).toUpperCase();
        else v = padTo(M + 1, mo === '2-digit' ? 2 : it.w || 1);
        break;
      case 'day': v = padTo(D, (it.opt || o.day) === '2-digit' ? 2 : it.w || 1); break;
      // a long weekday with no date stands alone (Finnish tiistai, not tiistaina)
      case 'weekday': v = o.weekday === 'long' ? (o.day || o.month || o.year ? names[base + 24 + W] : sup(li, 6).split('|')[W]) : o.weekday === 'short' ? names[base + 31 + W] : names[base + 24 + W].charAt(0).toUpperCase(); break;
      case 'hour':
        var hh = h;
        if (o.hourCycle === 'h12') hh = (h + 11) % 12 + 1;
        else if (o.hourCycle === 'h11') hh = h % 12;
        else if (o.hourCycle === 'h24' && h === 0) hh = 24;
        // two digits when asked; the locale's own width in a default or
        // timeStyle time; else one, except a 24-hour time where the
        // locale's clock is 12-hour (en: 00:30)
        v = padTo(hh, o.hour === '2-digit' ? 2 : o.hour12 ? 1 : dtf.__dfltHour ? sup(li, 1).length : int5(li, 3) === 1 ? 2 : 1);
        break;
      case 'minute': v = padTo(mi, o.hour || o.minute === '2-digit' ? 2 : 1); break;
      case 'second': v = padTo(s, o.hour || o.minute || o.second === '2-digit' ? 2 : 1); break;
      case 'dayPeriod': v = sup(li, 2).split('|')[h < 12 ? 0 : 1]; break;
      case 'timeZoneName': v = zoneName(o, li, t, off); break;
      default: v = '';
    }
    P.push({ type: it.f, value: v });
  }
  return P;
}
hide(DateTimeFormat.prototype, 'formatToParts', function formatToParts(d) { intlBrand(this, 'DateTimeFormat', 'Intl.DateTimeFormat.prototype.formatToParts'); return dateParts(this, d); });
defineProperty(DateTimeFormat.prototype, 'format', { configurable: true, enumerable: false, get: function () {
  intlBrand(this, 'DateTimeFormat', 'get Intl.DateTimeFormat.prototype.format');
  var self = this;
  // as V8 does, a plain space where ICU puts U+202F (3:04 PM); the parts keep it
  if (!this.__f) hide(this, '__f', function (d) { return joinParts(dateParts(self, d)).replace(/\u202f/g, ' '); });
  return this.__f;
} });
hide(DateTimeFormat.prototype, 'formatRange', function formatRange(a, b) {
  intlBrand(this, 'DateTimeFormat', 'Intl.DateTimeFormat.prototype.formatRange');
  var x = this.format(a), y = this.format(b);
  return x === y ? x : x + ' – ' + y;
});
hide(DateTimeFormat.prototype, 'resolvedOptions', function resolvedOptions() { intlBrand(this, 'DateTimeFormat', 'Intl.DateTimeFormat.prototype.resolvedOptions'); var r = {}; for (var k in this.__o) r[k] = this.__o[k]; return r; });

// ---- collation: native (intl.rs), the levels the sensitivity asks for
function Collator(locales, options) {
  if (!(this instanceof Collator) || this.__intl) return new Collator(locales, options);
  var o = optionsObject(options);
  var list = localeList(locales), ext = '';
  for (var i = 0; i < list.length; i++) if (collatorSupports(list[i])) { ext = list[i]; break; }
  var loc = ext ? baseTag(ext) : 'en-US';
  var usage = option(o, 'usage', ['sort', 'search'], 'sort');
  var numeric = option(o, 'numeric', null, undefined), caseFirst = option(o, 'caseFirst', ['upper', 'lower', 'false'], undefined);
  var caseFirstOpt = caseFirst;
  // -u-kn and -u-kf in the tag, when the options do not say
  if (numeric === undefined) numeric = /-u(-[a-z0-9]{2,8})*-kn(-true)?(-|$)/.test(ext);
  if (caseFirst === undefined) { var kf = /-u(?:-[a-z0-9]{2,8})*-kf-(upper|lower|false)/.exec(ext); caseFirst = kf ? kf[1] : 'false'; }
  var r = {
    locale: loc, usage: usage, sensitivity: option(o, 'sensitivity', ['base', 'accent', 'case', 'variant'], 'variant'),
    ignorePunctuation: option(o, 'ignorePunctuation', null, loc.split('-')[0] === 'th'), collation: 'default', numeric: numeric, caseFirst: caseFirst
  };
  var flags = { base: 0, accent: 1, case: 2, variant: 3 }[r.sensitivity];
  if (r.numeric) flags |= 4;
  if (r.ignorePunctuation) flags |= 8;
  // Danish sorts capitals first unless told otherwise
  if (r.caseFirst === 'upper' || (r.caseFirst === 'false' && caseFirstOpt === undefined && loc.split('-')[0] === 'da')) flags |= 16;
  if (loc.split('-')[0] === 'tr' || loc.split('-')[0] === 'az') flags |= 32;
  hide(this, '__intl', 'Collator');
  hide(this, '__o', r);
  hide(this, '__flags', flags);
}
defineProperty(Collator.prototype, 'compare', { configurable: true, enumerable: false, get: function () {
  intlBrand(this, 'Collator', 'get Intl.Collator.prototype.compare');
  var tag = this.__o.locale, flags = this.__flags;
  if (!this.__f) hide(this, '__f', function (a, b) { return intlCollate(String(a), String(b), tag, flags); });
  return this.__f;
} });
hide(Collator.prototype, 'resolvedOptions', function resolvedOptions() { intlBrand(this, 'Collator', 'Intl.Collator.prototype.resolvedOptions'); var r = {}; for (var k in this.__o) r[k] = this.__o[k]; return r; });

// ---- relative times (English words, the locale's numbers)
var REL_UNITS = ['year', 'quarter', 'month', 'week', 'day', 'hour', 'minute', 'second'];
function RelativeTimeFormat(locales, options) {
  if (!(this instanceof RelativeTimeFormat)) throw new TypeError("Constructor Intl.RelativeTimeFormat requires 'new'");
  var o = optionsObject(options);
  hide(this, '__intl', 'RelativeTimeFormat');
  hide(this, '__o', { locale: pickLocale(locales), style: option(o, 'style', ['long', 'short', 'narrow'], 'long'), numeric: option(o, 'numeric', ['always', 'auto'], 'always'), numberingSystem: 'latn' });
}
hide(RelativeTimeFormat.prototype, 'format', function format(v, unit) {
  intlBrand(this, 'RelativeTimeFormat', 'Intl.RelativeTimeFormat.prototype.format');
  v = Number(v);
  var u = String(unit).replace(/s$/, '');
  if (REL_UNITS.indexOf(u) < 0) throw new RangeError('Invalid unit argument for format() \'' + unit + '\'');
  if (this.__o.numeric === 'auto') {
    if (u === 'day' && v === 0) return 'today';
    if (u === 'day' && v === 1) return 'tomorrow';
    if (u === 'day' && v === -1) return 'yesterday';
    if (v === 0) return u === 'second' ? 'now' : 'this ' + u;
    if (v === 1 && u !== 'hour' && u !== 'minute' && u !== 'second') return 'next ' + u;
    if (v === -1 && u !== 'hour' && u !== 'minute' && u !== 'second') return 'last ' + u;
  }
  var a = Math.abs(v), n = new NumberFormat(this.__o.locale).format(a) + ' ' + u + (a === 1 ? '' : 's');
  return v < 0 || (v === 0 && 1 / v < 0) ? n + ' ago' : 'in ' + n;
});
hide(RelativeTimeFormat.prototype, 'resolvedOptions', function resolvedOptions() { var r = {}; for (var k in this.__o) r[k] = this.__o[k]; return r; });

// ---- lists: the locale's (pair, middle, end) separators
function ListFormat(locales, options) {
  if (!(this instanceof ListFormat)) throw new TypeError("Constructor Intl.ListFormat requires 'new'");
  var o = optionsObject(options);
  var loc = pickLocale(locales);
  hide(this, '__intl', 'ListFormat');
  hide(this, '__o', { locale: loc, type: option(o, 'type', ['conjunction', 'disjunction', 'unit'], 'conjunction'), style: option(o, 'style', ['long', 'short', 'narrow'], 'long') });
  hide(this, '__loc', localeIndex(loc) < 0 ? 0 : localeIndex(loc));
}
function listParts(lf, list) {
  var items = [];
  if (list !== undefined) for (var x of list) { if (typeof x !== 'string') throw new TypeError('Iterable yielded ' + String(x) + ' which is not a string'); items.push(x); }
  var o = lf.__o, seps = ld().list_separators, b = lf.__loc * 6 + (o.type === 'disjunction' ? 3 : 0), en = lf.__loc < 2;
  var pair = seps[b], mid = seps[b + 1], end = seps[b + 2];
  if (o.type === 'unit') { pair = mid = end = o.style === 'narrow' ? ' ' : ', '; if (o.style === 'long' && en) { pair = ', '; } }
  else if (o.type === 'conjunction' && en && o.style !== 'long') { pair = o.style === 'short' ? ' & ' : ', '; end = o.style === 'short' ? ', & ' : ', '; }
  var P = [];
  for (var i = 0; i < items.length; i++) {
    if (i) P.push({ type: 'literal', value: items.length === 2 ? pair : i === items.length - 1 ? end : mid });
    P.push({ type: 'element', value: items[i] });
  }
  return P;
}
hide(ListFormat.prototype, 'format', function format(list) { intlBrand(this, 'ListFormat', 'Intl.ListFormat.prototype.format'); return joinParts(listParts(this, list)); });
hide(ListFormat.prototype, 'formatToParts', function formatToParts(list) { intlBrand(this, 'ListFormat', 'Intl.ListFormat.prototype.formatToParts'); return listParts(this, list); });
hide(ListFormat.prototype, 'resolvedOptions', function resolvedOptions() { var r = {}; for (var k in this.__o) r[k] = this.__o[k]; return r; });


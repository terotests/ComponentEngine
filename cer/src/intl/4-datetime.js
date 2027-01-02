// ---- Intl.DateTimeFormat per ECMA-402, over CLDR's calendars
// (1-datedata.js): skeletons matched against availableFormats the way
// ICU's DateTimePatternGenerator does, interval formats for formatRange,
// the calendars of Temporal for dates that are not Gregorian.
var DTF_CALENDARS = ['buddhist', 'chinese', 'coptic', 'dangi', 'ethioaa', 'ethiopic', 'gregory', 'hebrew', 'indian', 'islamic-civil', 'islamic-tbla',
  'islamic-umalqura', 'iso8601', 'japanese', 'persian', 'roc'];
var CAL_ALIAS = { islamicc: 'islamic-civil', 'ethiopic-amete-alem': 'ethioaa', gregorian: 'gregory' };
var DT_OPTIONS = [
  ['weekday', ['narrow', 'short', 'long']], ['era', ['narrow', 'short', 'long']], ['year', ['2-digit', 'numeric']],
  ['month', ['2-digit', 'numeric', 'narrow', 'short', 'long']], ['day', ['2-digit', 'numeric']], ['dayPeriod', ['narrow', 'short', 'long']],
  ['hour', ['2-digit', 'numeric']], ['minute', ['2-digit', 'numeric']], ['second', ['2-digit', 'numeric']], ['fractionalSecondDigits', null],
  ['timeZoneName', ['short', 'long', 'shortOffset', 'longOffset', 'shortGeneric', 'longGeneric']]];
var DT_FIELDS = ['weekday', 'era', 'year', 'month', 'day', 'dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits', 'timeZoneName'];
var DT_DATE_FIELDS = ['weekday', 'year', 'month', 'day'];
var DT_TIME_FIELDS = ['dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'];
var STYLES = ['full', 'long', 'medium', 'short'];

// ---- data
var DATE_CACHE = create(null);
function dateTag(tag) { return dataTag(DATE_LOCALES, tag) || 'en'; }
function gregData(t) {
  var d = DATE_CACHE[t];
  if (!d) d = DATE_CACHE[t] = JSON.parse(DATE_LOCALES[t]);
  return d;
}
// the locale's names and patterns for a calendar
function calendarData(t, cal) {
  var key = t + '|' + cal, d = DATE_CACHE[key];
  if (d) return d;
  var g = gregData(t), c = CAL_SAME[cal] || cal, table = DATE_CALS[c], own = null;
  if (table) {
    var lang = t.split('-')[0];
    var src = table[t] !== undefined ? table[t] : table[lang] !== undefined ? table[lang] : table.en;
    own = JSON.parse(src);
  }
  d = { M: g.M, D: g.D, P: g.P, E: g.E, df: g.df, tf: g.tf, dt: g.dt, at: g.at, af: g.af, itv: g.itv, tz: g.tz, rules: g.rules, mp: null, cy: null };
  if (own) {
    if (own.M) d.M = own.M;
    d.E = cal === 'ethioaa' ? own.Eaa || own.E : own.E || null;
    if (own.df) d.df = own.df;
    if (own.dt) d.dt = own.dt;
    if (own.at) d.at = own.at;
    if (own.af) {
      // the calendar's own date skeletons, the Gregorian ones for time
      var af = create(null), k;
      for (k in g.af) if (!/[GyYuUr]/.test(k) || own.af[k] !== undefined) af[k] = g.af[k];
      for (k in own.af) af[k] = own.af[k];
      d.af = af;
    }
    if (own.itv) { var it = create(null), j; for (j in g.itv) it[j] = g.itv[j]; for (j in own.itv) it[j] = own.itv[j]; d.itv = it; }
    d.mp = own.mp || null;
    d.cy = own.cy || null;
  }
  DATE_CACHE[key] = d;
  return d;
}
// the preferred hour cycles of a locale: [default, 12-hour, 24-hour]
var HC_CACHE = create(null), CALD_CACHE = create(null), DTF_PATTERNS = create(null);
function hourCycles(loc) {
  return HC_CACHE[loc] || (HC_CACHE[loc] = hourCyclesOf(loc));
}
function hourCyclesOf(loc) {
  var r = parseLocale(loc), t = info().time;
  var lk = r ? addLikely({ lang: r.lang, script: r.script, region: r.region }) : null, region = r && r.region ? r.region : lk ? lk.region : '001';
  var c = r ? t[r.lang + '-' + region] : undefined;
  if (c === undefined) c = t[region];
  if (c === undefined) c = t['001'];
  var dflt = { h: 'h12', H: 'h23', K: 'h11', k: 'h24' }[c.charAt(0)];
  return [dflt, region === 'JP' ? 'h11' : 'h12', 'h23'];
}
function defaultCalendar(loc) {
  return CALD_CACHE[loc] || (CALD_CACHE[loc] = defaultCalendarOf(loc));
}
function defaultCalendarOf(loc) {
  var r = parseLocale(loc), t = info().cal;
  var lk = r ? addLikely({ lang: r.lang, script: r.script, region: r.region }) : null, region = r && r.region ? r.region : lk ? lk.region : '001';
  var list = (t[region] !== undefined ? t[region] : t['001']).split(',');
  for (var i = 0; i < list.length; i++) if (DTF_CALENDARS.indexOf(list[i]) >= 0) return list[i];
  return 'gregory';
}

// ---- patterns: tokens of fields { f: letter, n: width } and literals { lit }
var PATTERN_CACHE = create(null);
function parsePattern(p) {
  var c = PATTERN_CACHE[p];
  if (c) return c;
  var out = [], lit = '', i = 0;
  while (i < p.length) {
    var ch = p.charAt(i);
    if (ch === "'") {
      if (p.charAt(i + 1) === "'") { lit += "'"; i += 2; continue; }
      var e = p.indexOf("'", i + 1);
      while (e >= 0 && p.charAt(e + 1) === "'") { e = p.indexOf("'", e + 2); }
      var q = p.slice(i + 1, e < 0 ? p.length : e).replace(/''/g, "'");
      lit += q;
      i = e < 0 ? p.length : e + 1;
      continue;
    }
    if ((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z')) {
      if (lit) { out.push({ lit: lit }); lit = ''; }
      var n = 1;
      while (p.charAt(i + n) === ch) n++;
      out.push({ f: ch, n: n });
      i += n;
      continue;
    }
    lit += ch;
    i++;
  }
  if (lit) out.push({ lit: lit });
  PATTERN_CACHE[p] = out;
  return out;
}
var FIELD_TYPE = { G: 'G', y: 'y', Y: 'y', u: 'y', r: 'y', U: 'y', M: 'M', L: 'M', E: 'E', c: 'E', e: 'E', d: 'd', a: 'a', b: 'a', B: 'B',
  h: 'h', H: 'h', K: 'h', k: 'h', j: 'h', m: 'm', s: 's', S: 'S', z: 'z', v: 'z', V: 'z', O: 'z', Z: 'z', x: 'z', X: 'z' };
var DATE_TYPES = 'GyMEd', TIME_TYPES = 'aBhmsSz';
function skeletonFields(sk) {
  var out = create(null), toks = parsePattern(sk);
  // a cyclic year (U) answers no request for a numeric year
  for (var i = 0; i < toks.length; i++) if (toks[i].f) { var t = toks[i].f === 'U' ? 'U' : FIELD_TYPE[toks[i].f]; if (t && t !== 'a') out[t] = toks[i]; }
  return out;
}
// the requested skeleton of the format options
function requestSkeleton(f, hc) {
  var r = create(null);
  if (f.era) r.G = { f: 'G', n: f.era === 'long' ? 4 : f.era === 'narrow' ? 5 : 1 };
  if (f.year) r.y = { f: 'y', n: f.year === '2-digit' ? 2 : 1 };
  if (f.month) r.M = { f: 'M', n: { numeric: 1, '2-digit': 2, short: 3, long: 4, narrow: 5 }[f.month] };
  if (f.weekday) r.E = { f: 'E', n: f.weekday === 'long' ? 4 : f.weekday === 'narrow' ? 5 : 1 };
  if (f.day) r.d = { f: 'd', n: f.day === '2-digit' ? 2 : 1 };
  if (f.hour) r.h = { f: hc === 'h11' || hc === 'h12' ? 'h' : 'H', n: f.hour === '2-digit' ? 2 : 1 };
  if (f.dayPeriod && (!f.hour || hc === 'h11' || hc === 'h12')) r.B = { f: 'B', n: f.dayPeriod === 'long' ? 4 : f.dayPeriod === 'narrow' ? 5 : 1 };
  if (f.minute) r.m = { f: 'm', n: f.minute === '2-digit' ? 2 : 1 };
  if (f.second) r.s = { f: 's', n: f.second === '2-digit' ? 2 : 1 };
  if (f.fractionalSecondDigits) r.S = { f: 'S', n: f.fractionalSecondDigits };
  if (f.timeZoneName) r.z = { short: { f: 'z', n: 1 }, long: { f: 'z', n: 4 }, shortOffset: { f: 'O', n: 1 }, longOffset: { f: 'O', n: 4 },
    shortGeneric: { f: 'v', n: 1 }, longGeneric: { f: 'v', n: 4 } }[f.timeZoneName];
  return r;
}
var MISSING = 4096;
function skeletonDistance(req, cand) {
  var d = 0, t;
  for (t in cand) if (!req[t]) return Infinity;
  for (t in req) {
    var a = req[t], b = cand[t];
    if (!b) { d += MISSING; continue; }
    if (t === 'h') { if ((a.f === 'h' || a.f === 'K') !== (b.f === 'h' || b.f === 'K')) d += 1024; continue; }
    if (t === 'S' || t === 'z') continue;
    if ((a.n >= 3) !== (b.n >= 3)) d += 256;
    else d += Math.abs(a.n - b.n);
  }
  return d;
}
function bestSkeleton(cd, req) {
  var best = null, bestD = Infinity;
  for (var k in cd.af) {
    var dist = skeletonDistance(req, skeletonFields(k));
    if (dist < bestD) { bestD = dist; best = k; }
  }
  return { key: best, dist: bestD };
}
function subset(req, types) {
  var out = create(null), any = false;
  for (var t in req) if (types.indexOf(t) >= 0) { out[t] = req[t]; any = true; }
  return any ? out : null;
}
// the pattern's fields at the requested widths, the hour at the hour cycle
// skel: the fields of the matched skeleton; a numeric field keeps the
// pattern's width where the skeleton's is the one asked for (ICU's
// adjustFieldTypes: en-GB's yMd is dd/MM/y)
function adjustPattern(toks, req, hc, skel) {
  var out = [];
  for (var i = 0; i < toks.length; i++) {
    var t = toks[i];
    if (!t.f) { out.push(t); continue; }
    var type = FIELD_TYPE[t.f], r = req[type === 'a' ? 'B' : type], f = t.f, n = t.n;
    if (type === 'h') {
      f = hc === 'h11' ? 'K' : hc === 'h12' ? 'h' : hc === 'h24' ? 'k' : 'H';
      if (r) n = Math.max(n, r.n);
    } else if (type === 'a') {
      if (req.B) { f = 'B'; n = req.B.n; }
    } else if (r) {
      if (type === 'm' || type === 's') n = Math.max(n, r.n);
      else if (type === 'z') { f = r.f; n = r.n; }
      // a month the pattern spells out stays spelled out (Hebrew's never is numeric)
      else if ((type === 'M' || type === 'd' || type === 'y') && skel && skel[type] && skel[type].n === r.n && n < 3 && r.n < 3) { /* as the pattern has it */ }
      else if (type === 'M') { if ((n >= 3) === (r.n >= 3)) n = r.n; }
      else if (type === 'E' || type === 'G' || type === 'd' || type === 'B') n = r.n;
      else if (type === 'y' && f === 'y') n = r.n;
    }
    out.push({ f: f, n: n });
  }
  return out;
}
function glueIndex(req) {
  if (req.M && req.M.n >= 4) return req.E ? 0 : 1;
  if (req.M && req.M.n === 3) return 2;
  return 3;
}
function gluePatterns(glue, date, time) {
  var g = parsePattern(glue), out = [];
  for (var i = 0; i < g.length; i++) {
    if (g[i].f) { out.push(g[i]); continue; }
    var parts = g[i].lit.split(/(\{[01]\})/);
    for (var j = 0; j < parts.length; j++) {
      if (parts[j] === '{0}') out = out.concat(time);
      else if (parts[j] === '{1}') out = out.concat(date);
      else if (parts[j]) out.push({ lit: parts[j] });
    }
  }
  return out;
}
// the best pattern of the locale for the requested fields: [tokens, skeleton key]
function patternFor(cd, req, hc, dec) {
  var m = bestSkeleton(cd, req), toks, key = m.key, split = null;
  if (m.dist >= MISSING) {
    var dr = subset(req, DATE_TYPES), tr = subset(req, TIME_TYPES);
    if (dr && tr) {
      var dm = bestSkeleton(cd, dr), tm = bestSkeleton(cd, tr);
      var dt = dm.key !== null ? adjustPattern(parsePattern(cd.af[dm.key]), dr, hc, skeletonFields(dm.key)) : plainFields(dr, hc);
      var tt = tm.key !== null ? adjustPattern(parsePattern(cd.af[tm.key]), tr, hc, skeletonFields(tm.key)) : plainFields(tr, hc);
      toks = gluePatterns(cd.dt[glueIndex(dr)], dt, tt);
      key = null;
      split = { date: dt, time: tt, glue: cd.dt[glueIndex(dr)], tkey: tm.key };
    }
  }
  if (!toks) toks = key !== null ? adjustPattern(parsePattern(cd.af[key]), req, hc, skeletonFields(key)) : plainFields(req, hc);
  // fields no pattern carries: fractional seconds after the seconds, the rest appended
  var have = create(null);
  for (var i = 0; i < toks.length; i++) if (toks[i].f) have[FIELD_TYPE[toks[i].f] === 'a' && toks[i].f === 'B' ? 'B' : FIELD_TYPE[toks[i].f]] = true;
  if (req.S && !have.S) {
    var at = -1;
    for (var j = 0; j < toks.length; j++) if (toks[j].f === 's') at = j;
    if (at >= 0) toks = toks.slice(0, at + 1).concat([{ lit: dec }, { f: 'S', n: req.S.n }], toks.slice(at + 1));
    else toks = toks.concat(toks.length ? [{ lit: ' ' }] : [], [{ f: 'S', n: req.S.n }]);
  }
  var order = ['E', 'G', 'y', 'M', 'd', 'B', 'h', 'm', 's', 'z'];
  for (var o = 0; o < order.length; o++) {
    var ty = order[o];
    if (!req[ty] || have[ty]) continue;
    var tk = ty === 'h' ? { f: hc === 'h11' ? 'K' : hc === 'h12' ? 'h' : hc === 'h24' ? 'k' : 'H', n: req.h.n } : { f: req[ty].f, n: req[ty].n };
    if (ty === 'E') toks = [tk, { lit: ', ' }].concat(toks);
    else toks = toks.concat(toks.length ? [{ lit: ' ' }] : [], [tk]);
  }
  if (split && req.S) split = null;
  return [toks, key, split];
}
// a style pattern at the hour cycle: ICU regenerates it from its skeleton
function stylePattern(cd, pat, hc, dec) {
  var toks = parsePattern(pat), hour = null;
  for (var i = 0; i < toks.length; i++) if (toks[i].f && FIELD_TYPE[toks[i].f] === 'h') hour = toks[i].f;
  if (!hour) return toks;
  var want12 = hc === 'h11' || hc === 'h12', is12 = hour === 'h' || hour === 'K';
  if (want12 === is12) return adjustPattern(toks, create(null), hc);
  var req = create(null);
  for (var j = 0; j < toks.length; j++) {
    var t = toks[j];
    if (!t.f) continue;
    var ty = FIELD_TYPE[t.f];
    if (ty === 'a' || ty === 'B') continue;
    req[ty] = ty === 'h' ? { f: want12 ? 'h' : 'H', n: 1 } : { f: t.f, n: t.n };
  }
  return patternFor(cd, req, hc, dec)[0];
}
function patternString(toks) {
  var s = '';
  for (var i = 0; i < toks.length; i++) {
    var t = toks[i];
    if (t.f) { for (var k = 0; k < t.n; k++) s += t.f; }
    else s += /[A-Za-z']/.test(t.lit) ? "'" + t.lit.replace(/'/g, "''") + "'" : t.lit;
  }
  return s;
}

// ---- time zones
function offsetZone(s) {
  // ±HH, ±HHMM, ±HH:MM as "+HH:MM"; undefined when s is not one
  var m = /^([+-])([01][0-9]|2[0-3])(?::?([0-5][0-9]))?$/.exec(s);
  if (!m) return undefined;
  var mins = Number(m[2]) * 60 + (m[3] ? Number(m[3]) : 0), neg = m[1] !== '+' && mins !== 0;
  var h = Math.floor(mins / 60), mm = mins % 60;
  return (neg ? '-' : '+') + (h < 10 ? '0' : '') + h + ':' + (mm < 10 ? '0' : '') + mm;
}
function zoneOffsetMs(tz, t) {
  if (tz.charAt(0) === '+' || tz.charAt(0) === '-') {
    var v = (Number(tz.slice(1, 3)) * 60 + Number(tz.slice(4, 6))) * 60000;
    return tz.charAt(0) === '-' ? -v : v;
  }
  return intlTz(1, tz, t);
}
function gmtText(cd, off, long) {
  if (off === 0) return cd.tz[0].replace('{0}', '');
  var neg = off < 0, a = Math.abs(off), h = Math.floor(a / 3600000), m = Math.floor(a % 3600000 / 60000);
  var pats = cd.tz[2].split(';'), p = neg ? pats[1] : pats[0], s;
  if (long) s = p.replace('HH', (h < 10 ? '0' : '') + h).replace('mm', (m < 10 ? '0' : '') + m);
  else {
    s = p.replace(/HH|H/, String(h));
    s = m ? s.replace('mm', (m < 10 ? '0' : '') + m) : s.replace(/[:.]?mm/, '');
  }
  return cd.tz[0].replace('{0}', s);
}
var UTC_ZONES = ['UTC', 'Etc/UTC', 'Etc/UCT', 'UCT', 'Etc/Universal', 'Universal', 'Etc/Zulu', 'Zulu'];
function zoneText(s, cd, f, n, t, off) {
  if (f === 'O') return gmtText(cd, off, n >= 4);
  var tz = s.timeZone, lang = s.dataTag.split('-')[0];
  if (UTC_ZONES.indexOf(tz) >= 0 && (n < 4 || f === 'v')) return 'UTC';
  if (tz.charAt(0) === '+' || tz.charAt(0) === '-' || lang !== 'en') return gmtText(cd, off, !(f === 'z' && n < 4) && !(f === 'v' && n < 4));
  var names = intlTz(4, tz, t);
  if (!names) return gmtText(cd, off, n >= 4);
  var long = names[0], short = names[1];
  if (f === 'v') {
    if (n >= 4) return /GMT/.test(long) ? long : long.replace(/ (Standard|Daylight|Summer) Time$/, ' Time');
    return /^[A-Z][SD]T$/.test(short) ? short.charAt(0) + 'T' : /^[A-Z]{2}[SD]T$/.test(short) ? short.slice(0, 2) + 'T' : short;
  }
  return n >= 4 ? long : short;
}

// ---- constructor
function DateTimeFormat() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  var nt = new.target, proto = nt === undefined ? DateTimeFormatP : nt.prototype;
  if (!isObject(proto)) proto = DateTimeFormatP;
  var dtf = create(proto);
  SLOTS.set(dtf, createDateTimeFormat(arguments[0], arguments[1], 'any', 'date', undefined));
  if (nt === undefined && ordinaryHasInstance(DateTimeFormat, this)) {
    defineProperty(this, FALLBACK, { value: dtf, writable: false, enumerable: false, configurable: false });
    return this;
  }
  return dtf;
  } finally { intlTz(10); }
}
var DateTimeFormatP = DateTimeFormat.prototype;
defineProperty(DateTimeFormat, 'prototype', { writable: false, enumerable: false, configurable: false });
var ALLOWED_CACHE = create(null);
function calAllowed(key, loc) {
  var ck = key + ':' + loc;
  return ALLOWED_CACHE[ck] || (ALLOWED_CACHE[ck] = calAllowedOf(key, loc));
}
function calAllowedOf(key, loc) {
  if (key === 'ca') { var d = defaultCalendar(loc), list = [d]; for (var i = 0; i < DTF_CALENDARS.length; i++) if (DTF_CALENDARS[i] !== d) list.push(DTF_CALENDARS[i]); return list; }
  if (key === 'hc') return [null, 'h11', 'h12', 'h23', 'h24'];
  return nuAllowed(key, loc);
}
function canonCalendar(c) { c = c.toLowerCase(); return CAL_ALIAS[c] || c; }
// CreateDateTimeFormat; zoneOverride: Temporal.ZonedDateTime's own zone
function createDateTimeFormat(locales, options, required, defaults, zoneOverride) {
  var s = slotRec('DateTimeFormat');
  var requested = localeList(locales), o = coerceOptions(options);
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var ca = getOption(o, 'calendar', 'string', null, undefined);
  if (ca !== undefined && !RE_TYPE.test(ca)) throw new RangeError('Invalid calendar : ' + ca);
  var nu = getOption(o, 'numberingSystem', 'string', null, undefined);
  if (nu !== undefined && !RE_TYPE.test(nu)) throw new RangeError('Invalid numberingSystem : ' + nu);
  var hour12 = getOption(o, 'hour12', 'boolean', null, undefined);
  var hourCycle = getOption(o, 'hourCycle', 'string', ['h11', 'h12', 'h23', 'h24'], undefined);
  if (hour12 !== undefined) hourCycle = null;
  var r = resolveLocale(numHas, requested, { ca: ca === undefined ? undefined : canonCalendar(ca), nu: nu === undefined ? undefined : nu.toLowerCase(), hc: hourCycle }, ['ca', 'hc', 'nu'], calAllowed);
  s.locale = r.locale;
  s.calendar = r.ca;
  s.nu = r.nu;
  s.dataTag = dateTag(r.dataLocale);
  var tz = o.timeZone;
  if (tz === undefined) tz = zoneOverride !== undefined ? zoneOverride : intlTz(2);
  else {
    if (zoneOverride !== undefined) throw new TypeError('timeZone option not allowed for Temporal.ZonedDateTime.prototype.toLocaleString');
    tz = toStr(tz);
  }
  var off = offsetZone(tz);
  if (off !== undefined) tz = off;
  else {
    var sp = intlTz(8, tz);
    if (!sp) throw new RangeError('Invalid time zone specified: ' + tz);
    tz = sp;
  }
  s.timeZone = tz;
  var f = create(null), user = create(null), explicit = false;
  for (var i = 0; i < DT_OPTIONS.length; i++) {
    var name = DT_OPTIONS[i][0], v;
    if (name === 'fractionalSecondDigits') v = defaultNumberOption(o.fractionalSecondDigits, 1, 3, undefined);
    else v = getOption(o, name, 'string', DT_OPTIONS[i][1], undefined);
    f[name] = v;
    user[name] = v;
    if (v !== undefined) explicit = true;
  }
  s.userOptions = user;
  getOption(o, 'formatMatcher', 'string', ['basic', 'best fit'], 'best fit');
  var dateStyle = getOption(o, 'dateStyle', 'string', STYLES, undefined), timeStyle = getOption(o, 'timeStyle', 'string', STYLES, undefined);
  s.dateStyle = dateStyle;
  s.timeStyle = timeStyle;
  var hcs = hourCycles(r.dataLocale), hc;
  if (hour12 === true) hc = hcs[1];
  else if (hour12 === false) hc = hcs[2];
  else hc = r.hc || hcs[0];
  s.hcChoice = hc;
  s.hour12Option = hour12;
  s.required = required;
  s.defaults = defaults;
  if (dateStyle !== undefined || timeStyle !== undefined) {
    if (explicit) throw new TypeError('Can\'t set option ' + firstExplicit(f) + ' when ' + (dateStyle !== undefined ? 'dateStyle' : 'timeStyle') + ' is used');
    if (required === 'date' && timeStyle !== undefined) throw new TypeError('Invalid option : timeStyle');
    if (required === 'time' && dateStyle !== undefined) throw new TypeError('Invalid option : dateStyle');
  } else {
    var need = true, k;
    if (required === 'date' || required === 'any') for (k = 0; k < DT_DATE_FIELDS.length; k++) if (f[DT_DATE_FIELDS[k]] !== undefined) need = false;
    if (required === 'time' || required === 'any') for (k = 0; k < DT_TIME_FIELDS.length; k++) if (f[DT_TIME_FIELDS[k]] !== undefined) need = false;
    if (need && (defaults === 'date' || defaults === 'all')) { f.year = 'numeric'; f.month = 'numeric'; f.day = 'numeric'; }
    if (need && (defaults === 'time' || defaults === 'all')) { f.hour = 'numeric'; f.minute = 'numeric'; f.second = 'numeric'; }
    // a Temporal.ZonedDateTime shows its zone
    if (zoneOverride !== undefined && f.timeZoneName === undefined) f.timeZoneName = 'short';
  }
  s.options = f;
  s.cache = create(null);
  var main = dtfPattern(s, 'main');
  if (main.hour) s.hourCycle = hc;
  return s;
}
function firstExplicit(f) { for (var i = 0; i < DT_FIELDS.length; i++) if (f[DT_FIELDS[i]] !== undefined) return DT_FIELDS[i]; return ''; }
function dtfCal(s) { return calendarData(s.dataTag, s.calendar === 'iso8601' ? 'gregory' : s.calendar); }
function dtfDec(s) {
  if (s.nu === 'arab' || s.nu === 'arabext') return '\u066b';
  var nt = dataTag(NUM_LOCALES, s.dataTag);
  return nt ? numData(nt).sym.dec : '.';
}
// the pattern for a kind of value: main (Date and Instant), or a Temporal
// type's fields: { toks, key, fields: the options it shows, hour }
// GetDateTimeFormat: [required fields, default fields, whether era is kept]
var KIND_RULES = {
  PlainDate: [['weekday', 'year', 'month', 'day'], ['year', 'month', 'day'], true],
  PlainYearMonth: [['year', 'month'], ['year', 'month'], true],
  PlainMonthDay: [['month', 'day'], ['month', 'day'], false],
  PlainTime: [['dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'], ['hour', 'minute', 'second'], false],
  PlainDateTime: [['weekday', 'year', 'month', 'day', 'dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'], ['year', 'month', 'day', 'hour', 'minute', 'second'], true]
};
var ANY_PRESENT = ['weekday', 'year', 'month', 'day', 'dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'];
function dtfPattern(s, kind) {
  var c = s.cache[kind];
  if (c !== undefined) { if (c === null) throw new TypeError('The options do not apply to a Temporal.' + kind); return c; }
  // formats with the same locale data and options share their patterns
  var gk = kind + '|' + s.dataTag + '|' + s.calendar + '|' + s.nu + '|' + s.hcChoice + '|' + s.dateStyle + '|' + s.timeStyle, fi;
  for (fi = 0; fi < DT_FIELDS.length; fi++) gk += '|' + s.options[DT_FIELDS[fi]] + '|' + s.userOptions[DT_FIELDS[fi]];
  c = DTF_PATTERNS[gk];
  if (c !== undefined) { s.cache[kind] = c; return c; }
  var cd = dtfCal(s), hc = s.hcChoice, dec = dtfDec(s), toks, key = null, split = null, f = s.options, fields, i;
  var ds = s.dateStyle, ts = s.timeStyle;
  if (ds !== undefined || ts !== undefined) {
    if (kind === 'PlainDate' || kind === 'PlainYearMonth' || kind === 'PlainMonthDay') { if (ds === undefined) { s.cache[kind] = null; throw new TypeError('timeStyle does not apply to a Temporal.' + kind); } ts = undefined; }
    if (kind === 'PlainTime') { if (ts === undefined) { s.cache[kind] = null; throw new TypeError('dateStyle does not apply to a Temporal.PlainTime'); } ds = undefined; }
    var d = ds !== undefined ? parsePattern(cd.df[STYLES.indexOf(ds)]) : null;
    var t = ts !== undefined ? stylePattern(cd, cd.tf[STYLES.indexOf(ts)], hc, dec) : null;
    if (kind !== 'main' && kind !== 'Instant' && t) t = t.filter(function (x) { return !(x.f && FIELD_TYPE[x.f] === 'z'); });
    if (d && kind === 'PlainYearMonth') d = patternFor(cd, onlyTypes(skelOf(d), 'GyM'), hc, dec)[0];
    if (d && kind === 'PlainMonthDay') d = patternFor(cd, onlyTypes(skelOf(d), 'Md'), hc, dec)[0];
    if (d && t) toks = gluePatterns((cd.at && cd.at[STYLES.indexOf(ds)]) || cd.dt[STYLES.indexOf(ds)], d, t);
    else toks = d || t;
    toks = trimLiterals(toks);
  } else {
    var req = f, uf = s.userOptions;
    if (kind === 'Instant') {
      req = create(null);
      var anyI = false;
      for (i = 0; i < DT_FIELDS.length; i++) if (uf[DT_FIELDS[i]] !== undefined) { req[DT_FIELDS[i]] = uf[DT_FIELDS[i]]; if (ANY_PRESENT.indexOf(DT_FIELDS[i]) >= 0) anyI = true; }
      if (!anyI) { req.year = req.month = req.day = req.hour = req.minute = req.second = 'numeric'; }
    } else if (kind !== 'main') {
      var rule = KIND_RULES[kind], any = false, need = true;
      req = create(null);
      if (rule[2] && uf.era !== undefined) req.era = uf.era;
      for (i = 0; i < ANY_PRESENT.length; i++) if (uf[ANY_PRESENT[i]] !== undefined) any = true;
      for (i = 0; i < rule[0].length; i++) if (uf[rule[0][i]] !== undefined) { req[rule[0][i]] = uf[rule[0][i]]; need = false; }
      if (need) {
        if (any) { s.cache[kind] = null; throw new TypeError('The options do not apply to a Temporal.' + kind); }
        for (i = 0; i < rule[1].length; i++) req[rule[1][i]] = 'numeric';
      }
    }
    var rs = requestSkeleton(req, hc);
    if (!cd.E) delete rs.G;
    var m = patternFor(cd, rs, hc, dec);
    toks = m[0];
    key = m[1];
    split = m[2];
  }
  fields = create(null);
  var hour = false;
  for (i = 0; i < toks.length; i++) if (toks[i].f) { fields[toks[i].f] = true; if (FIELD_TYPE[toks[i].f] === 'h') hour = true; }
  c = { toks: toks, key: key, split: split, fields: fields, hour: hour, req: f };
  s.cache[kind] = c;
  DTF_PATTERNS[gk] = c;
  return c;
}
function skelOf(toks) { var r = create(null); for (var i = 0; i < toks.length; i++) if (toks[i].f) r[FIELD_TYPE[toks[i].f]] = toks[i]; return r; }
function onlyTypes(req, types) { var r = create(null); for (var t in req) if (types.indexOf(t) >= 0) r[t] = req[t]; return r; }
// what a glue pattern leaves around a missing half: ", " and spaces
function trimLiterals(toks) {
  var a = 0, b = toks.length;
  while (a < b && !toks[a].f && /^[\s,]*$/.test(toks[a].lit)) a++;
  while (b > a && !toks[b - 1].f && /^[\s,]*$/.test(toks[b - 1].lit)) b--;
  return toks.slice(a, b);
}
// the fields of a request that no skeleton covers, one after another
function plainFields(req, hc) {
  var order = ['E', 'G', 'y', 'M', 'd', 'h', 'B', 'm', 's', 'S', 'z'], out = [];
  for (var i = 0; i < order.length; i++) {
    var r = req[order[i]];
    if (!r) continue;
    if (out.length) out.push({ lit: order[i] === 'm' || order[i] === 's' ? ':' : ' ' });
    out.push(order[i] === 'h' ? { f: hc === 'h11' ? 'K' : hc === 'h12' ? 'h' : hc === 'h24' ? 'k' : 'H', n: r.n } : { f: r.f, n: r.n });
  }
  return out;
}

// ---- the fields of a moment: calendar date and local time
var ERA_CODES = {
  gregory: { bce: '0', ce: '1' }, iso8601: { bce: '0', ce: '1' }, japanese: { meiji: '232', taisho: '233', showa: '234', heisei: '235', reiwa: '236' },
  roc: { broc: '0', roc: '1' }, buddhist: { be: '0' }, coptic: { am: '1' }, ethiopic: { aa: '0', am: '1' }, ethioaa: { aa: '0' }, hebrew: { am: '0' },
  indian: { shaka: '0' }, 'islamic-civil': { ah: '0', bh: '1' }, 'islamic-tbla': { ah: '0', bh: '1' }, 'islamic-umalqura': { ah: '0', bh: '1' }, persian: { ap: '0' }
};
function civilOf(days) {
  // days since 1970-01-01 to the proleptic Gregorian year, month, day
  var z = days + 719468, era = Math.floor(z / 146097), doe = z - era * 146097;
  var yoe = Math.floor((doe - Math.floor(doe / 1460) + Math.floor(doe / 36524) - Math.floor(doe / 146096)) / 365);
  var y = yoe + era * 400, doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100)), mp = Math.floor((5 * doy + 2) / 153);
  var d = doy - Math.floor((153 * mp + 2) / 5) + 1, m = mp < 10 ? mp + 3 : mp - 9;
  return { year: m <= 2 ? y + 1 : y, month: m, day: d };
}
// local: ms since the epoch in local time (ns for the sub-millisecond digits)
function momentFields(s, local, subMs) {
  var days = Math.floor(local / 86400000), ms = local - days * 86400000;
  var g = civilOf(days), r = { isoYear: g.year, month: g.month, day: g.day, weekday: ((days % 7) + 11) % 7,
    hour: Math.floor(ms / 3600000), minute: Math.floor(ms / 60000) % 60, second: Math.floor(ms / 1000) % 60, ms: ms % 1000, sub: subMs || 0 };
  var cal = s.calendar;
  if (cal === 'gregory' || cal === 'iso8601') {
    r.year = g.year;
    r.era = g.year > 0 ? '1' : '0';
    r.eraYear = g.year > 0 ? g.year : 1 - g.year;
    r.monthIndex = g.month;
  } else {
    var c = temporalApi().internals.calDate(cal, { year: g.year, month: g.month, day: g.day });
    r.year = c.year;
    r.day = c.day;
    var codes = ERA_CODES[cal];
    if (c.era !== undefined) {
      r.era = codes && codes[c.era] !== undefined ? codes[c.era] : c.era === 'bce' ? 'g0' : 'g1';
      r.eraYear = c.eraYear;
    } else { r.era = null; r.eraYear = c.year; }
    var mc = c.monthCode, num = Number(mc.slice(1, 3)), leap = mc.length > 3;
    if (cal === 'hebrew') r.monthIndex = leap ? 6 : num <= 5 ? num : num + 1;
    else r.monthIndex = num;
    r.leap = leap && cal !== 'hebrew';
    if (cal === 'hebrew') r.ordinal = c.month;
    r.related = c.year;
  }
  return r;
}
function digitsIn(s, str) {
  var nu = s.nu;
  if (nu === 'latn' || !NUM_DIGITS[nu]) return str;
  var d = Array.from(NUM_DIGITS[nu]), out = '';
  for (var i = 0; i < str.length; i++) { var c = str.charCodeAt(i) - 48; out += c >= 0 && c <= 9 ? d[c] : str.charAt(i); }
  return out;
}
function pad(n, w) { var x = String(n); while (x.length < w) x = '0' + x; return x; }
// the formatted text and part type of a field token
function fieldPart(s, cd, tok, r, t, off) {
  var f = tok.f, n = tok.n, v;
  switch (f) {
    case 'G': {
      var E = r.era !== null && r.era.charAt(0) === 'g' ? gregData(s.dataTag).E : cd.E, k = r.era !== null && r.era.charAt(0) === 'g' ? r.era.slice(1) : r.era;
      if (!E || k === null) return ['era', ''];
      var idx = E.keys.indexOf(k), list = n === 4 ? E.wide : n === 5 ? E.narrow : E.abbr;
      return ['era', idx >= 0 ? list[idx] : ''];
    }
    case 'y': case 'Y': case 'u':
      if (s.calendar === 'chinese' || s.calendar === 'dangi') return ['relatedYear', digitsIn(s, String(r.related))];
      v = r.eraYear;
      return ['year', digitsIn(s, n === 2 ? pad(((v % 100) + 100) % 100, 2) : n > 2 ? pad(v, n) : String(v))];
    case 'r': return ['relatedYear', digitsIn(s, String(r.related !== undefined ? r.related : r.year))];
    case 'U': {
      var yr = r.related !== undefined ? r.related : r.year, cyc = ((yr - 4) % 60 + 60) % 60;
      return ['yearName', cd.cy ? (n === 4 ? cd.cy[1] : n === 5 ? cd.cy[2] : cd.cy[0])[cyc] : digitsIn(s, String(yr))];
    }
    case 'M': case 'L': {
      if (n <= 2) { v = digitsIn(s, pad(r.ordinal !== undefined ? r.ordinal : r.monthIndex, n)); if (r.leap && cd.mp) v = cd.mp[n === 5 ? 2 : 0].replace('{0}', v); return ['month', v]; }
      var set = f === 'L' && cd.M[3 + (n === 4 ? 1 : n === 5 ? 2 : 0)] ? cd.M[3 + (n === 4 ? 1 : n === 5 ? 2 : 0)] : cd.M[n === 4 ? 1 : n === 5 ? 2 : 0];
      v = set[r.monthIndex - 1] || String(r.monthIndex);
      if (r.leap && cd.mp) v = cd.mp[n === 4 ? 1 : n === 5 ? 2 : 0].replace('{0}', v);
      return ['month', v];
    }
    case 'd': return ['day', digitsIn(s, pad(r.day, n))];
    case 'E': case 'c': case 'e': {
      var w = n === 4 ? 1 : n === 5 ? 2 : 0, ds = f === 'c' && cd.D[3 + w] ? cd.D[3 + w] : cd.D[w];
      return ['weekday', ds[r.weekday]];
    }
    case 'a': case 'b': case 'B': {
      var P = cd.P[n === 4 ? 1 : n === 5 ? 2 : 0];
      if (f !== 'B') return ['dayPeriod', r.hour < 12 ? P.am : P.pm];
      return ['dayPeriod', flexiblePeriod(cd, P, r.hour * 60 + r.minute)];
    }
    case 'h': v = r.hour % 12; if (v === 0) v = 12; return ['hour', digitsIn(s, pad(v, n))];
    case 'K': return ['hour', digitsIn(s, pad(r.hour % 12, n))];
    case 'H': return ['hour', digitsIn(s, pad(r.hour, n))];
    case 'k': return ['hour', digitsIn(s, pad(r.hour === 0 ? 24 : r.hour, n))];
    case 'm': return ['minute', digitsIn(s, pad(r.minute, n))];
    case 's': return ['second', digitsIn(s, pad(r.second, n))];
    case 'S': return ['fractionalSecond', digitsIn(s, pad(r.ms, 3).slice(0, n))];
    case 'z': case 'v': case 'O': case 'V': case 'Z': case 'x': case 'X':
      return ['timeZoneName', zoneText(s, cd, f === 'v' ? 'v' : f === 'O' ? 'O' : 'z', n, t, off)];
  }
  return ['literal', ''];
}
function flexiblePeriod(cd, P, mins) {
  var rules = cd.rules, best = null;
  function at(x) { var p = x.split(':'); return Number(p[0]) * 60 + Number(p[1]); }
  for (var k in rules) {
    var rl = rules[k];
    // ICU's flexible day periods leave midnight out
    if (rl._at !== undefined) { if (k !== 'midnight' && at(rl._at) === mins && P[k] !== undefined) return P[k]; continue; }
    var a = at(rl._from), b = at(rl._before);
    var inside = a < b ? mins >= a && mins < b : mins >= a || mins < b;
    if (inside && P[k] !== undefined) best = P[k];
  }
  return best !== null ? best : mins < 720 ? P.am : P.pm;
}
// the parts of one moment with a pattern
function partsWith(s, toks, t, subMs, plain) {
  var off = plain ? 0 : zoneOffsetMs(s.timeZone, t), r = momentFields(s, t + off, subMs), cd = dtfCal(s), out = [];
  for (var i = 0; i < toks.length; i++) {
    var tk = toks[i];
    if (!tk.f) { pushLiteral(out, tk.lit); continue; }
    var p = fieldPart(s, cd, tk, r, t, off);
    if (p[0] === 'literal') pushLiteral(out, p[1]);
    else out.push({ type: p[0], value: p[1] });
  }
  return out;
}
function pushLiteral(out, v) {
  if (!v) return;
  if (out.length && out[out.length - 1].type === 'literal') out[out.length - 1].value += v;
  else out.push({ type: 'literal', value: v });
}

// ---- the values a format accepts: Dates, numbers and Temporal objects
function timeClip(x) {
  if (x !== x || Math.abs(x) > 8.64e15) throw new RangeError('Invalid time value');
  return Math.trunc(x) + 0;
}
// days since 1970-01-01 of a proleptic Gregorian date
function daysFromCivil(y, m, d) {
  y -= m <= 2 ? 1 : 0;
  var era = Math.floor(y / 400), yoe = y - era * 400, doy = Math.floor((153 * (m + (m > 2 ? -3 : 9)) + 2) / 5) + d - 1;
  return era * 146097 + yoe * 365 + Math.floor(yoe / 4) - Math.floor(yoe / 100) + doy - 719468;
}
// HandleDateTimeValue: { t: ms, sub, plain, kind }
function dateTimeValue(s, x) { return handleValue(s, formattable(x)); }
// ToDateTimeFormattable: a Temporal object's slots, or a number
function formattable(x) {
  if (isObject(x)) {
    var ts = temporalApi.loaded() ? temporalApi().slots(x) : undefined;
    if (ts && ts.k !== 'Duration') return { ts: ts };
  }
  return { n: x === undefined ? Date.now() : +x };
}
function handleValue(s, v) {
  if (v.ts) return temporalValue(s, v.ts);
  return { t: timeClip(v.n), sub: 0, plain: false, kind: 'main' };
}
function temporalValue(s, ts) {
  var k = ts.k;
  if (k === 'ZonedDateTime') throw new TypeError('Temporal.ZonedDateTime can only be formatted with its toLocaleString');
  if (k === 'Instant') {
    var ns = ts.ns, msb = ns / 1000000n, rem = ns - msb * 1000000n;
    if (rem < 0n) { msb -= 1n; rem += 1000000n; }
    return { t: Number(msb), sub: Number(rem), plain: false, kind: 'Instant' };
  }
  if (k === 'PlainDate' || k === 'PlainDateTime' || k === 'PlainYearMonth' || k === 'PlainMonthDay') {
    var strict = k === 'PlainYearMonth' || k === 'PlainMonthDay';
    if (ts.cal !== s.calendar && (strict || ts.cal !== 'iso8601')) throw new RangeError('The calendar ' + ts.cal + ' does not match the formatter\'s ' + s.calendar);
  }
  var d = ts.date || { year: 1970, month: 1, day: 1 }, tm = ts.time || { hour: 12, minute: 0, second: 0, millisecond: 0, microsecond: 0, nanosecond: 0 };
  if (k === 'PlainTime') d = { year: 1970, month: 1, day: 1 };
  var t = daysFromCivil(d.year, d.month, d.day) * 86400000 + ((tm.hour * 60 + tm.minute) * 60 + tm.second) * 1000 + tm.millisecond;
  return { t: t, sub: tm.microsecond * 1000 + tm.nanosecond, plain: true, kind: k };
}
function formatValue(s, x) {
  var v = dateTimeValue(s, x), p = dtfPattern(s, v.kind);
  return partsWith(s, p.toks, v.t, v.sub, v.plain);
}
function dtfSlots(o, what) {
  var s = isObject(o) ? SLOTS.get(o) : undefined;
  if ((!s || s.brand !== 'DateTimeFormat') && isObject(o) && ordinaryHasInstance(DateTimeFormat, o)) {
    var inner = o[FALLBACK];
    s = isObject(inner) ? SLOTS.get(inner) : undefined;
  }
  if (!s || s.brand !== 'DateTimeFormat') throw new TypeError('Method Intl.DateTimeFormat.prototype.' + what + ' called on incompatible receiver');
  return s;
}
getter(DateTimeFormatP, 'format', function () {
  var s = dtfSlots(this, 'format');
  if (!s.bound) s.bound = [(d) => joinParts(formatValue(s, d))][0];
  return s.bound;
});
function partsOut(parts, source) {
  var out = [];
  for (var i = 0; i < parts.length; i++) {
    var o = source ? { type: parts[i].type, value: parts[i].value, source: parts[i].source } : { type: parts[i].type, value: parts[i].value };
    defineProperty(out, i, { value: o, writable: true, enumerable: true, configurable: true });
  }
  return out;
}
hide(DateTimeFormatP, 'formatToParts', function formatToParts(date) {
  var s = slotsOf(this, 'DateTimeFormat', 'Intl.DateTimeFormat.prototype.formatToParts');
  return partsOut(formatValue(s, date), false);
});

// ---- ranges
var DIFF_ORDER = ['G', 'y', 'M', 'd', 'a', 'h', 'm', 's'];
function dateRangeParts(s, a, b) {
  if (a === undefined || b === undefined) throw new TypeError('startDate and endDate are required');
  var fa = formattable(a), fb = formattable(b);
  if ((fa.ts || fb.ts) && (fa.ts ? fa.ts.k : 'Date') !== (fb.ts ? fb.ts.k : 'Date')) throw new TypeError('startDate and endDate must be of the same kind');
  var x = handleValue(s, fa), y = handleValue(s, fb);
  var p = dtfPattern(s, x.kind), cd = dtfCal(s);
  var offX = x.plain ? 0 : zoneOffsetMs(s.timeZone, x.t), offY = y.plain ? 0 : zoneOffsetMs(s.timeZone, y.t);
  var rx = momentFields(s, x.t + offX, x.sub), ry = momentFields(s, y.t + offY, y.sub);
  // the largest calendar field that differs, among those that matter to the pattern
  var diff = null, f = p.fields;
  var showsTime = f.h || f.H || f.K || f.k, showsDate = f.y || f.M || f.L || f.d || f.E || f.c || f.G || f.U || f.r;
  var checks = [['G', rx.era !== ry.era], ['y', rx.year !== ry.year], ['M', rx.monthIndex !== ry.monthIndex || rx.leap !== ry.leap], ['d', rx.day !== ry.day],
    ['a', (rx.hour < 12) !== (ry.hour < 12)], ['h', rx.hour !== ry.hour], ['m', rx.minute !== ry.minute], ['s', rx.second !== ry.second], ['S', rx.ms !== ry.ms]];
  for (var i = 0; i < checks.length; i++) if (checks[i][1]) { diff = checks[i][0]; break; }
  var fieldDiffers = diff !== null && (
    (diff === 'G' || diff === 'y' || diff === 'M' || diff === 'd') && (showsDate || !showsTime) ||
    (diff === 'a' || diff === 'h') && (showsTime || f.B || f.a) ||
    diff === 'm' && (f.m || showsTime && !f.s && false) || diff === 'm' && f.m ||
    diff === 's' && f.s || diff === 'S' && f.S);
  if (diff !== null && !fieldDiffers) {
    // a difference below what is shown: the pattern still shows one moment
    var shown = false;
    for (var j = 0; j < checks.length && checks[j][0] !== diff; j++);
    if (diff === 'd' && (f.d || f.E || f.c)) shown = true;
    if (!shown) diff = null;
  }
  if (diff === null) {
    var one = partsWith(s, p.toks, x.t, x.sub, x.plain);
    for (var q = 0; q < one.length; q++) one[q].source = 'shared';
    return one;
  }
  var sp = p.split;
  if (sp && (diff === 'a' || diff === 'h' || diff === 'm' || diff === 's' || diff === 'S')) {
    // the same day: the date once, the times as a range
    var tp = intervalParts(s, cd, sp.time, sp.tkey, x, y, diff) || fallbackRange(s, cd, sp.time, x, y);
    var dp = partsWith(s, sp.date, x.t, x.sub, x.plain), g = parsePattern(sp.glue), out0 = [], z0;
    for (z0 = 0; z0 < dp.length; z0++) dp[z0].source = 'shared';
    for (var gi = 0; gi < g.length; gi++) {
      if (g[gi].f) continue;
      var bits = g[gi].lit.split(/(\{[01]\})/);
      for (var bj = 0; bj < bits.length; bj++) {
        if (bits[bj] === '{0}') out0 = out0.concat(tp);
        else if (bits[bj] === '{1}') out0 = out0.concat(dp);
        else if (bits[bj]) out0.push({ type: 'literal', value: bits[bj], source: 'shared' });
      }
    }
    return mergeRange(out0);
  }
  return intervalParts(s, cd, p.toks, p.key, x, y, diff) || fallbackRange(s, cd, p.toks, x, y);
}
function fallbackRange(s, cd, toks, x, y) {
  var fa = partsWith(s, toks, x.t, x.sub, x.plain), fb = partsWith(s, toks, y.t, y.sub, y.plain), out = [], w;
  for (w = 0; w < fa.length; w++) { fa[w].source = 'startRange'; out.push(fa[w]); }
  out.push({ type: 'literal', value: cd.itv.intervalFormatFallback.replace('{0}', '').replace('{1}', ''), source: 'shared' });
  for (w = 0; w < fb.length; w++) { fb[w].source = 'endRange'; out.push(fb[w]); }
  return out;
}
// the parts of a range with CLDR's interval pattern of the skeleton, or null
function intervalParts(s, cd, ptoks, key, x, y, diff) {
  var itvs = key !== null && key !== undefined ? cd.itv[key] : undefined, ip = null;
  if (itvs) {
    var letter = diff === 'a' ? (itvs.a !== undefined ? 'a' : itvs.B !== undefined ? 'B' : 'h') : diff === 'h' ? (s.hcChoice === 'h11' || s.hcChoice === 'h12' ? 'h' : 'H') : diff;
    if (diff === 'h' && itvs[letter] === undefined) letter = letter === 'h' ? 'H' : 'h';
    if (itvs[letter] !== undefined) ip = itvs[letter];
    else if (diff === 'G' && itvs.y !== undefined) ip = itvs.y;
    else if ((diff === 'a' || diff === 'h') && itvs.h !== undefined) ip = itvs.h;
    else if ((diff === 'a' || diff === 'h') && itvs.H !== undefined) ip = itvs.H;
  }
  if (ip === null) return null;
  var toks = adjustPattern(parsePattern(ip), skelOf(ptoks), s.hcChoice), split = -1, seen = create(null);
  for (var k = 0; k < toks.length; k++) if (toks[k].f) { var ty = FIELD_TYPE[toks[k].f]; if (seen[ty]) { split = k; break; } seen[ty] = true; }
  if (split <= 0) return null;
  while (split > 0 && !toks[split - 1].f) split--;
  var first = toks.slice(0, split), second = toks.slice(split), mid = [];
  // the literal between the halves is shared
  var fi = first.length;
  while (fi > 0 && !first[fi - 1].f) fi--;
  mid = first.slice(fi); first = first.slice(0, fi);
  var sec = 0;
  while (sec < second.length && !second[sec].f) sec++;
  mid = mid.concat(second.slice(0, sec)); second = second.slice(sec);
  var inFirst = create(null), inSecond = create(null), z;
  for (z = 0; z < first.length; z++) if (first[z].f) inFirst[FIELD_TYPE[first[z].f]] = true;
  for (z = 0; z < second.length; z++) if (second[z].f) inSecond[FIELD_TYPE[second[z].f]] = true;
  var pa = tagSource(partsWith(s, first, x.t, x.sub, x.plain), first, inSecond, 'startRange');
  var pm = partsWith(s, mid, x.t, x.sub, x.plain);
  for (z = 0; z < pm.length; z++) pm[z].source = 'shared';
  var pb = tagSource(partsWith(s, second, y.t, y.sub, y.plain), second, inFirst, 'endRange');
  return mergeRange(pa.concat(pm, pb));
}
// fields that appear in one half only are shared; literals go with their fields
function tagSource(parts, toks, other, src) {
  var types = [], i;
  for (i = 0; i < toks.length; i++) if (toks[i].f) types.push(other[FIELD_TYPE[toks[i].f]] ? src : 'shared');
  var fi = 0, out = [];
  for (i = 0; i < parts.length; i++) {
    if (parts[i].type !== 'literal') { parts[i].source = types[fi++] || src; out.push(parts[i]); continue; }
    var prev = fi > 0 ? types[fi - 1] : null, next = fi < types.length ? types[fi] : null;
    parts[i].source = prev === src && next === src ? src : prev === src && next === null ? src : next === src && prev === null ? src : 'shared';
    out.push(parts[i]);
  }
  return out;
}
function mergeRange(parts) {
  var out = [];
  for (var i = 0; i < parts.length; i++) {
    var p = parts[i], last = out[out.length - 1];
    if (last && p.type === 'literal' && last.type === 'literal' && last.source === p.source) last.value += p.value;
    else if (p.value !== '' || p.type !== 'literal') out.push(p);
  }
  return out;
}
hide(DateTimeFormatP, 'formatRange', function formatRange(startDate, endDate) {
  var s = slotsOf(this, 'DateTimeFormat', 'Intl.DateTimeFormat.prototype.formatRange');
  return joinParts(dateRangeParts(s, startDate, endDate));
});
hide(DateTimeFormatP, 'formatRangeToParts', function formatRangeToParts(startDate, endDate) {
  var s = slotsOf(this, 'DateTimeFormat', 'Intl.DateTimeFormat.prototype.formatRangeToParts');
  return partsOut(dateRangeParts(s, startDate, endDate), true);
});
var OPTION_LETTERS = { weekday: 'EcE', era: 'G', year: 'yYurU', month: 'ML', day: 'd', dayPeriod: 'B', hour: 'hHKk', minute: 'm', second: 's', fractionalSecondDigits: 'S', timeZoneName: 'zvOVZxX' };
hide(DateTimeFormatP, 'resolvedOptions', function resolvedOptions() {
  var s = dtfSlots(this, 'resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'calendar', s.calendar);
  dataProp(r, 'numberingSystem', s.nu);
  dataProp(r, 'timeZone', s.timeZone);
  var p = dtfPattern(s, 'main');
  if (p.hour) { dataProp(r, 'hourCycle', s.hcChoice); dataProp(r, 'hour12', s.hcChoice === 'h11' || s.hcChoice === 'h12'); }
  if (s.dateStyle === undefined && s.timeStyle === undefined) {
    for (var i = 0; i < DT_FIELDS.length; i++) {
      var name = DT_FIELDS[i], letters = OPTION_LETTERS[name], tok = null;
      for (var j = 0; j < p.toks.length; j++) if (p.toks[j].f && letters.indexOf(p.toks[j].f) >= 0) tok = p.toks[j];
      if (!tok) continue;
      dataProp(r, name, optionValue(name, tok, s.options[name]));
    }
  }
  if (s.dateStyle !== undefined) dataProp(r, 'dateStyle', s.dateStyle);
  if (s.timeStyle !== undefined) dataProp(r, 'timeStyle', s.timeStyle);
  return r;
});
function optionValue(name, tok, asked) {
  var n = tok.n;
  switch (name) {
    case 'weekday': case 'era': case 'dayPeriod': return n === 4 ? 'long' : n === 5 ? 'narrow' : 'short';
    case 'month': return n === 1 ? 'numeric' : n === 2 ? '2-digit' : n === 3 ? 'short' : n === 4 ? 'long' : 'narrow';
    case 'fractionalSecondDigits': return n;
    case 'timeZoneName': return asked !== undefined ? asked : n >= 4 ? 'long' : 'short';
    case 'hour': case 'minute': case 'second':
      return n === 2 ? '2-digit' : 'numeric';
    default: return n === 2 ? '2-digit' : 'numeric';
  }
}
tag(DateTimeFormatP, 'Intl.DateTimeFormat');

// Date.prototype.toLocale{,Date,Time}String and Temporal's toLocaleString
var DL_CACHE = create(null), DL_COUNT = 0;
function dateLocale(d, locales, options, kind) {
  if (!dateOk(d)) return 'Invalid Date';
  var t = DP.getTime.call(d);
  var req = kind === 'date' ? 'date' : kind === 'time' ? 'time' : 'any', dflt = kind === 'date' ? 'date' : kind === 'time' ? 'time' : 'all';
  var s;
  if (options === undefined && (locales === undefined || typeof locales === 'string')) {
    var key = kind + '|' + (locales === undefined ? '' : locales);
    s = DL_CACHE[key];
    if (!s) {
      if (DL_COUNT > 64) { DL_CACHE = create(null); DL_COUNT = 0; }
      s = DL_CACHE[key] = createDateTimeFormat(locales, options, req, dflt, undefined);
      DL_COUNT++;
    }
    // the zone of the moment, in case the host's zone changed
    if (s.timeZone !== intlTz(2)) s = createDateTimeFormat(locales, options, req, dflt, undefined);
  } else s = createDateTimeFormat(locales, options, req, dflt, undefined);
  return joinParts(partsWith(s, dtfPattern(s, 'main').toks, t, 0, false));
}
var TEMPORAL_KINDS = { PlainDate: ['date', 'date'], PlainDateTime: ['any', 'all'], PlainTime: ['time', 'time'], PlainYearMonth: ['date', 'date'],
  PlainMonthDay: ['date', 'date'], Instant: ['any', 'all'], ZonedDateTime: ['any', 'all'] };
function temporalLocale(kind, o, locales, options) {
  var ts = temporalApi().slots(o), k = TEMPORAL_KINDS[kind];
  if (kind === 'ZonedDateTime') {
    var s = createDateTimeFormat(locales, options, k[0], k[1], ts.tz);
    if (ts.cal !== 'iso8601' && ts.cal !== s.calendar) throw new RangeError('The calendar ' + ts.cal + ' does not match the formatter\'s ' + s.calendar);
    var ns = ts.ns, msb = ns / 1000000n, rem = ns - msb * 1000000n;
    if (rem < 0n) { msb -= 1n; rem += 1000000n; }
    var p = dtfPattern(s, 'main');
    return joinParts(partsWith(s, p.toks, Number(msb), Number(rem), false));
  }
  var f = createDateTimeFormat(locales, options, k[0], k[1], undefined);
  return joinParts(formatValue(f, o));
}

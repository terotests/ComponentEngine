
// ---- ISO 8601 / RFC 9557 strings. Each parser returns undefined when the
// text does not match; the callers throw the RangeError.
function P(str) { this.s = str; this.i = 0; }
P.prototype.peek = function () { return this.s.charCodeAt(this.i); };
P.prototype.eof = function () { return this.i >= this.s.length; };
P.prototype.eat = function (c) { if (this.s.charCodeAt(this.i) === c) { this.i++; return true; } return false; };
function isDigit(c) { return c >= 48 && c <= 57; }
function isAlpha(c) { return (c >= 65 && c <= 90) || (c >= 97 && c <= 122); }
P.prototype.digits = function (n) {
  var v = 0;
  for (var k = 0; k < n; k++) { var c = this.s.charCodeAt(this.i + k); if (!isDigit(c)) return -1; v = v * 10 + (c - 48); }
  this.i += n;
  return v;
};
P.prototype.peekDigits = function (n) {
  for (var k = 0; k < n; k++) if (!isDigit(this.s.charCodeAt(this.i + k))) return false;
  return true;
};
function parseYear(p) {
  var c = p.peek();
  if (c === 43 || c === 45) {
    var st = p.i;
    p.i++;
    if (!p.peekDigits(6)) { p.i = st; return undefined; }
    var v = p.digits(6);
    if (c === 45 && v === 0) { p.i = st; return undefined; }
    return c === 45 ? -v : v;
  }
  if (!p.peekDigits(4)) return undefined;
  return p.digits(4);
}
function month2(p) { var st = p.i, m = p.digits(2); if (m < 1 || m > 12) { p.i = st; return undefined; } return m; }
function day2(p) { var st = p.i, d = p.digits(2); if (d < 1 || d > 31) { p.i = st; return undefined; } return d; }
// DateSpec: YYYY-MM-DD | YYYYMMDD
function parseDate(p) {
  var st = p.i, y = parseYear(p);
  if (y === undefined) return undefined;
  var dash = p.eat(45), m = month2(p);
  if (m === undefined) { p.i = st; return undefined; }
  if (dash) { if (!p.eat(45)) { p.i = st; return undefined; } }
  else if (p.peek() === 45) { p.i = st; return undefined; }
  var d = day2(p);
  if (d === undefined) { p.i = st; return undefined; }
  return { year: y, month: m, day: d };
}
function parseFraction(p) {
  var c = p.peek();
  if (c !== 46 && c !== 44) return '';
  var st = p.i; p.i++;
  var f = '';
  while (isDigit(p.peek()) && f.length < 10) { f += p.s[p.i]; p.i++; }
  if (f.length < 1 || f.length > 9) { p.i = st; return undefined; }
  return f;
}
function fracToTime(f) {
  while (f.length < 9) f += '0';
  return { ms: +f.slice(0, 3), us: +f.slice(3, 6), ns: +f.slice(6, 9) };
}
// TimeSpec: HH | HH:MM | HHMM | HH:MM:SS[.f] | HHMMSS[.f]
function parseTime(p) {
  var st = p.i;
  if (!p.peekDigits(2)) return undefined;
  var h = p.digits(2);
  if (h > 23) { p.i = st; return undefined; }
  var mi = 0, s = 0, f = '';
  var colon = p.peek() === 58;
  if (colon ? p.peekDigitsAt(1, 2) : p.peekDigits(2)) {
    if (colon) p.i++;
    mi = p.digits(2);
    if (mi > 59) { p.i = st; return undefined; }
    var c2 = p.peek();
    if (colon ? (c2 === 58 && p.peekDigitsAt(1, 2)) : (c2 !== 58 && p.peekDigits(2))) {
      if (colon) p.i++;
      s = p.digits(2);
      if (s > 60) { p.i = st; return undefined; }
      f = parseFraction(p);
      if (f === undefined) { p.i = st; return undefined; }
    } else if (c2 === 58 && !colon) { p.i = st; return undefined; }
  }
  if (s === 60) s = 59;
  var fr = fracToTime(f);
  return timeRecord(h, mi, s, fr.ms, fr.us, fr.ns);
}
P.prototype.peekDigitsAt = function (off, n) {
  for (var k = 0; k < n; k++) if (!isDigit(this.s.charCodeAt(this.i + off + k))) return false;
  return true;
};
// UTCOffset: ±HH[:MM[:SS[.f]]] | ±HH[MM[SS[.f]]]; the text and nanoseconds
function parseOffset(p, subMinute) {
  var st = p.i, c = p.peek();
  if (c !== 43 && c !== 45) return undefined;
  p.i++;
  if (!p.peekDigits(2)) { p.i = st; return undefined; }
  var h = p.digits(2);
  if (h > 23) { p.i = st; return undefined; }
  var mi = 0, s = 0, f = '', hasMin = false, hasSec = false;
  var colon = p.peek() === 58;
  if (colon ? p.peekDigitsAt(1, 2) : p.peekDigits(2)) {
    if (colon) p.i++;
    mi = p.digits(2); hasMin = true;
    if (mi > 59) { p.i = st; return undefined; }
    var c2 = p.peek();
    if (colon ? (c2 === 58 && p.peekDigitsAt(1, 2)) : (c2 !== 58 && p.peekDigits(2))) {
      if (!subMinute) { p.i = st; return undefined; }
      if (colon) p.i++;
      s = p.digits(2); hasSec = true;
      if (s > 59) { p.i = st; return undefined; }
      f = parseFraction(p);
      if (f === undefined) { p.i = st; return undefined; }
    } else if (c2 === 58 && !colon) { p.i = st; return undefined; }
  }
  var fr = fracToTime(f);
  var ns = ((h * 60 + mi) * 60 + s) * 1e9 + fr.ms * 1e6 + fr.us * 1e3 + fr.ns;
  if (c === 45) ns = -ns;
  return { text: p.s.slice(st, p.i), ns: ns + 0, hasSec: hasSec || f !== '' };
}
function isTZLead(c) { return isAlpha(c) || c === 46 || c === 95; }
function isTZChar(c) { return isAlpha(c) || c === 46 || c === 95 || c === 45 || c === 43 || isDigit(c); }
function parseTZName(p) {
  var st = p.i;
  for (;;) {
    var cs = p.i;
    if (!isTZLead(p.peek())) { p.i = st; return undefined; }
    p.i++;
    while (isTZChar(p.peek())) p.i++;
    var comp = p.s.slice(cs, p.i);
    if (comp === '.' || comp === '..') { p.i = st; return undefined; }
    if (p.peek() === 47) { p.i++; continue; }
    break;
  }
  return p.s.slice(st, p.i);
}
function parseTZIdentifierAt(p) {
  var c = p.peek();
  if (c === 43 || c === 45) {
    var o = parseOffset(p, false);
    return o === undefined ? undefined : { offset: o };
  }
  var n = parseTZName(p);
  return n === undefined ? undefined : { name: n };
}
// [!tz] then [!key=value]...: { tz, calendar } or undefined
function parseAnnotations(p) {
  var out = { tz: undefined, tzCritical: false, calendar: undefined };
  var st = p.i;
  if (p.peek() === 91) {
    var save = p.i;
    p.i++;
    var crit = p.eat(33);
    // a time zone annotation has no '='
    var j = p.i, isTz = true;
    while (j < p.s.length && p.s.charCodeAt(j) !== 93) { if (p.s.charCodeAt(j) === 61) { isTz = false; break; } j++; }
    if (isTz) {
      var id = parseTZIdentifierAt(p);
      if (id === undefined || !p.eat(93)) { p.i = st; return undefined; }
      out.tz = id; out.tzCritical = crit;
    } else p.i = save;
  }
  var calCount = 0, calCritical = false;
  while (p.peek() === 91) {
    p.i++;
    var critical = p.eat(33);
    var ks = p.i, c = p.peek();
    if (!((c >= 97 && c <= 122) || c === 95)) { p.i = st; return undefined; }
    p.i++;
    for (;;) { c = p.peek(); if ((c >= 97 && c <= 122) || c === 95 || c === 45 || isDigit(c)) p.i++; else break; }
    var key = p.s.slice(ks, p.i);
    if (!p.eat(61)) { p.i = st; return undefined; }
    var vs = p.i;
    for (;;) {
      var n0 = p.i;
      while (isAlpha(p.peek()) || isDigit(p.peek())) p.i++;
      if (p.i === n0) { p.i = st; return undefined; }
      if (p.peek() === 45) { p.i++; continue; }
      break;
    }
    var value = p.s.slice(vs, p.i);
    if (!p.eat(93)) { p.i = st; return undefined; }
    if (key === 'u-ca') {
      if (calCount === 0) out.calendar = value;
      calCount++;
      if (critical) calCritical = true;
    } else if (critical) out.unknownCritical = true;
  }
  if (calCount > 1 && calCritical) out.dupCritical = true;
  return out;
}
function finishAnnotations(r, a) {
  if (a.unknownCritical || a.dupCritical) return undefined;
  r.tzAnn = a.tz; r.calendar = a.calendar;
  return r;
}
// Date [T Time [Offset|Z]] Annotations
function parseDateTimeString(str, timeRequired) {
  var p = new P(str);
  var d = parseDate(p);
  if (d === undefined) return undefined;
  var r = { year: d.year, month: d.month, day: d.day, time: undefined, z: false, offset: undefined };
  var c = p.peek();
  if (c === 84 || c === 116 || c === 32) {
    var st = p.i; p.i++;
    var t = parseTime(p);
    if (t === undefined) { p.i = st; return undefined; }
    r.time = t;
    c = p.peek();
    if (c === 90 || c === 122) { p.i++; r.z = true; }
    else if (c === 43 || c === 45) {
      var o = parseOffset(p, true);
      if (o === undefined) return undefined;
      r.offset = o;
    }
  } else if (timeRequired) return undefined;
  var a = parseAnnotations(p);
  if (a === undefined || !p.eof()) return undefined;
  return finishAnnotations(r, a);
}
function parseYearMonthOnly(str) {
  var p = new P(str);
  var y = parseYear(p);
  if (y === undefined) return undefined;
  p.eat(45);
  var m = month2(p);
  if (m === undefined) return undefined;
  var a = parseAnnotations(p);
  if (a === undefined || !p.eof()) return undefined;
  return finishAnnotations({ year: y, month: m, day: undefined, time: undefined, z: false, offset: undefined }, a);
}
function parseMonthDayOnly(str) {
  var p = new P(str);
  if (p.peek() === 45 && p.s.charCodeAt(1) === 45) p.i = 2;
  var m = month2(p);
  if (m === undefined) return undefined;
  p.eat(45);
  var d = day2(p);
  if (d === undefined) return undefined;
  var a = parseAnnotations(p);
  if (a === undefined || !p.eof()) return undefined;
  return finishAnnotations({ year: undefined, month: m, day: d, time: undefined, z: false, offset: undefined }, a);
}
function parseTimeOnly(str) {
  var p = new P(str);
  var des = p.peek() === 84 || p.peek() === 116;
  if (des) p.i++;
  var t = parseTime(p);
  if (t === undefined) return undefined;
  var r = { year: undefined, time: t, z: false, offset: undefined };
  var c = p.peek();
  if (c === 90 || c === 122) { p.i++; r.z = true; }
  else if (c === 43 || c === 45) {
    var o = parseOffset(p, true);
    if (o === undefined) return undefined;
    r.offset = o;
  }
  var a = parseAnnotations(p);
  if (a === undefined || !p.eof()) return undefined;
  r = finishAnnotations(r, a);
  if (r === undefined) return undefined;
  if (!des) {
    var ym = parseYearMonthOnly(str);
    if (ym !== undefined) return undefined;
    var md = parseMonthDayOnly(str);
    if (md !== undefined && md.day <= daysInMonth(1972, md.month)) return undefined;
  }
  return r;
}
function badString(s) { return RE('invalid ISO 8601 string: ' + s); }
function checkCalendarAnn(r) {
  if (r.calendar !== undefined) r.calendar = canonCalendarStrict(r.calendar);
  return r;
}
// the kinds of the specification's ParseISODateTime
function parseISODateTime(str, kind) {
  var r;
  if (kind === 'time') {
    r = parseDateTimeString(str, true);
    if (r === undefined) r = parseTimeOnly(str);
    if (r === undefined) throw badString(str);
    if (r.z) throw RE('Z designator not allowed for a PlainTime');
  } else if (kind === 'yearmonth') {
    r = parseDateTimeString(str, false);
    if (r === undefined) { r = parseYearMonthOnly(str); if (r !== undefined) r.ymOnly = true; }
    if (r === undefined) throw badString(str);
    if (r.z) throw RE('Z designator not allowed for a PlainYearMonth');
  } else if (kind === 'monthday') {
    r = parseDateTimeString(str, false);
    if (r === undefined) { r = parseMonthDayOnly(str); if (r !== undefined) r.mdOnly = true; }
    if (r === undefined) throw badString(str);
    if (r.z) throw RE('Z designator not allowed for a PlainMonthDay');
  } else {
    r = parseDateTimeString(str, kind === 'instant');
    if (r === undefined) throw badString(str);
    if (kind === 'instant') { if (!r.z && r.offset === undefined) throw RE('an Instant needs Z or an offset: ' + str); }
    else if (kind === 'zoned') { if (r.tzAnn === undefined) throw RE('a ZonedDateTime needs a time zone annotation: ' + str); }
    else if (kind === 'datetime' && r.z) throw RE('Z designator not allowed here: ' + str);
  }
  if (r.year !== undefined && r.day !== undefined && r.month !== undefined && !isValidISODate(r.year, r.month, r.day)) throw RE('invalid date ' + str);
  if (r.mdOnly && r.day > daysInMonth(1972, r.month)) throw RE('invalid date ' + str);
  return (kind === 'instant' || kind === 'time') ? r : checkCalendarAnn(r);
}
// offset strings: ±HH:MM[:SS[.fffffffff]] etc.; nanoseconds or undefined
function parseOffsetString(str, subMinute) {
  var p = new P(str);
  var o = parseOffset(p, subMinute !== false);
  if (o === undefined || !p.eof()) return undefined;
  return o.ns;
}
function formatOffsetNs(ns, subMinute) {
  var sign = ns < 0 ? '-' : '+';
  var a = MathAbs(ns);
  var nsPart = a % 1e9, secs = MathFloor(a / 1e9);
  var h = MathFloor(secs / 3600), m = MathFloor(secs / 60) % 60, s = secs % 60;
  var out = sign + padN(h, 2) + ':' + padN(m, 2);
  if (subMinute && (s !== 0 || nsPart !== 0)) {
    out += ':' + padN(s, 2);
    if (nsPart !== 0) { var f = padN(nsPart, 9); while (f.charCodeAt(f.length - 1) === 48) f = f.slice(0, -1); out += '.' + f; }
  }
  return out;
}
// minute-rounded offset text
function formatOffsetRounded(ns) {
  var r = roundNum(ns, 60e9, 'halfExpand');
  return formatOffsetNs(r, false);
}

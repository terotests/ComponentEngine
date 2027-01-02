(function (hide, tag, isObject, create, defineProperty, tz, intlHook) {
'use strict';
// ---- Temporal (ECMA-262 Temporal, the proposal's specification as of
// test262 3bdf15a). Every object keeps its internal slots in SLOTS, a
// WeakMap from the object to a record with its kind in .k.
var SLOTS = new WeakMap();
var BI = BigInt;
var NS_PER_DAY = 86400000000000;
var NS_PER_DAY_N = BI(NS_PER_DAY);
var NS_MAX_INSTANT = BI('8640000000000000000000');
var NS_MIN_INSTANT = -NS_MAX_INSTANT;
var MAX_TIME_DURATION = BI(9007199254740992) * BI(1000000000) - BI(1);
var DAY_MS = 86400000;
var ObjectCreate = Object.create, getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
var MathFloor = Math.floor, MathTrunc = Math.trunc, MathAbs = Math.abs, MathSign = Math.sign;
var StringCtor = String, NumberIsInteger = Number.isInteger;

function TE(m) { return new TypeError(m); }
function RE(m) { return new RangeError(m); }
function slotOf(o, k, what) {
  var s = isObject(o) ? SLOTS.get(o) : undefined;
  if (s === undefined || s.k !== k) throw TE((what || 'Temporal method') + ' called on incompatible receiver');
  return s;
}
function slotAny(o) { return isObject(o) ? SLOTS.get(o) : undefined; }
function mod(a, b) { var r = a % b; return r < 0 ? r + b : r + 0; }
function fdiv(a, b) { return MathFloor(a / b); }
function bmod(a, b) { var r = a % b; return r < 0n ? r + b : r; }
function bdiv(a, b) { var q = a / b; if ((a % b !== 0n) && ((a < 0n) !== (b < 0n))) q -= 1n; return q; }
function babs(a) { return a < 0n ? -a : a; }
function bsign(a) { return a < 0n ? -1 : a > 0n ? 1 : 0; }
function toPrimitiveString(v) {
  if (!isObject(v)) return v;
  var ex = v[Symbol.toPrimitive];
  if (ex !== undefined && ex !== null) {
    if (typeof ex !== 'function') throw TE('@@toPrimitive is not callable');
    var r = ex.call(v, 'string');
    if (isObject(r)) throw TE('Cannot convert object to primitive value');
    return r;
  }
  var names = ['toString', 'valueOf'];
  for (var i = 0; i < 2; i++) {
    var f = v[names[i]];
    if (typeof f === 'function') { var r2 = f.call(v); if (!isObject(r2)) return r2; }
  }
  throw TE('Cannot convert object to primitive value');
}
function requireString(v, what) {
  var p = toPrimitiveString(v);
  if (typeof p !== 'string') throw TE((what || 'value') + ' must be a string');
  return p;
}
function toNumber(v) { return +v; }
function toIntegerWithTruncation(v) {
  var n = toNumber(v);
  if (n !== n || n === Infinity || n === -Infinity) throw RE('invalid number ' + StringCtor(n));
  return MathTrunc(n) + 0;
}
function toPositiveIntegerWithTruncation(v, what) {
  var n = toIntegerWithTruncation(v);
  if (n <= 0) throw RE((what || 'value') + ' must be positive');
  return n;
}
function toIntegerIfIntegral(v) {
  var n = toNumber(v);
  if (!NumberIsInteger(n)) throw RE('value must be an integer: ' + StringCtor(n));
  return n + 0;
}
function toIntegerOrInfinityT(v) {
  var n = toNumber(v);
  if (n !== n) return 0;
  if (n === Infinity || n === -Infinity) return n;
  return MathTrunc(n) + 0;
}
function padN(n, w) { var s = StringCtor(MathAbs(n)); while (s.length < w) s = '0' + s; return s; }

// ---- options
function getOptionsObject(o) {
  if (o === undefined) return ObjectCreate(null);
  if (isObject(o)) return o;
  throw TE('options must be an object');
}
function getOption(options, prop, values, dflt) {
  var v = options[prop];
  if (v === undefined) return dflt;
  if (typeof v === 'symbol') throw TE(prop + ' must be a string');
  v = StringCtor(v);
  if (values && values.indexOf(v) < 0) throw RE(prop + ' must be one of ' + values.join(', ') + ', not ' + v);
  return v;
}
function getBoolOption(options, prop, dflt) {
  var v = options[prop];
  return v === undefined ? dflt : !!v;
}
var ROUNDING_MODES = ['ceil', 'floor', 'expand', 'trunc', 'halfCeil', 'halfFloor', 'halfExpand', 'halfTrunc', 'halfEven'];
function getRoundingModeOption(options, dflt) { return getOption(options, 'roundingMode', ROUNDING_MODES, dflt); }
function getRoundingIncrementOption(options) {
  var v = options.roundingIncrement;
  if (v === undefined) return 1;
  var n = toIntegerWithTruncation(v);
  if (n < 1 || n > 1e9) throw RE('roundingIncrement out of range');
  return n;
}
function getOverflowOption(options) { return getOption(options, 'overflow', ['constrain', 'reject'], 'constrain'); }
function getDisambiguationOption(options) { return getOption(options, 'disambiguation', ['compatible', 'earlier', 'later', 'reject'], 'compatible'); }
function getOffsetOption(options, dflt) { return getOption(options, 'offset', ['prefer', 'use', 'ignore', 'reject'], dflt); }
function getCalendarNameOption(options) { return getOption(options, 'calendarName', ['auto', 'always', 'never', 'critical'], 'auto'); }
function getTimeZoneNameOption(options) { return getOption(options, 'timeZoneName', ['auto', 'never', 'critical'], 'auto'); }
function getOffsetDisplayOption(options) { return getOption(options, 'offset', ['auto', 'never'], 'auto'); }
function getFractionalSecondDigitsOption(options) {
  var v = options.fractionalSecondDigits;
  if (v === undefined) return 'auto';
  if (typeof v !== 'number') {
    if (typeof v === 'symbol') throw TE('fractionalSecondDigits must be a number or "auto"');
    if (StringCtor(v) !== 'auto') throw RE('fractionalSecondDigits must be "auto" or 0-9');
    return 'auto';
  }
  if (v !== v || v === Infinity || v === -Infinity) throw RE('fractionalSecondDigits must be finite');
  var d = MathFloor(v);
  if (d < 0 || d > 9) throw RE('fractionalSecondDigits out of range');
  return d;
}
function negateRoundingMode(m) {
  return m === 'ceil' ? 'floor' : m === 'floor' ? 'ceil' : m === 'halfCeil' ? 'halfFloor' : m === 'halfFloor' ? 'halfCeil' : m;
}

// ---- units
var UNITS = ['year', 'month', 'week', 'day', 'hour', 'minute', 'second', 'millisecond', 'microsecond', 'nanosecond'];
var PLURAL = { years: 'year', months: 'month', weeks: 'week', days: 'day', hours: 'hour', minutes: 'minute', seconds: 'second', milliseconds: 'millisecond', microseconds: 'microsecond', nanoseconds: 'nanosecond' };
var UNIT_NS = { day: NS_PER_DAY, hour: 3600000000000, minute: 60000000000, second: 1000000000, millisecond: 1000000, microsecond: 1000, nanosecond: 1 };
var UNIT_INDEX = { year: 0, month: 1, week: 2, day: 3, hour: 4, minute: 5, second: 6, millisecond: 7, microsecond: 8, nanosecond: 9 };
function getUnitOption(options, key, dflt) {
  var v = options[key];
  if (v === undefined) return dflt;
  if (typeof v === 'symbol') throw TE(key + ' must be a string');
  v = StringCtor(v);
  if (v === 'auto') return v;
  if (UNIT_INDEX[v] !== undefined && UNITS.indexOf(v) >= 0) return v;
  if (PLURAL.hasOwnProperty(v)) return PLURAL[v];
  throw RE(key + ': invalid unit ' + v);
}
// group: 'date' | 'time' | 'datetime'
function validateUnit(v, key, group, extra) {
  if (v === undefined) return;
  if (extra && extra.indexOf(v) >= 0) return;
  if (v === 'auto') throw RE(key + ' cannot be auto');
  var i = UNIT_INDEX[v];
  if (group === 'date' && i > 3) throw RE(key + ': ' + v + ' not allowed');
  if (group === 'time' && i < 4) throw RE(key + ': ' + v + ' not allowed');
}
function largerUnit(a, b) { return UNIT_INDEX[a] <= UNIT_INDEX[b] ? a : b; }
function isCalendarUnit(u) { return UNIT_INDEX[u] < 3; }
function isDateUnit(u) { return UNIT_INDEX[u] <= 3; }
function maxIncrement(u) {
  switch (u) { case 'hour': return 24; case 'minute': case 'second': return 60; case 'millisecond': case 'microsecond': case 'nanosecond': return 1000; }
  return undefined;
}
function validateIncrement(inc, dividend, inclusive) {
  var max = inclusive ? dividend : dividend - 1;
  if (inc > max) throw RE('roundingIncrement ' + inc + ' is too large');
  if (dividend % inc !== 0) throw RE('roundingIncrement ' + inc + ' does not divide ' + dividend);
}

// ---- rounding
function unsignedMode(mode, neg) {
  switch (mode) {
    case 'ceil': return neg ? 'zero' : 'inf';
    case 'floor': return neg ? 'inf' : 'zero';
    case 'expand': return 'inf';
    case 'trunc': return 'zero';
    case 'halfCeil': return neg ? 'half-zero' : 'half-inf';
    case 'halfFloor': return neg ? 'half-inf' : 'half-zero';
    case 'halfExpand': return 'half-inf';
    case 'halfTrunc': return 'half-zero';
  }
  return 'half-even';
}
// r1 <= x < r2 as the quotients q and q+1 of |x| / inc, rem the remainder:
// which one to take
function applyUnsigned(q, rem, inc, um) {
  if (rem === 0n) return q;
  if (um === 'zero') return q;
  if (um === 'inf') return q + 1n;
  var c = rem * 2n;
  if (c < inc) return q;
  if (c > inc) return q + 1n;
  if (um === 'half-zero') return q;
  if (um === 'half-inf') return q + 1n;
  return (q % 2n === 0n) ? q : q + 1n;
}
// x (BigInt) rounded to a multiple of inc (BigInt)
function roundBig(x, inc, mode) {
  var neg = x < 0n, ax = neg ? -x : x;
  var q = ax / inc, rem = ax % inc;
  var r = applyUnsigned(q, rem, inc, unsignedMode(mode, neg)) * inc;
  return neg ? -r : r;
}
function roundBigAsIfPositive(x, inc, mode) {
  var q = bdiv(x, inc), rem = x - q * inc;
  return applyUnsigned(q, rem, inc, unsignedMode(mode, false)) * inc;
}
// a Number x rounded to a multiple of inc
function roundNum(x, inc, mode) {
  var neg = x < 0, ax = neg ? -x : x;
  var q = MathFloor(ax / inc), rem = ax - q * inc;
  var um = unsignedMode(mode, neg), r;
  if (rem === 0 || um === 'zero') r = q;
  else if (um === 'inf') r = q + 1;
  else {
    var c = rem * 2;
    if (c < inc) r = q; else if (c > inc) r = q + 1;
    else if (um === 'half-zero') r = q; else if (um === 'half-inf') r = q + 1;
    else r = (q % 2 === 0) ? q : q + 1;
  }
  r = r * inc;
  return neg ? -r : r + 0;
}

// ---- ISO dates
function isLeap(y) { return (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0; }
function daysInMonth(y, m) { return m === 2 ? (isLeap(y) ? 29 : 28) : (m === 4 || m === 6 || m === 9 || m === 11) ? 30 : 31; }
function epochDays(y, m, d) {
  y += fdiv(m - 1, 12); m = mod(m - 1, 12) + 1;
  var yy = m <= 2 ? y - 1 : y;
  var era = MathFloor(yy / 400);
  var yoe = yy - era * 400;
  var mp = m > 2 ? m - 3 : m + 9;
  var doy = MathFloor((153 * mp + 2) / 5) + d - 1;
  var doe = yoe * 365 + MathFloor(yoe / 4) - MathFloor(yoe / 100) + doy;
  return era * 146097 + doe - 719468;
}
function fromEpochDays(z) {
  z += 719468;
  var era = MathFloor(z / 146097);
  var doe = z - era * 146097;
  var yoe = MathFloor((doe - MathFloor(doe / 1460) + MathFloor(doe / 36524) - MathFloor(doe / 146096)) / 365);
  var doy = doe - (365 * yoe + MathFloor(yoe / 4) - MathFloor(yoe / 100));
  var mp = MathFloor((5 * doy + 2) / 153);
  var d = doy - MathFloor((153 * mp + 2) / 5) + 1;
  var m = mp < 10 ? mp + 3 : mp - 9;
  var y = yoe + era * 400 + (m <= 2 ? 1 : 0);
  return { year: y, month: m, day: d };
}
function isoDate(y, m, d) { return { year: y, month: m, day: d }; }
function isValidISODate(y, m, d) { return m >= 1 && m <= 12 && d >= 1 && d <= daysInMonth(y, m); }
function regulateISODate(y, m, d, overflow) {
  if (overflow === 'reject') {
    if (!isValidISODate(y, m, d)) throw RE('invalid date ' + y + '-' + m + '-' + d);
    return isoDate(y, m, d);
  }
  m = m < 1 ? 1 : m > 12 ? 12 : m;
  var dim = daysInMonth(y, m);
  d = d < 1 ? 1 : d > dim ? dim : d;
  return isoDate(y, m, d);
}
function balanceISOYearMonth(y, m) { return { year: y + fdiv(m - 1, 12), month: mod(m - 1, 12) + 1 }; }
function balanceISODate(y, m, d) { return fromEpochDays(epochDays(y, m, d)); }
function compareISODate(a, b) {
  if (a.year !== b.year) return a.year < b.year ? -1 : 1;
  if (a.month !== b.month) return a.month < b.month ? -1 : 1;
  if (a.day !== b.day) return a.day < b.day ? -1 : 1;
  return 0;
}
function dayOfWeek(d) { return mod(epochDays(d.year, d.month, d.day) + 3, 7) + 1; }
function dayOfYear(d) { return epochDays(d.year, d.month, d.day) - epochDays(d.year, 1, 1) + 1; }
function isoWeek(d) {
  var doy = dayOfYear(d), dow = dayOfWeek(d);
  var w = MathFloor((doy - dow + 10) / 7), y = d.year;
  if (w < 1) {
    y -= 1;
    var pdow = dayOfWeek(isoDate(y, 12, 31));
    var pdoy = isLeap(y) ? 366 : 365;
    w = MathFloor((pdoy - pdow + 10) / 7);
  } else {
    var diy = isLeap(y) ? 366 : 365;
    if (doy - dow + 10 > diy + 6 && w === 53) { }
    // weeks in this year: 53 when Jan 1 is a Thursday, or a Wednesday of a leap year
    var jan1 = dayOfWeek(isoDate(y, 1, 1));
    var weeks = (jan1 === 4 || (jan1 === 3 && isLeap(y))) ? 53 : 52;
    if (w > weeks) { w = 1; y += 1; }
  }
  return { week: w, year: y };
}
function timeRecord(h, mi, s, ms, us, ns) { return { hour: h, minute: mi, second: s, millisecond: ms, microsecond: us, nanosecond: ns }; }
var MIDNIGHT = timeRecord(0, 0, 0, 0, 0, 0);
function isValidTime(h, mi, s, ms, us, ns) {
  return h >= 0 && h <= 23 && mi >= 0 && mi <= 59 && s >= 0 && s <= 59 && ms >= 0 && ms <= 999 && us >= 0 && us <= 999 && ns >= 0 && ns <= 999;
}
function clampN(v, lo, hi) { return v < lo ? lo : v > hi ? hi : v; }
function regulateTime(h, mi, s, ms, us, ns, overflow) {
  if (overflow === 'reject') {
    if (!isValidTime(h, mi, s, ms, us, ns)) throw RE('invalid time');
    return timeRecord(h, mi, s, ms, us, ns);
  }
  return timeRecord(clampN(h, 0, 23), clampN(mi, 0, 59), clampN(s, 0, 59), clampN(ms, 0, 999), clampN(us, 0, 999), clampN(ns, 0, 999));
}
function timeToNs(t) { return ((t.hour * 60 + t.minute) * 60 + t.second) * 1e9 + t.millisecond * 1e6 + t.microsecond * 1e3 + t.nanosecond; }
function nsToTime(n) {
  // n: 0 <= n < NS_PER_DAY (a Number)
  var ns = n % 1000; n = (n - ns) / 1000;
  var us = n % 1000; n = (n - us) / 1000;
  var ms = n % 1000; n = (n - ms) / 1000;
  var s = n % 60; n = (n - s) / 60;
  var mi = n % 60; var h = (n - mi) / 60;
  return timeRecord(h, mi, s, ms, us, ns);
}
// a time plus a time duration (BigInt ns): { days, time }
function addTime(t, d) {
  var total = BI(timeToNs(t)) + d;
  var days = bdiv(total, NS_PER_DAY_N);
  return { days: Number(days), time: nsToTime(Number(total - days * NS_PER_DAY_N)) };
}
// balance a time of possibly out-of-range Number fields
function balanceTime(h, mi, s, ms, us, ns) {
  var total = BI(h) * 3600000000000n + BI(mi) * 60000000000n + BI(s) * 1000000000n + BI(ms) * 1000000n + BI(us) * 1000n + BI(ns);
  return addTime(MIDNIGHT, total);
}
function compareTime(a, b) { var x = timeToNs(a), y = timeToNs(b); return x < y ? -1 : x > y ? 1 : 0; }
function combine(date, time) { return { date: date, time: time }; }
function compareISODateTime(a, b) { var c = compareISODate(a.date, b.date); return c !== 0 ? c : compareTime(a.time, b.time); }
// epoch ns of an ISO date-time as if in UTC
function utcEpochNs(dt) {
  var d = epochDays(dt.date.year, dt.date.month, dt.date.day);
  return BI(d) * NS_PER_DAY_N + BI(timeToNs(dt.time));
}
function epochNsToDateTime(ns) {
  var days = bdiv(ns, NS_PER_DAY_N);
  var rem = Number(ns - days * NS_PER_DAY_N);
  return combine(fromEpochDays(Number(days)), nsToTime(rem));
}
function isValidEpochNs(ns) { return ns >= NS_MIN_INSTANT && ns <= NS_MAX_INSTANT; }
function checkEpochNs(ns) { if (!isValidEpochNs(ns)) throw RE('instant out of range'); return ns; }
var LIMIT_LO = NS_MIN_INSTANT - NS_PER_DAY_N, LIMIT_HI = NS_MAX_INSTANT + NS_PER_DAY_N;
function isoDateTimeWithinLimits(dt) {
  var y = dt.date.year;
  if (y < -271821 || y > 275760) return false;
  var ns = utcEpochNs(dt);
  return ns > LIMIT_LO && ns < LIMIT_HI;
}
function isoDateWithinLimits(d) { return isoDateTimeWithinLimits(combine(d, timeRecord(12, 0, 0, 0, 0, 0))); }
function checkDateTimeLimits(dt) { if (!isoDateTimeWithinLimits(dt)) throw RE('date-time out of range'); return dt; }
function checkDateLimits(d) { if (!isoDateWithinLimits(d)) throw RE('date out of range'); return d; }
function isoYearMonthWithinLimits(y, m) {
  if (y < -271821 || y > 275760) return false;
  if (y === -271821 && m < 4) return false;
  if (y === 275760 && m > 9) return false;
  return true;
}

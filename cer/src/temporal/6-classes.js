
// ---- the classes
var GETTER_HOST = {};
function getter(proto, name, fn) {
  hide(GETTER_HOST, 'g', fn);
  defineProperty(fn, 'name', { value: 'get ' + name, writable: false, enumerable: false, configurable: true });
  defineProperty(proto, name, { get: fn, set: undefined, enumerable: false, configurable: true });
}
function methods(o, fns) { for (var i = 0; i < fns.length; i++) hide(o, fns[i].name, fns[i]); }
function klass(name, C, statics, protoMethods) {
  PROTO[name] = C.prototype;
  defineProperty(C, 'prototype', { writable: false, enumerable: false, configurable: false });
  methods(C, statics);
  methods(C.prototype, protoMethods);
  tag(C.prototype, 'Temporal.' + name);
  hide(Temporal, name, C);
}
function needNew(nt, name) { if (nt === undefined) throw TE('Constructor Temporal.' + name + " requires 'new'"); }
function calArg(c) {
  if (c === undefined) return 'iso8601';
  if (typeof c !== 'string') throw TE('calendar must be a string');
  return canonCalendarStrict(c);
}
function noValueOf() { throw TE('use compare() or equals() to compare Temporal values'); }
function localeString(kind, o, locales, options, fallback) {
  if (intlHook) { var r = intlHook(kind, o, locales, options); if (r !== undefined) return r; }
  return fallback();
}
function calendarEquals(a, b) { return a === b; }
function checkCalendars(a, b) { if (a !== b) throw RE('calendars ' + a + ' and ' + b + ' differ'); }
function dateGetter(proto, kind, name, get) {
  getter(proto, name, function () { var s = slotOf(this, kind, name); return get(s); });
}
function calFields(s) { return calendarISOToDate(s.cal, s.date); }
function addCalendarDateGetters(proto, kind, names, of) {
  names.forEach(function (n) {
    getter(proto, n, function () { var s = slotOf(this, kind, n); var c = of(s); var v = c[n]; return v; });
  });
}

// ---- Duration
function Duration(years, months, weeks, days, hours, minutes, seconds, milliseconds, microseconds, nanoseconds) {
  needNew(new.target, 'Duration');
  var a = arguments, r = {};
  for (var i = 0; i < 10; i++) r[DUR_FIELDS[i]] = a[i] === undefined ? 0 : toIntegerIfIntegral(a[i]);
  return createDuration(r, new.target);
}
defineProperty(Duration, 'length', { value: 0 });
function newDuration(r) { return createDuration(r); }
function negRec(r) { var o = {}; for (var i = 0; i < 10; i++) o[DUR_FIELDS[i]] = -r[DUR_FIELDS[i]] + 0; return o; }
function durationAdd(self, other, sign) {
  var s = slotOf(self, 'Duration');
  var o = toTemporalDurationRec(other);
  if (sign < 0) o = negRec(o);
  var lu = largerUnit(defaultLargestUnit(s), defaultLargestUnit(o));
  if (isCalendarUnit(lu)) throw RE('cannot add durations with years, months or weeks without relativeTo');
  var a = toInternal24(s), b = toInternal24(o);
  var t = checkTimeDuration(a.time + b.time);
  return newDuration(fromInternal(combineDT(ZERO_DATE, t), lu));
}
function dateDurationDays(dd, plain) {
  var ymw = adjustDate(dd, 0);
  if (dateDurationSign(ymw) === 0) return dd.days;
  var later = calendarDateAdd(plain.cal, plain.date, ymw, 'constrain');
  return dd.days + epochDays(later.year, later.month, later.day) - epochDays(plain.date.year, plain.date.month, plain.date.day);
}
klass('Duration', Duration, [
  function from(item) { var r = toTemporalDurationRec(item); return newDuration(r); },
  function compare(one, two) {
    var a = toTemporalDurationRec(one), b = toTemporalDurationRec(two);
    var o = getOptionsObject(arguments[2]);
    var rel = getRelativeTo(o);
    var same = true;
    for (var i = 0; i < 10; i++) if (a[DUR_FIELDS[i]] !== b[DUR_FIELDS[i]]) same = false;
    if (same) return 0;
    var l1 = defaultLargestUnit(a), l2 = defaultLargestUnit(b);
    var d1 = toInternal(a), d2 = toInternal(b);
    if (rel.zoned && (UNIT_INDEX[l1] <= 3 || UNIT_INDEX[l2] <= 3)) {
      var z = rel.zoned;
      var x = addZonedDateTime(z.ns, z.tz, z.cal, d1, 'constrain'), y = addZonedDateTime(z.ns, z.tz, z.cal, d2, 'constrain');
      return x < y ? -1 : x > y ? 1 : 0;
    }
    var days1, days2;
    if (isCalendarUnit(l1) || isCalendarUnit(l2)) {
      if (!rel.plain) throw RE('relativeTo is required to compare durations with years, months or weeks');
      days1 = dateDurationDays(d1.date, rel.plain); days2 = dateDurationDays(d2.date, rel.plain);
    } else { days1 = a.days; days2 = b.days; }
    var t1 = checkTimeDuration(d1.time + BI(days1) * NS_PER_DAY_N), t2 = checkTimeDuration(d2.time + BI(days2) * NS_PER_DAY_N);
    return t1 < t2 ? -1 : t1 > t2 ? 1 : 0;
  }
], [
  function with_(like) {
    var s = slotOf(this, 'Duration', 'Duration.prototype.with');
    var p = toPartialDuration(like), r = {};
    for (var i = 0; i < 10; i++) { var k = DUR_FIELDS[i]; r[k] = p[k] !== undefined ? p[k] : s[k]; }
    return newDuration(r);
  },
  function negated() { var s = slotOf(this, 'Duration'); return newDuration(negRec(s)); },
  function abs() { var s = slotOf(this, 'Duration'), r = {}; for (var i = 0; i < 10; i++) r[DUR_FIELDS[i]] = MathAbs(s[DUR_FIELDS[i]]); return newDuration(r); },
  function add(other) { return durationAdd(this, other, 1); },
  function subtract(other) { return durationAdd(this, other, -1); },
  function round(roundTo) {
    var s = slotOf(this, 'Duration');
    if (roundTo === undefined) throw TE('round() needs an argument');
    var o;
    if (typeof roundTo === 'string') { o = ObjectCreate(null); o.smallestUnit = roundTo; }
    else o = getOptionsObject(roundTo);
    var smallestPresent = true, largestPresent = true;
    var largest = getUnitOption(o, 'largestUnit', undefined);
    var rel = getRelativeTo(o);
    var inc = getRoundingIncrementOption(o);
    var mode = getRoundingModeOption(o, 'halfExpand');
    var smallest = getUnitOption(o, 'smallestUnit', undefined);
    validateUnit(smallest, 'smallestUnit', 'datetime');
    if (smallest === undefined) { smallestPresent = false; smallest = 'nanosecond'; }
    var existing = defaultLargestUnit(s);
    var dl = largerUnit(existing, smallest);
    if (largest === undefined) { largestPresent = false; largest = dl; }
    else if (largest === 'auto') largest = dl;
    validateUnit(largest, 'largestUnit', 'datetime');
    if (!smallestPresent && !largestPresent) throw RE('smallestUnit or largestUnit is required');
    if (largerUnit(largest, smallest) !== largest) throw RE('largestUnit must be larger than smallestUnit');
    var max = maxIncrement(smallest);
    if (max !== undefined) validateIncrement(inc, max, false);
    if (inc > 1 && largest !== smallest && isDateUnit(smallest)) throw RE('roundingIncrement > 1 needs largestUnit equal to a date smallestUnit');
    var internal;
    if (rel.zoned) {
      var z = rel.zoned;
      internal = toInternal(s);
      var target = addZonedDateTime(z.ns, z.tz, z.cal, internal, 'constrain');
      internal = differenceZonedDateTimeWithRounding(z.ns, target, z.tz, z.cal, largest, inc, smallest, mode);
      if (UNIT_INDEX[largest] <= 3) largest = 'hour';
      return newDuration(fromInternal(internal, largest));
    }
    if (rel.plain) {
      var pl = rel.plain;
      internal = toInternal24(s);
      var tt = addTime(MIDNIGHT, internal.time);
      var dd = adjustDate(internal.date, tt.days);
      var td = calendarDateAdd(pl.cal, pl.date, dd, 'constrain');
      internal = differencePlainDateTimeWithRounding(combine(pl.date, MIDNIGHT), combine(td, tt.time), pl.cal, largest, inc, smallest, mode);
      return newDuration(fromInternal(internal, largest));
    }
    if (isCalendarUnit(existing) || isCalendarUnit(largest)) throw RE('relativeTo is required for years, months or weeks');
    internal = toInternal24(s);
    if (smallest === 'day') {
      var days = roundBig(internal.time, NS_PER_DAY_N * BI(inc), mode) / NS_PER_DAY_N;
      internal = combineDT(dateDuration(0, 0, 0, Number(days)), 0n);
    } else {
      internal = combineDT(ZERO_DATE, roundTimeDuration(internal.time, inc, smallest, mode));
    }
    var res = fromInternal(internal, largest);
    return newDuration(res);
  },
  function total(totalOf) {
    var s = slotOf(this, 'Duration');
    if (totalOf === undefined) throw TE('total() needs an argument');
    var o;
    if (typeof totalOf === 'string') { o = ObjectCreate(null); o.unit = totalOf; }
    else o = getOptionsObject(totalOf);
    var rel = getRelativeTo(o);
    var unit = getUnitOption(o, 'unit', undefined);
    validateUnit(unit, 'unit', 'datetime');
    if (unit === undefined) throw RE('unit is required');
    var internal;
    if (rel.zoned) {
      var z = rel.zoned;
      internal = toInternal(s);
      var target = addZonedDateTime(z.ns, z.tz, z.cal, internal, 'constrain');
      return differenceZonedDateTimeWithTotal(z.ns, target, z.tz, z.cal, unit);
    }
    if (rel.plain) {
      var pl = rel.plain;
      internal = toInternal24(s);
      var tt = addTime(MIDNIGHT, internal.time);
      var dd = adjustDate(internal.date, tt.days);
      var td = calendarDateAdd(pl.cal, pl.date, dd, 'constrain');
      return differencePlainDateTimeWithTotal(combine(pl.date, MIDNIGHT), combine(td, tt.time), pl.cal, unit);
    }
    var lu = defaultLargestUnit(s);
    if (isCalendarUnit(lu) || isCalendarUnit(unit)) throw RE('relativeTo is required for years, months or weeks');
    internal = toInternal24(s);
    return totalTimeDuration(internal.time, unit);
  },
  function toString() {
    var s = slotOf(this, 'Duration');
    var o = getOptionsObject(arguments[0]);
    var digits = getFractionalSecondDigitsOption(o);
    var mode = getRoundingModeOption(o, 'trunc');
    var smallest = getUnitOption(o, 'smallestUnit', undefined);
    validateUnit(smallest, 'smallestUnit', 'time');
    if (smallest === 'hour' || smallest === 'minute') throw RE('smallestUnit must be seconds or smaller');
    var pr = secondsPrecision(smallest, digits);
    if (pr.unit === 'nanosecond' && pr.inc === 1) return durationToString(s, pr.precision);
    var lu = defaultLargestUnit(s);
    var internal = toInternal(s);
    var t = roundTimeDuration(internal.time, pr.inc, pr.unit, mode);
    var rd = fromInternal(combineDT(internal.date, t), largerUnit(lu, 'second'));
    if (!isValidDuration(rd)) throw RE('duration out of range');
    return durationToString(rd, pr.precision);
  },
  function toJSON() { var s = slotOf(this, 'Duration'); return durationToString(s, 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'Duration'), self = this, a = arguments;
    return localeString('Duration', self, a[0], a[1], function () { return durationToString(s, 'auto'); });
  },
  function valueOf() { noValueOf(); }
]);
defineProperty(Duration.prototype.with_, 'name', { value: 'with' });
hide(Duration.prototype, 'with', Duration.prototype.with_);
delete Duration.prototype.with_;
DUR_FIELDS.forEach(function (n) { getter(Duration.prototype, n, function () { return slotOf(this, 'Duration', n)[n]; }); });
getter(Duration.prototype, 'sign', function () { return durationSignOf(slotOf(this, 'Duration', 'sign')); });
getter(Duration.prototype, 'blank', function () { return durationSignOf(slotOf(this, 'Duration', 'blank')) === 0; });

// ---- Instant
function Instant(epochNanoseconds) {
  needNew(new.target, 'Instant');
  var ns = toBigIntT(epochNanoseconds);
  if (!isValidEpochNs(ns)) throw RE('epochNanoseconds out of range');
  return createInstant(ns, new.target);
}
function instantAddOrSub(self, like, sign) {
  var s = slotOf(self, 'Instant');
  var d = toTemporalDurationRec(like);
  if (sign < 0) d = negRec(d);
  var lu = defaultLargestUnit(d);
  if (UNIT_INDEX[lu] <= 3) throw RE('an Instant cannot add years, months, weeks or days');
  var i = toInternal24(d);
  return createInstant(addInstant(s.ns, i.time));
}
function instantDiff(op, self, other, options) {
  var s = slotOf(self, 'Instant');
  var ons = toTemporalInstantNs(other);
  var o = getOptionsObject(options);
  var st = getDifferenceSettings(op, o, 'time', [], 'nanosecond', 'second');
  var internal = differenceInstant(s.ns, ons, st.inc, st.smallest, st.mode);
  var r = fromInternal(internal, st.largest);
  if (op === 'since') r = negRec(r);
  return newDuration(r);
}
var INSTANT_MAX_INC = { hour: 24, minute: 1440, second: 86400, millisecond: 86400000, microsecond: 86400000000, nanosecond: 86400000000000 };
klass('Instant', Instant, [
  function from(item) { return createInstant(toTemporalInstantNs(item)); },
  function fromEpochMilliseconds(epochMilliseconds) {
    var n = toNumber(epochMilliseconds);
    if (!NumberIsInteger(n)) throw RE('epochMilliseconds must be an integer');
    var ns = BI(n) * 1000000n;
    if (!isValidEpochNs(ns)) throw RE('epochMilliseconds out of range');
    return createInstant(ns);
  },
  function fromEpochNanoseconds(epochNanoseconds) {
    var ns = toBigIntT(epochNanoseconds);
    if (!isValidEpochNs(ns)) throw RE('epochNanoseconds out of range');
    return createInstant(ns);
  },
  function compare(one, two) { var a = toTemporalInstantNs(one), b = toTemporalInstantNs(two); return a < b ? -1 : a > b ? 1 : 0; }
], [
  function add(temporalDurationLike) { return instantAddOrSub(this, temporalDurationLike, 1); },
  function subtract(temporalDurationLike) { return instantAddOrSub(this, temporalDurationLike, -1); },
  function until(other) { return instantDiff('until', this, other, arguments[1]); },
  function since(other) { return instantDiff('since', this, other, arguments[1]); },
  function round(roundTo) {
    var s = slotOf(this, 'Instant');
    var r = getRoundTo(roundTo, 'time', undefined, function (u, inc) { validateIncrement(inc, INSTANT_MAX_INC[u], true); });
    return createInstant(roundInstantNs(s.ns, r.inc, r.smallest, r.mode));
  },
  function equals(other) { var s = slotOf(this, 'Instant'); return s.ns === toTemporalInstantNs(other); },
  function toString() {
    var s = slotOf(this, 'Instant');
    var o = getOptionsObject(arguments[0]);
    var digits = getFractionalSecondDigitsOption(o);
    var mode = getRoundingModeOption(o, 'trunc');
    var smallest = getUnitOption(o, 'smallestUnit', undefined);
    var zone = o.timeZone;
    if (zone !== undefined) zone = toTimeZoneIdentifier(zone);
    validateUnit(smallest, 'smallestUnit', 'time');
    if (smallest === 'hour') throw RE('smallestUnit cannot be hour');
    var pr = secondsPrecision(smallest, digits);
    var ns = roundInstantNs(s.ns, pr.inc, pr.unit, mode);
    return instantToString(ns, zone, pr.precision);
  },
  function toJSON() { var s = slotOf(this, 'Instant'); return instantToString(s.ns, undefined, 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'Instant'), a = arguments;
    return localeString('Instant', this, a[0], a[1], function () { return instantToString(s.ns, undefined, 'auto'); });
  },
  function valueOf() { noValueOf(); },
  function toZonedDateTimeISO(timeZone) {
    var s = slotOf(this, 'Instant');
    var z = toTimeZoneIdentifier(timeZone);
    return createZoned(s.ns, z, 'iso8601');
  }
]);
getter(Instant.prototype, 'epochMilliseconds', function () { var s = slotOf(this, 'Instant', 'epochMilliseconds'); return Number(bdiv(s.ns, 1000000n)); });
getter(Instant.prototype, 'epochNanoseconds', function () { return slotOf(this, 'Instant', 'epochNanoseconds').ns; });

// ---- PlainTime
function PlainTime() {
  needNew(new.target, 'PlainTime');
  var a = arguments, v = [];
  for (var i = 0; i < 6; i++) v.push(a[i] === undefined ? 0 : toIntegerWithTruncation(a[i]));
  if (!isValidTime(v[0], v[1], v[2], v[3], v[4], v[5])) throw RE('invalid time');
  return createTime(timeRecord(v[0], v[1], v[2], v[3], v[4], v[5]), new.target);
}
function timeAddOrSub(self, like, sign) {
  var s = slotOf(self, 'PlainTime');
  var d = toTemporalDurationRec(like);
  if (sign < 0) d = negRec(d);
  var i = toInternal(d);
  return createTime(addTime(s.time, i.time).time);
}
function timeDiff(op, self, other, options) {
  var s = slotOf(self, 'PlainTime');
  var t = toTemporalTime(other);
  var o = getOptionsObject(options);
  var st = getDifferenceSettings(op, o, 'time', [], 'nanosecond', 'hour');
  var td = differenceTime(s.time, t);
  td = roundTimeDuration(td, st.inc, st.smallest, st.mode);
  var r = fromInternal(combineDT(ZERO_DATE, td), st.largest);
  if (op === 'since') r = negRec(r);
  return newDuration(r);
}
klass('PlainTime', PlainTime, [
  function from(item) { return createTime(toTemporalTime(item, arguments[1])); },
  function compare(one, two) { return compareTime(toTemporalTime(one), toTemporalTime(two)); }
], [
  function add(temporalDurationLike) { return timeAddOrSub(this, temporalDurationLike, 1); },
  function subtract(temporalDurationLike) { return timeAddOrSub(this, temporalDurationLike, -1); },
  function with_(temporalTimeLike) {
    var s = slotOf(this, 'PlainTime', 'PlainTime.prototype.with');
    requirePartial(temporalTimeLike);
    var p = toTimeRecordFields(temporalTimeLike, true), t = s.time;
    function pick(k) { return p[k] !== undefined ? p[k] : t[k]; }
    var ov = readOverflow(arguments[1]);
    return createTime(regulateTime(pick('hour'), pick('minute'), pick('second'), pick('millisecond'), pick('microsecond'), pick('nanosecond'), ov));
  },
  function until(other) { return timeDiff('until', this, other, arguments[1]); },
  function since(other) { return timeDiff('since', this, other, arguments[1]); },
  function round(roundTo) {
    var s = slotOf(this, 'PlainTime');
    var r = getRoundTo(roundTo, 'time', undefined, function (u, inc) { validateIncrement(inc, maxIncrement(u), false); });
    return createTime(roundTime(s.time, r.inc, r.smallest, r.mode).time);
  },
  function equals(other) { var s = slotOf(this, 'PlainTime'); return compareTime(s.time, toTemporalTime(other)) === 0; },
  function toString() {
    var s = slotOf(this, 'PlainTime');
    var o = getOptionsObject(arguments[0]);
    var digits = getFractionalSecondDigitsOption(o);
    var mode = getRoundingModeOption(o, 'trunc');
    var smallest = getUnitOption(o, 'smallestUnit', undefined);
    validateUnit(smallest, 'smallestUnit', 'time');
    if (smallest === 'hour') throw RE('smallestUnit cannot be hour');
    var pr = secondsPrecision(smallest, digits);
    return formatTimeString(roundTime(s.time, pr.inc, pr.unit, mode).time, pr.precision);
  },
  function toJSON() { return formatTimeString(slotOf(this, 'PlainTime').time, 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'PlainTime'), a = arguments;
    return localeString('PlainTime', this, a[0], a[1], function () { return formatTimeString(s.time, 'auto'); });
  },
  function valueOf() { noValueOf(); }
]);
function fixWith(C) {
  var f = C.prototype.with_;
  defineProperty(f, 'name', { value: 'with' });
  delete C.prototype.with_;
  hide(C.prototype, 'with', f);
}
fixWith(PlainTime);
TIME_FIELDS.forEach(function (n) {
  getter(PlainTime.prototype, n, function () { return slotOf(this, 'PlainTime', n).time[n]; });
});

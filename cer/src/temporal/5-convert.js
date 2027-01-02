
// ---- creating objects
var Temporal = {};
var PROTO = {};
function protoFrom(nt, kind) {
  if (nt === undefined) return PROTO[kind];
  var p = nt.prototype;
  return isObject(p) ? p : PROTO[kind];
}
function make(kind, rec, nt) {
  var o = create(protoFrom(nt, kind));
  rec.k = kind;
  SLOTS.set(o, rec);
  return o;
}
function createDate(d, cal, nt) {
  if (!isoDateWithinLimits(d)) throw RE('date out of range');
  return make('PlainDate', { date: d, cal: cal }, nt);
}
function createDateTime(dt, cal, nt) {
  if (!isoDateTimeWithinLimits(dt)) throw RE('date-time out of range');
  return make('PlainDateTime', { date: dt.date, time: dt.time, cal: cal }, nt);
}
function createTime(t, nt) { return make('PlainTime', { time: t }, nt); }
function createYearMonth(d, cal, nt) {
  if (!isoYearMonthWithinLimits(d.year, d.month)) throw RE('year-month out of range');
  return make('PlainYearMonth', { date: d, cal: cal }, nt);
}
function createMonthDay(d, cal, nt) {
  if (!isoDateWithinLimits(d)) throw RE('month-day out of range');
  return make('PlainMonthDay', { date: d, cal: cal }, nt);
}
function createInstant(ns, nt) {
  if (!isValidEpochNs(ns)) throw RE('instant out of range');
  return make('Instant', { ns: ns }, nt);
}
function createZoned(ns, zone, cal, nt) {
  if (!isValidEpochNs(ns)) throw RE('instant out of range');
  return make('ZonedDateTime', { ns: ns, tz: zone, cal: cal }, nt);
}
function createDuration(r, nt) {
  if (!isValidDuration(r)) throw RE('invalid duration');
  var rec = {};
  for (var i = 0; i < 10; i++) rec[DUR_FIELDS[i]] = r[DUR_FIELDS[i]] + 0;
  return make('Duration', rec, nt);
}
function dtOf(s) { return combine(s.date, s.time); }
function zdtDateTime(s) { return isoDateTimeFor(s.tz, s.ns); }

// ---- ToTemporal…
function toTimeRecordFields(item, partial) {
  var names = ['hour', 'microsecond', 'millisecond', 'minute', 'nanosecond', 'second'], r = {}, any = false;
  for (var i = 0; i < 6; i++) {
    var v = item[names[i]];
    if (v !== undefined) { r[names[i]] = toIntegerWithTruncation(v); any = true; }
    else if (!partial) r[names[i]] = 0;
  }
  if (!any) throw TE('no time properties');
  return r;
}
function readOverflow(options) { return getOverflowOption(getOptionsObject(options)); }
function toTemporalTime(item, options) {
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined) {
      if (s.k === 'PlainTime') { readOverflow(options); return s.time; }
      if (s.k === 'PlainDateTime') { readOverflow(options); return s.time; }
      if (s.k === 'ZonedDateTime') { var dt = zdtDateTime(s); readOverflow(options); return dt.time; }
    }
    var r = toTimeRecordFields(item, false);
    var ov = readOverflow(options);
    return regulateTime(r.hour, r.minute, r.second, r.millisecond, r.microsecond, r.nanosecond, ov);
  }
  if (typeof item !== 'string') throw TE('cannot convert to a PlainTime');
  var pr = parseISODateTime(item, 'time');
  readOverflow(options);
  return pr.time;
}
function toTimeOrMidnight(item) { return item === undefined ? MIDNIGHT : toTemporalTime(item); }
var DATE_NAMES = ['year', 'month', 'monthCode', 'day'];
function toTemporalDate(item, options) {
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined) {
      if (s.k === 'PlainDate') { readOverflow(options); return createDate(s.date, s.cal); }
      if (s.k === 'ZonedDateTime') { var dt = zdtDateTime(s); readOverflow(options); return createDate(dt.date, s.cal); }
      if (s.k === 'PlainDateTime') { readOverflow(options); return createDate(s.date, s.cal); }
    }
    var cal = getTemporalCalendarFromItem(item);
    var f = prepareCalendarFields(cal, item, DATE_NAMES, [], []);
    var ov = readOverflow(options);
    return createDate(calendarDateFromFields(cal, f, ov), cal);
  }
  if (typeof item !== 'string') throw TE('cannot convert to a PlainDate');
  var r = parseISODateTime(item, 'datetime');
  var c = r.calendar === undefined ? 'iso8601' : r.calendar;
  readOverflow(options);
  return createDate(isoDate(r.year, r.month, r.day), c);
}
function interpretDateTimeFields(cal, f, ov) {
  var d = calendarDateFromFields(cal, f, ov);
  var t = regulateTime(f.hour, f.minute, f.second, f.millisecond, f.microsecond, f.nanosecond, ov);
  return combine(d, t);
}
function toTemporalDateTime(item, options) {
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined) {
      if (s.k === 'PlainDateTime') { readOverflow(options); return createDateTime(dtOf(s), s.cal); }
      if (s.k === 'ZonedDateTime') { var dt = zdtDateTime(s); readOverflow(options); return createDateTime(dt, s.cal); }
      if (s.k === 'PlainDate') { readOverflow(options); return createDateTime(combine(s.date, MIDNIGHT), s.cal); }
    }
    var cal = getTemporalCalendarFromItem(item);
    var f = prepareCalendarFields(cal, item, DATE_NAMES, TIME_FIELDS, []);
    var ov = readOverflow(options);
    return createDateTime(interpretDateTimeFields(cal, f, ov), cal);
  }
  if (typeof item !== 'string') throw TE('cannot convert to a PlainDateTime');
  var r = parseISODateTime(item, 'datetime');
  var c = r.calendar === undefined ? 'iso8601' : r.calendar;
  readOverflow(options);
  return createDateTime(combine(isoDate(r.year, r.month, r.day), r.time || MIDNIGHT), c);
}
function matchMinutesFor(r) { return !(r.offset !== undefined && r.offset.hasSec); }
function toTemporalZoned(item, options) {
  var offBeh = 'option', matchMin = false, zone, offsetStr, cal, date, time, dis, offOpt;
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined && s.k === 'ZonedDateTime') {
      var o = getOptionsObject(options);
      getDisambiguationOption(o); getOffsetOption(o, 'reject'); getOverflowOption(o);
      return createZoned(s.ns, s.tz, s.cal);
    }
    cal = getTemporalCalendarFromItem(item);
    var f = prepareCalendarFields(cal, item, DATE_NAMES, TIME_FIELDS.concat(['offset', 'timeZone']), ['timeZone']);
    zone = f.timeZone; offsetStr = f.offset;
    var o2 = getOptionsObject(options);
    dis = getDisambiguationOption(o2); offOpt = getOffsetOption(o2, 'reject');
    var ov = getOverflowOption(o2);
    if (offsetStr === undefined) offBeh = 'wall';
    var dt = interpretDateTimeFields(cal, f, ov);
    date = dt.date; time = dt.time;
  } else {
    if (typeof item !== 'string') throw TE('cannot convert to a ZonedDateTime');
    var r = parseISODateTime(item, 'zoned');
    zone = zoneFromParsed(r.tzAnn);
    offsetStr = r.offset;
    if (r.z) offBeh = 'exact';
    else if (offsetStr === undefined) offBeh = 'wall';
    matchMin = matchMinutesFor(r);
    cal = r.calendar === undefined ? 'iso8601' : r.calendar;
    var o3 = getOptionsObject(options);
    dis = getDisambiguationOption(o3); offOpt = getOffsetOption(o3, 'reject'); getOverflowOption(o3);
    date = isoDate(r.year, r.month, r.day);
    time = r.time === undefined ? 'start-of-day' : r.time;
    if (offsetStr !== undefined) offsetStr = offsetStr.ns;
  }
  var offNs = 0;
  if (offBeh === 'option') offNs = typeof offsetStr === 'number' ? offsetStr : parseOffsetString(offsetStr, true);
  var ns = interpretISODateTimeOffset(date, time, offBeh, offNs, zone, dis, offOpt, matchMin);
  return createZoned(ns, zone, cal);
}
function toTemporalYearMonth(item, options) {
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined && s.k === 'PlainYearMonth') { readOverflow(options); return createYearMonth(s.date, s.cal); }
    var cal = getTemporalCalendarFromItem(item);
    var f = prepareCalendarFields(cal, item, ['year', 'month', 'monthCode'], [], []);
    var ov = readOverflow(options);
    return createYearMonth(calendarYearMonthFromFields(cal, f, ov), cal);
  }
  if (typeof item !== 'string') throw TE('cannot convert to a PlainYearMonth');
  var r = parseISODateTime(item, 'yearmonth');
  var c = r.calendar === undefined ? 'iso8601' : r.calendar;
  if (r.ymOnly && c !== 'iso8601') throw RE('a year-month string with a calendar needs a day: ' + item);
  readOverflow(options);
  var d = isoDate(r.year, r.month, r.day === undefined ? 1 : r.day);
  if (!isoYearMonthWithinLimits(d.year, d.month)) throw RE('year-month out of range');
  var rf = isoDateToFields(c, d, 'year-month');
  return createYearMonth(calendarYearMonthFromFields(c, rf, 'constrain'), c);
}
function toTemporalMonthDay(item, options) {
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined && s.k === 'PlainMonthDay') { readOverflow(options); return createMonthDay(s.date, s.cal); }
    var cal = getTemporalCalendarFromItem(item);
    var f = prepareCalendarFields(cal, item, DATE_NAMES, [], []);
    var ov = readOverflow(options);
    return createMonthDay(calendarMonthDayFromFields(cal, f, ov), cal);
  }
  if (typeof item !== 'string') throw TE('cannot convert to a PlainMonthDay');
  var r = parseISODateTime(item, 'monthday');
  var c = r.calendar === undefined ? 'iso8601' : r.calendar;
  readOverflow(options);
  if (c === 'iso8601') return createMonthDay(isoDate(1972, r.month, r.day), c);
  if (r.mdOnly) throw RE('a month-day string with a calendar needs a year: ' + item);
  var d = isoDate(r.year, r.month, r.day);
  if (!isoDateWithinLimits(d)) throw RE('date out of range');
  var rf = isoDateToFields(c, d, 'month-day');
  return createMonthDay(calendarMonthDayFromFields(c, rf, 'constrain'), c);
}
function toBigIntT(v) {
  var p = isObject(v) ? toPrimitiveNumber(v) : v;
  switch (typeof p) {
    case 'bigint': return p;
    case 'boolean': return p ? 1n : 0n;
    case 'string': return BI(p);
  }
  throw TE('cannot convert ' + (typeof p) + ' to a BigInt');
}
function toPrimitiveNumber(v) {
  var ex = v[Symbol.toPrimitive];
  if (ex !== undefined && ex !== null) {
    if (typeof ex !== 'function') throw TE('@@toPrimitive is not callable');
    var r = ex.call(v, 'number');
    if (isObject(r)) throw TE('Cannot convert object to primitive value');
    return r;
  }
  var names = ['valueOf', 'toString'];
  for (var i = 0; i < 2; i++) { var f = v[names[i]]; if (typeof f === 'function') { var r2 = f.call(v); if (!isObject(r2)) return r2; } }
  throw TE('Cannot convert object to primitive value');
}
function toTemporalInstantNs(item) {
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined && (s.k === 'Instant' || s.k === 'ZonedDateTime')) return s.ns;
    item = toPrimitiveString(item);
  }
  if (typeof item !== 'string') throw TE('cannot convert to an Instant');
  var r = parseISODateTime(item, 'instant');
  var off = r.z ? 0 : r.offset.ns;
  var dt = combine(isoDate(r.year, r.month, r.day), r.time);
  var ns = utcEpochNs(dt) - BI(off);
  checkISODaysRange(epochNsToDateTime(ns).date);
  if (!isValidEpochNs(ns)) throw RE('instant out of range');
  return ns;
}
function toTemporalDurationRec(item) {
  if (isObject(item)) {
    var s = SLOTS.get(item);
    if (s !== undefined && s.k === 'Duration') return s;
    var p = toPartialDuration(item);
    var r = durRec(0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    for (var i = 0; i < 10; i++) if (p[DUR_FIELDS[i]] !== undefined) r[DUR_FIELDS[i]] = p[DUR_FIELDS[i]];
    if (!isValidDuration(r)) throw RE('invalid duration');
    return r;
  }
  if (typeof item !== 'string') throw TE('cannot convert to a Duration');
  return parseDurationString(item);
}
function toPartialDuration(item) {
  if (!isObject(item)) throw TE('duration-like must be an object');
  var r = {}, any = false;
  for (var i = 0; i < 10; i++) {
    var k = DUR_FIELDS_SORTED[i], v = item[k];
    if (v !== undefined) { r[k] = toIntegerIfIntegral(v); any = true; }
  }
  if (!any) throw TE('no duration properties');
  return r;
}
function isPartialTemporalObject(v) {
  if (!isObject(v)) return false;
  var s = SLOTS.get(v);
  if (s !== undefined && s.k !== 'Duration' && s.k !== 'Instant') return false;
  if (v.calendar !== undefined) return false;
  if (v.timeZone !== undefined) return false;
  return true;
}
function requirePartial(v) { if (!isPartialTemporalObject(v)) throw TE('invalid argument: a partial Temporal-like object is required'); }
function getRelativeTo(options) {
  var v = options.relativeTo;
  if (v === undefined) return {};
  var offBeh = 'option', matchMin = false, zone, offsetStr, cal, date, time;
  if (isObject(v)) {
    var s = SLOTS.get(v);
    if (s !== undefined) {
      if (s.k === 'ZonedDateTime') return { zoned: s };
      if (s.k === 'PlainDate') return { plain: s };
      if (s.k === 'PlainDateTime') return { plain: { k: 'PlainDate', date: s.date, cal: s.cal } };
    }
    cal = getTemporalCalendarFromItem(v);
    var f = prepareCalendarFields(cal, v, DATE_NAMES, TIME_FIELDS.concat(['offset', 'timeZone']), []);
    var dt = interpretDateTimeFields(cal, f, 'constrain');
    zone = f.timeZone; offsetStr = f.offset;
    if (offsetStr === undefined) offBeh = 'wall';
    date = dt.date; time = dt.time;
  } else {
    if (typeof v !== 'string') throw TE('relativeTo must be a string or an object');
    var r = parseISODateTime(v, 'relative');
    offsetStr = r.offset;
    if (r.tzAnn === undefined) {
      if (r.z) throw RE('relativeTo with Z needs a time zone annotation');
    } else {
      zone = zoneFromParsed(r.tzAnn);
      if (r.z) offBeh = 'exact';
      else if (offsetStr === undefined) offBeh = 'wall';
      matchMin = matchMinutesFor(r);
    }
    cal = r.calendar === undefined ? 'iso8601' : r.calendar;
    date = isoDate(r.year, r.month, r.day);
    time = r.time === undefined ? 'start-of-day' : r.time;
    if (offsetStr !== undefined) offsetStr = offsetStr.ns;
  }
  if (zone === undefined) {
    if (!isoDateWithinLimits(date)) throw RE('date out of range');
    return { plain: { k: 'PlainDate', date: date, cal: cal } };
  }
  var offNs = 0;
  if (offBeh === 'option') offNs = typeof offsetStr === 'number' ? offsetStr : parseOffsetString(offsetStr, true);
  var ns = interpretISODateTimeOffset(date, time, offBeh, offNs, zone, 'compatible', 'reject', matchMin);
  if (!isValidEpochNs(ns)) throw RE('instant out of range');
  return { zoned: { k: 'ZonedDateTime', ns: ns, tz: zone, cal: cal } };
}
// options of until / since: { largest, smallest, inc, mode }
function getDifferenceSettings(op, options, group, disallowed, fallbackSmallest, defaultLargest) {
  var largest = getUnitOption(options, 'largestUnit', undefined);
  var inc = getRoundingIncrementOption(options);
  var mode = getRoundingModeOption(options, 'trunc');
  var smallest = getUnitOption(options, 'smallestUnit', undefined);
  validateUnit(largest, 'largestUnit', group, ['auto']);
  if (largest === undefined) largest = 'auto';
  if (disallowed.indexOf(largest) >= 0) throw RE('largestUnit ' + largest + ' not allowed');
  validateUnit(smallest, 'smallestUnit', group);
  if (smallest === undefined) smallest = fallbackSmallest;
  if (disallowed.indexOf(smallest) >= 0) throw RE('smallestUnit ' + smallest + ' not allowed');
  var dl = largerUnit(defaultLargest, smallest);
  if (largest === 'auto') largest = dl;
  if (largerUnit(largest, smallest) !== largest) throw RE('largestUnit must be larger than smallestUnit');
  var max = maxIncrement(smallest);
  if (max !== undefined) validateIncrement(inc, max, false);
  if (op === 'since') mode = negateRoundingMode(mode);
  return { largest: largest, smallest: smallest, inc: inc, mode: mode };
}
function roundTime(t, inc, unit, mode) {
  var q = BI(timeToNs(t));
  var r = roundBig(q, BI(UNIT_NS[unit]) * BI(inc), mode);
  if (unit === 'day') return { days: Number(r / NS_PER_DAY_N), time: MIDNIGHT };
  return addTime(MIDNIGHT, r);
}
function roundISODateTime(dt, inc, unit, mode) {
  var rt = roundTime(dt.time, inc, unit, mode);
  return combine(addDaysToISODate(dt.date, rt.days), rt.time);
}
function roundInstantNs(ns, inc, unit, mode) { return roundBigAsIfPositive(ns, BI(UNIT_NS[unit]) * BI(inc), mode); }
function isoDateTimeToString(dt, cal, precision, showCal) {
  return formatDateString(dt.date) + 'T' + formatTimeString(dt.time, precision) + formatCalendarAnnotation(cal, showCal);
}
function formatOffsetFull(ns) { return formatOffsetNs(ns, true); }
function instantToString(ns, zone, precision) {
  var outZone = zone === undefined ? 'UTC' : zone;
  var off = offsetNsFor(outZone, ns);
  var dt = epochNsToDateTime(ns + BI(off));
  var s = formatDateString(dt.date) + 'T' + formatTimeString(dt.time, precision);
  return s + (zone === undefined ? 'Z' : formatOffsetRounded(off));
}
// the rounding options of round(): { smallest, inc, mode }
function getRoundTo(roundTo, group, extra, maxOf) {
  if (roundTo === undefined) throw TE('round() needs an argument');
  var o;
  if (typeof roundTo === 'string') { o = ObjectCreate(null); o.smallestUnit = roundTo; }
  else o = getOptionsObject(roundTo);
  var inc = getRoundingIncrementOption(o);
  var mode = getRoundingModeOption(o, 'halfExpand');
  var smallest = getUnitOption(o, 'smallestUnit', undefined);
  if (smallest === undefined) throw RE('smallestUnit is required');
  validateUnit(smallest, 'smallestUnit', group, extra);
  maxOf(smallest, inc);
  return { smallest: smallest, inc: inc, mode: mode };
}
function readToStringPrecision(o) {
  var digits = getFractionalSecondDigitsOption(o);
  return digits;
}

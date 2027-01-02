
// ---- time zones: an identifier string, either an offset (±HH:MM) or a
// name of the IANA database as the database spells it
var UTC_SPELLED = { 'utc': 'UTC', 'etc/utc': 'Etc/UTC', 'gmt': 'GMT', 'etc/gmt': 'Etc/GMT' };
function namedZone(name) {
  var low = name.toLowerCase();
  if (UTC_SPELLED.hasOwnProperty(low)) return UTC_SPELLED[low];
  var sp = tz(8, name);
  return sp === undefined || sp === '' ? undefined : sp;
}
function isOffsetZone(id) { var c = id.charCodeAt(0); return c === 43 || c === 45; }
function parseTimeZoneIdentifier(str) {
  var p = new P(str);
  var r = parseTZIdentifierAt(p);
  if (r === undefined || !p.eof()) return undefined;
  return r;
}
function zoneFromParsed(r) {
  if (r.offset !== undefined) return formatOffsetNs(r.offset.ns, false);
  var n = namedZone(r.name);
  if (n === undefined) throw RE('unknown time zone ' + r.name);
  return n;
}
function toTimeZoneIdentifier(v) {
  if (isObject(v)) {
    var s = SLOTS.get(v);
    if (s !== undefined && s.k === 'ZonedDateTime') return s.tz;
  }
  if (typeof v !== 'string') throw TE('time zone must be a string');
  var r = parseTimeZoneIdentifier(v);
  if (r !== undefined) return zoneFromParsed(r);
  var pr;
  try { pr = parseDateTimeString(v, false); } catch (e) { pr = undefined; }
  if (pr === undefined) { try { pr = parseTimeOnly(v); } catch (e2) { pr = undefined; } }
  if (pr === undefined) { pr = parseYearMonthOnly(v) || parseMonthDayOnly(v); }
  if (pr === undefined) throw RE('invalid time zone ' + v);
  if (pr.tzAnn !== undefined) return zoneFromParsed(pr.tzAnn);
  if (pr.z) return 'UTC';
  if (pr.offset !== undefined) {
    if (pr.offset.hasSec) throw RE('a time zone offset must be whole minutes: ' + v);
    return formatOffsetNs(pr.offset.ns, false);
  }
  throw RE('invalid time zone ' + v);
}
function timeZoneEquals(a, b) {
  if (a === b) return true;
  var ao = isOffsetZone(a), bo = isOffsetZone(b);
  if (ao || bo) {
    if (ao && bo) return parseOffsetString(a, false) === parseOffsetString(b, false);
    return false;
  }
  return tz(5, a) === tz(5, b);
}
function offsetNsFor(zone, ns) {
  if (isOffsetZone(zone)) return parseOffsetString(zone, false);
  var ms = Number(bdiv(ns, 1000000n));
  return tz(1, zone, ms) * 1e6;
}
function isoDateTimeFor(zone, ns) {
  return epochNsToDateTime(ns + BI(offsetNsFor(zone, ns)));
}
function checkISODaysRange(d) {
  if (MathAbs(epochDays(d.year, d.month, d.day)) > 100000000) throw RE('date out of range');
}
function possibleEpochNs(zone, dt) {
  var utc = utcEpochNs(dt), out = [];
  if (isOffsetZone(zone)) {
    out.push(utc - BI(parseOffsetString(zone, false)));
  } else {
    var before = offsetNsFor(zone, utc - NS_PER_DAY_N), after = offsetNsFor(zone, utc + NS_PER_DAY_N);
    var cands = before === after ? [before] : [before, after];
    for (var i = 0; i < cands.length; i++) {
      var c = utc - BI(cands[i]);
      if (offsetNsFor(zone, c) === cands[i]) out.push(c);
    }
    if (out.length === 2 && out[0] > out[1]) out.reverse();
  }
  for (var k = 0; k < out.length; k++) if (!isValidEpochNs(out[k])) throw RE('instant out of range');
  return out;
}
function addDaysToISODate(d, n) { return fromEpochDays(epochDays(d.year, d.month, d.day) + n); }
function disambiguate(possible, zone, dt, dis) {
  var n = possible.length;
  if (n === 1) return possible[0];
  if (n > 1) {
    if (dis === 'earlier' || dis === 'compatible') return possible[0];
    if (dis === 'later') return possible[n - 1];
    throw RE('ambiguous local time in ' + zone);
  }
  if (dis === 'reject') throw RE('local time does not exist in ' + zone);
  var utc = utcEpochNs(dt);
  var dayBefore = utc - NS_PER_DAY_N;
  if (!isValidEpochNs(dayBefore)) throw RE('instant out of range');
  var offBefore = offsetNsFor(zone, dayBefore);
  var dayAfter = utc + NS_PER_DAY_N;
  if (!isValidEpochNs(dayAfter)) throw RE('instant out of range');
  var offAfter = offsetNsFor(zone, dayAfter);
  var nanos = offAfter - offBefore;
  if (dis === 'earlier') {
    var et = addTime(dt.time, BI(-nanos));
    var edt = combine(addDaysToISODate(dt.date, et.days), et.time);
    return possibleEpochNs(zone, edt)[0];
  }
  var lt = addTime(dt.time, BI(nanos));
  var ldt = combine(addDaysToISODate(dt.date, lt.days), lt.time);
  var pl = possibleEpochNs(zone, ldt);
  return pl[pl.length - 1];
}
function epochNsFor(zone, dt, dis) { return disambiguate(possibleEpochNs(zone, dt), zone, dt, dis); }
function nextTransition(zone, ns) {
  if (isOffsetZone(zone)) return null;
  // the database counts seconds; a change at s is after ns when s*1e9 > ns
  var s = Number(bdiv(ns, 1000000000n));
  var t = tz(6, zone, s);
  if (t !== t) return null;
  var r = BI(t) * 1000000000n;
  if (r > NS_MAX_INSTANT) return null;
  return r;
}
function prevTransition(zone, ns) {
  if (isOffsetZone(zone)) return null;
  var s = Number(bdiv(ns + 999999999n, 1000000000n));
  var t = tz(7, zone, s);
  if (t !== t) return null;
  var r = BI(t) * 1000000000n;
  if (r < NS_MIN_INSTANT) return null;
  return r;
}
function startOfDay(zone, date) {
  var dt = combine(date, MIDNIGHT);
  var possible = possibleEpochNs(zone, dt);
  if (possible.length > 0) return possible[0];
  var utc = utcEpochNs(dt);
  var r = nextTransition(zone, utc - NS_PER_DAY_N);
  return r;
}
function interpretISODateTimeOffset(date, time, offsetBehaviour, offsetNs, zone, dis, offsetOpt, matchMinutes) {
  if (time === 'start-of-day') return startOfDay(zone, date);
  var dt = combine(date, time);
  if (offsetBehaviour === 'wall' || (offsetBehaviour === 'option' && offsetOpt === 'ignore')) return epochNsFor(zone, dt, dis);
  if (offsetBehaviour === 'exact' || (offsetBehaviour === 'option' && offsetOpt === 'use')) {
    var bal = epochNsToDateTime(utcEpochNs(dt) - BI(offsetNs));
    checkISODaysRange(bal.date);
    var ens = utcEpochNs(dt) - BI(offsetNs);
    if (!isValidEpochNs(ens)) throw RE('instant out of range');
    return ens;
  }
  checkISODaysRange(date);
  var utc = utcEpochNs(dt);
  var possible = possibleEpochNs(zone, dt);
  for (var i = 0; i < possible.length; i++) {
    var cand = Number(utc - possible[i]);
    if (cand === offsetNs) return possible[i];
    if (matchMinutes && roundNum(cand, 60e9, 'halfExpand') === offsetNs) return possible[i];
  }
  if (offsetOpt === 'reject') throw RE('offset ' + formatOffsetNs(offsetNs, true) + ' is not valid in ' + zone);
  return disambiguate(possible, zone, dt, dis);
}

// ---- calendars
var CALENDARS = ['iso8601'];
function canonCalendarStrict(id) {
  var low = id.toLowerCase();
  if (CAL_ALIASES.hasOwnProperty(low)) low = CAL_ALIASES[low];
  if (CALENDARS.indexOf(low) < 0) throw RE('unknown calendar ' + id);
  return low;
}
var CAL_ALIASES = { 'islamicc': 'islamic-civil', 'ethiopic-amete-alem': 'ethioaa' };
function toCalendarIdentifier(v) {
  if (isObject(v)) {
    var s = SLOTS.get(v);
    if (s !== undefined && s.cal !== undefined) return s.cal;
  }
  if (typeof v !== 'string') throw TE('calendar must be a string');
  var low = v.toLowerCase();
  if (CAL_ALIASES.hasOwnProperty(low)) low = CAL_ALIASES[low];
  if (CALENDARS.indexOf(low) >= 0) return low;
  var r;
  r = parseDateTimeString(v, false) || parseTimeOnly(v) || parseYearMonthOnly(v) || parseMonthDayOnly(v);
  if (r === undefined) throw RE('invalid calendar ' + v);
  return r.calendar === undefined ? 'iso8601' : canonCalendarStrict(r.calendar);
}
function getTemporalCalendarFromItem(item) {
  var s = SLOTS.get(item);
  if (s !== undefined && s.cal !== undefined) return s.cal;
  var c = item.calendar;
  if (c === undefined) return 'iso8601';
  return toCalendarIdentifier(c);
}
function isISO(cal) { return cal === 'iso8601'; }
function calendarUsesEras(cal) { return !isISO(cal) && CAL_HOOKS.usesEras(cal); }
// hooks a non-ISO calendar module fills in
var CAL_HOOKS = { usesEras: function () { return false; } };

function monthCodeOf(m) { return 'M' + padN(m, 2); }
function parseMonthCode(mc) {
  var ok = mc.length >= 3 && mc.length <= 4 && mc.charCodeAt(0) === 77 && isDigit(mc.charCodeAt(1)) && isDigit(mc.charCodeAt(2)) && (mc.length === 3 || mc.charCodeAt(3) === 76);
  if (!ok) throw RE('invalid monthCode ' + mc);
  var n = +mc.slice(1, 3), leap = mc.length === 4;
  if (n === 0 && !leap) throw RE('invalid monthCode ' + mc);
  return { month: n, leap: leap };
}
function toMonthCode(v) {
  var p = toPrimitiveString(v);
  if (typeof p !== 'string') throw TE('monthCode must be a string');
  parseMonthCode(p);
  return p;
}
function toOffsetString(v) {
  var p = toPrimitiveString(v);
  if (typeof p !== 'string') throw TE('offset must be a string');
  if (parseOffsetString(p, true) === undefined) throw RE('invalid offset ' + p);
  return p;
}
var FIELD_CONVERT = {
  era: function (v) { var p = toPrimitiveString(v); if (typeof p !== 'string') throw TE('era must be a string'); return p; },
  eraYear: toIntegerWithTruncation, year: toIntegerWithTruncation,
  month: function (v) { return toPositiveIntegerWithTruncation(v, 'month'); },
  monthCode: toMonthCode,
  day: function (v) { return toPositiveIntegerWithTruncation(v, 'day'); },
  hour: toIntegerWithTruncation, minute: toIntegerWithTruncation, second: toIntegerWithTruncation,
  millisecond: toIntegerWithTruncation, microsecond: toIntegerWithTruncation, nanosecond: toIntegerWithTruncation,
  offset: toOffsetString, timeZone: toTimeZoneIdentifier
};
var TIME_FIELDS = ['hour', 'minute', 'second', 'millisecond', 'microsecond', 'nanosecond'];
// required: an array of names, or 'partial'
function prepareCalendarFields(cal, obj, calNames, nonCalNames, required) {
  var names = calNames.concat(nonCalNames);
  if (calendarUsesEras(cal) && calNames.indexOf('year') >= 0) names.push('era', 'eraYear');
  names.sort();
  var res = {}, any = false, prev;
  for (var i = 0; i < names.length; i++) {
    var n = names[i];
    if (n === prev) continue;
    prev = n;
    var v = obj[n];
    if (v !== undefined) {
      any = true;
      res[n] = FIELD_CONVERT[n](v);
    } else if (required !== 'partial') {
      if (required.indexOf(n) >= 0) throw TE('missing required property ' + n);
      if (TIME_FIELDS.indexOf(n) >= 0) res[n] = 0;
    }
  }
  if (required === 'partial' && !any) throw TE('no recognized properties');
  return res;
}
// CalendarResolveFields for ISO 8601; type 'date' | 'year-month' | 'month-day'
function resolveFieldsISO(f, type) {
  if ((type === 'date' || type === 'year-month') && f.year === undefined) throw TE('year is required');
  if ((type === 'date' || type === 'month-day') && f.day === undefined) throw TE('day is required');
  var mc = f.monthCode;
  if (mc === undefined) {
    if (f.month === undefined) throw TE('month or monthCode is required');
    return;
  }
  var pm = parseMonthCode(mc);
  if (pm.leap || pm.month > 12) throw RE('invalid monthCode for the ISO 8601 calendar: ' + mc);
  if (f.month !== undefined && f.month !== pm.month) throw RE('month and monthCode do not agree');
  f.month = pm.month;
}
function calendarDateFromFields(cal, f, overflow) {
  if (!isISO(cal)) return CAL_HOOKS.dateFromFields(cal, f, overflow);
  resolveFieldsISO(f, 'date');
  var d = regulateISODate(f.year, f.month, f.day, overflow);
  return checkDateLimits(d);
}
function calendarYearMonthFromFields(cal, f, overflow) {
  if (!isISO(cal)) return CAL_HOOKS.yearMonthFromFields(cal, f, overflow);
  resolveFieldsISO(f, 'year-month');
  var d = regulateISODate(f.year, f.month, 1, overflow);
  if (!isoYearMonthWithinLimits(d.year, d.month)) throw RE('year-month out of range');
  return d;
}
function calendarMonthDayFromFields(cal, f, overflow) {
  if (!isISO(cal)) return CAL_HOOKS.monthDayFromFields(cal, f, overflow);
  resolveFieldsISO(f, 'month-day');
  var d = regulateISODate(f.year === undefined ? 1972 : f.year, f.month, f.day, overflow);
  return isoDate(1972, d.month, d.day);
}
// the calendar's view of an ISO date
function calendarISOToDate(cal, d) {
  if (!isISO(cal)) return CAL_HOOKS.isoToDate(cal, d);
  var w = isoWeek(d);
  return {
    era: undefined, eraYear: undefined, year: d.year, month: d.month, monthCode: monthCodeOf(d.month), day: d.day,
    dayOfWeek: dayOfWeek(d), dayOfYear: dayOfYear(d), weekOfYear: w.week, yearOfWeek: w.year, daysInWeek: 7,
    daysInMonth: daysInMonth(d.year, d.month), daysInYear: isLeap(d.year) ? 366 : 365, monthsInYear: 12, inLeapYear: isLeap(d.year)
  };
}
function isoDateToFields(cal, d, type) {
  var c = calendarISOToDate(cal, d), f = {};
  if (type !== 'month-day') {
    if (calendarUsesEras(cal)) { f.era = c.era; f.eraYear = c.eraYear; }
    f.year = c.year;
  }
  if (type !== 'month-day') f.month = c.month;
  f.monthCode = c.monthCode;
  if (type !== 'year-month') f.day = c.day;
  return f;
}
function calendarFieldKeysToIgnore(cal, keys) {
  if (!isISO(cal)) return CAL_HOOKS.fieldKeysToIgnore(cal, keys);
  var out = [];
  for (var i = 0; i < keys.length; i++) {
    var k = keys[i];
    out.push(k);
    if (k === 'month') out.push('monthCode');
    else if (k === 'monthCode') out.push('month');
  }
  return out;
}
function calendarMergeFields(cal, fields, add) {
  var addKeys = [];
  for (var k in add) if (add[k] !== undefined) addKeys.push(k);
  var ignore = calendarFieldKeysToIgnore(cal, addKeys), merged = {};
  for (var k2 in fields) if (fields[k2] !== undefined && ignore.indexOf(k2) < 0) merged[k2] = fields[k2];
  for (var i = 0; i < addKeys.length; i++) merged[addKeys[i]] = add[addKeys[i]];
  return merged;
}
function calendarDateAdd(cal, d, dur, overflow) {
  if (!isISO(cal)) return CAL_HOOKS.dateAdd(cal, d, dur, overflow);
  var ym = balanceISOYearMonth(d.year + dur.years, d.month + dur.months);
  var r = regulateISODate(ym.year, ym.month, d.day, overflow);
  r = addDaysToISODate(r, dur.weeks * 7 + dur.days);
  return checkDateLimits(r);
}
function isoDateSurpasses(sign, y1, m1, d1, two) {
  if (y1 !== two.year) { if (sign * (y1 - two.year) > 0) return true; }
  else if (m1 !== two.month) { if (sign * (m1 - two.month) > 0) return true; }
  else if (d1 !== two.day) { if (sign * (d1 - two.day) > 0) return true; }
  return false;
}
function dateDuration(y, m, w, d) { return { years: y, months: m, weeks: w, days: d }; }
var ZERO_DATE = dateDuration(0, 0, 0, 0);
function calendarDateUntil(cal, one, two, largest) {
  if (!isISO(cal)) return CAL_HOOKS.dateUntil(cal, one, two, largest);
  var sign = -compareISODate(one, two);
  if (sign === 0) return dateDuration(0, 0, 0, 0);
  var years = 0, months = 0;
  if (largest === 'year' || largest === 'month') {
    var cy = two.year - one.year;
    if (cy !== 0) cy -= sign;
    while (!isoDateSurpasses(sign, one.year + cy, one.month, one.day, two)) { years = cy; cy += sign; }
    var cm = sign;
    var inter = balanceISOYearMonth(one.year + years, one.month + cm);
    while (!isoDateSurpasses(sign, inter.year, inter.month, one.day, two)) {
      months = cm; cm += sign;
      inter = balanceISOYearMonth(inter.year, inter.month + sign);
    }
    if (largest === 'month') { months += years * 12; years = 0; }
  }
  var im = balanceISOYearMonth(one.year + years, one.month + months);
  var constrained = regulateISODate(im.year, im.month, one.day, 'constrain');
  var weeks = 0;
  var days = epochDays(two.year, two.month, two.day) - epochDays(constrained.year, constrained.month, constrained.day);
  if (largest === 'week') { weeks = MathTrunc(days / 7); days = days % 7 + 0; weeks += 0; }
  return dateDuration(years, months, weeks, days);
}

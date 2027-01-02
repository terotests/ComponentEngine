
// ---- PlainDate
var CAL_DATE_GETTERS = ['era', 'eraYear', 'year', 'month', 'monthCode', 'day', 'dayOfWeek', 'dayOfYear', 'weekOfYear', 'yearOfWeek', 'daysInWeek', 'daysInMonth', 'daysInYear', 'monthsInYear', 'inLeapYear'];
function PlainDate(isoYear, isoMonth, isoDay) {
  needNew(new.target, 'PlainDate');
  var y = toIntegerWithTruncation(isoYear), m = toIntegerWithTruncation(isoMonth), d = toIntegerWithTruncation(isoDay);
  var cal = calArg(arguments[3]);
  if (!isValidISODate(y, m, d)) throw RE('invalid date');
  return createDate(isoDate(y, m, d), cal, new.target);
}
function dateAddOrSub(self, like, options, sign) {
  var s = slotOf(self, 'PlainDate');
  var d = toTemporalDurationRec(like);
  if (sign < 0) d = negRec(d);
  var dd = toDateDurationWithoutTime(d);
  var ov = readOverflow(options);
  return createDate(calendarDateAdd(s.cal, s.date, dd, ov), s.cal);
}
function dateDiff(op, self, other, options) {
  var s = slotOf(self, 'PlainDate');
  var os = SLOTS.get(toTemporalDate(other));
  checkCalendars(s.cal, os.cal);
  var o = getOptionsObject(options);
  var st = getDifferenceSettings(op, o, 'date', [], 'day', 'day');
  if (compareISODate(s.date, os.date) === 0) return newDuration(durRec(0, 0, 0, 0, 0, 0, 0, 0, 0, 0));
  var dd = calendarDateUntil(s.cal, s.date, os.date, st.largest);
  var dur = combineDT(dd, 0n);
  if (!(st.smallest === 'day' && st.inc === 1)) {
    var a = combine(s.date, MIDNIGHT), b = combine(os.date, MIDNIGHT);
    dur = roundRelativeDuration(dur, utcEpochNs(b), a, undefined, s.cal, st.largest, st.inc, st.smallest, st.mode);
  }
  var r = fromInternal(dur, 'day');
  if (op === 'since') r = negRec(r);
  return newDuration(r);
}
function dateToString(s, show) { return formatDateString(s.date) + formatCalendarAnnotation(s.cal, show); }
klass('PlainDate', PlainDate, [
  function from(item) { return toTemporalDate(item, arguments[1]); },
  function compare(one, two) { var a = SLOTS.get(toTemporalDate(one)), b = SLOTS.get(toTemporalDate(two)); return compareISODate(a.date, b.date); }
], [
  function toPlainYearMonth() {
    var s = slotOf(this, 'PlainDate');
    var f = isoDateToFields(s.cal, s.date, 'year-month');
    return createYearMonth(calendarYearMonthFromFields(s.cal, f, 'constrain'), s.cal);
  },
  function toPlainMonthDay() {
    var s = slotOf(this, 'PlainDate');
    var f = isoDateToFields(s.cal, s.date, 'month-day');
    return createMonthDay(calendarMonthDayFromFields(s.cal, f, 'constrain'), s.cal);
  },
  function add(temporalDurationLike) { return dateAddOrSub(this, temporalDurationLike, arguments[1], 1); },
  function subtract(temporalDurationLike) { return dateAddOrSub(this, temporalDurationLike, arguments[1], -1); },
  function with_(temporalDateLike) {
    var s = slotOf(this, 'PlainDate', 'PlainDate.prototype.with');
    requirePartial(temporalDateLike);
    var f = isoDateToFields(s.cal, s.date, 'date');
    var p = prepareCalendarFields(s.cal, temporalDateLike, DATE_NAMES, [], 'partial');
    f = calendarMergeFields(s.cal, f, p);
    var ov = readOverflow(arguments[1]);
    return createDate(calendarDateFromFields(s.cal, f, ov), s.cal);
  },
  function withCalendar(calendarLike) {
    var s = slotOf(this, 'PlainDate');
    if (calendarLike === undefined) throw TE('calendar is required');
    return createDate(s.date, toCalendarIdentifier(calendarLike));
  },
  function until(other) { return dateDiff('until', this, other, arguments[1]); },
  function since(other) { return dateDiff('since', this, other, arguments[1]); },
  function equals(other) {
    var s = slotOf(this, 'PlainDate');
    var o = SLOTS.get(toTemporalDate(other));
    return compareISODate(s.date, o.date) === 0 && s.cal === o.cal;
  },
  function toPlainDateTime() {
    var s = slotOf(this, 'PlainDate');
    var t = toTimeOrMidnight(arguments[0]);
    return createDateTime(combine(s.date, t), s.cal);
  },
  function toZonedDateTime(item) {
    var s = slotOf(this, 'PlainDate');
    var zone, tt;
    if (isObject(item)) {
      var tzl = item.timeZone;
      if (tzl === undefined) zone = toTimeZoneIdentifier(item);
      else { zone = toTimeZoneIdentifier(tzl); tt = item.plainTime; }
    } else zone = toTimeZoneIdentifier(item);
    var ns;
    if (tt === undefined) ns = startOfDay(zone, s.date);
    else {
      var t = toTemporalTime(tt);
      var dt = combine(s.date, t);
      checkDateTimeLimits(dt);
      ns = epochNsFor(zone, dt, 'compatible');
    }
    return createZoned(ns, zone, s.cal);
  },
  function toString() {
    var s = slotOf(this, 'PlainDate');
    var o = getOptionsObject(arguments[0]);
    return dateToString(s, getCalendarNameOption(o));
  },
  function toJSON() { return dateToString(slotOf(this, 'PlainDate'), 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'PlainDate'), a = arguments;
    return localeString('PlainDate', this, a[0], a[1], function () { return dateToString(s, 'auto'); });
  },
  function valueOf() { noValueOf(); }
]);
fixWith(PlainDate);
getter(PlainDate.prototype, 'calendarId', function () { return slotOf(this, 'PlainDate', 'calendarId').cal; });
addCalendarDateGetters(PlainDate.prototype, 'PlainDate', CAL_DATE_GETTERS, calFields);

// ---- PlainDateTime
function PlainDateTime(isoYear, isoMonth, isoDay) {
  needNew(new.target, 'PlainDateTime');
  var a = arguments;
  var y = toIntegerWithTruncation(isoYear), m = toIntegerWithTruncation(isoMonth), d = toIntegerWithTruncation(isoDay);
  var t = [];
  for (var i = 3; i < 9; i++) t.push(a[i] === undefined ? 0 : toIntegerWithTruncation(a[i]));
  var cal = calArg(a[9]);
  if (!isValidISODate(y, m, d)) throw RE('invalid date');
  if (!isValidTime(t[0], t[1], t[2], t[3], t[4], t[5])) throw RE('invalid time');
  return createDateTime(combine(isoDate(y, m, d), timeRecord(t[0], t[1], t[2], t[3], t[4], t[5])), cal, new.target);
}
function dtAddOrSub(self, like, options, sign) {
  var s = slotOf(self, 'PlainDateTime');
  var d = toTemporalDurationRec(like);
  if (sign < 0) d = negRec(d);
  var ov = readOverflow(options);
  var i = toInternal24(d);
  var tr = addTime(s.time, i.time);
  var dd = adjustDate(i.date, tr.days);
  var ad = calendarDateAdd(s.cal, s.date, dd, ov);
  return createDateTime(combine(ad, tr.time), s.cal);
}
function dtDiff(op, self, other, options) {
  var s = slotOf(self, 'PlainDateTime');
  var os = SLOTS.get(toTemporalDateTime(other));
  checkCalendars(s.cal, os.cal);
  var o = getOptionsObject(options);
  var st = getDifferenceSettings(op, o, 'datetime', [], 'nanosecond', 'day');
  var a = dtOf(s), b = dtOf(os);
  if (compareISODateTime(a, b) === 0) return newDuration(durRec(0, 0, 0, 0, 0, 0, 0, 0, 0, 0));
  var internal = differencePlainDateTimeWithRounding(a, b, s.cal, st.largest, st.inc, st.smallest, st.mode);
  var r = fromInternal(internal, st.largest);
  if (op === 'since') r = negRec(r);
  return newDuration(r);
}
function dayMaxOf(u, inc) { if (u === 'day') validateIncrement(inc, 1, true); else validateIncrement(inc, maxIncrement(u), false); }
klass('PlainDateTime', PlainDateTime, [
  function from(item) { return toTemporalDateTime(item, arguments[1]); },
  function compare(one, two) { var a = SLOTS.get(toTemporalDateTime(one)), b = SLOTS.get(toTemporalDateTime(two)); return compareISODateTime(dtOf(a), dtOf(b)); }
], [
  function with_(temporalDateTimeLike) {
    var s = slotOf(this, 'PlainDateTime', 'PlainDateTime.prototype.with');
    requirePartial(temporalDateTimeLike);
    var f = isoDateToFields(s.cal, s.date, 'date');
    for (var i = 0; i < 6; i++) f[TIME_FIELDS[i]] = s.time[TIME_FIELDS[i]];
    var p = prepareCalendarFields(s.cal, temporalDateTimeLike, DATE_NAMES, TIME_FIELDS, 'partial');
    f = calendarMergeFields(s.cal, f, p);
    var ov = readOverflow(arguments[1]);
    return createDateTime(interpretDateTimeFields(s.cal, f, ov), s.cal);
  },
  function withPlainTime() {
    var s = slotOf(this, 'PlainDateTime');
    return createDateTime(combine(s.date, toTimeOrMidnight(arguments[0])), s.cal);
  },
  function withCalendar(calendarLike) {
    var s = slotOf(this, 'PlainDateTime');
    if (calendarLike === undefined) throw TE('calendar is required');
    return createDateTime(dtOf(s), toCalendarIdentifier(calendarLike));
  },
  function add(temporalDurationLike) { return dtAddOrSub(this, temporalDurationLike, arguments[1], 1); },
  function subtract(temporalDurationLike) { return dtAddOrSub(this, temporalDurationLike, arguments[1], -1); },
  function until(other) { return dtDiff('until', this, other, arguments[1]); },
  function since(other) { return dtDiff('since', this, other, arguments[1]); },
  function round(roundTo) {
    var s = slotOf(this, 'PlainDateTime');
    var r = getRoundTo(roundTo, 'time', ['day'], dayMaxOf);
    if (r.smallest === 'nanosecond' && r.inc === 1) return createDateTime(dtOf(s), s.cal);
    return createDateTime(roundISODateTime(dtOf(s), r.inc, r.smallest, r.mode), s.cal);
  },
  function equals(other) {
    var s = slotOf(this, 'PlainDateTime');
    var o = SLOTS.get(toTemporalDateTime(other));
    return compareISODateTime(dtOf(s), dtOf(o)) === 0 && s.cal === o.cal;
  },
  function toString() {
    var s = slotOf(this, 'PlainDateTime');
    var o = getOptionsObject(arguments[0]);
    var show = getCalendarNameOption(o);
    var digits = getFractionalSecondDigitsOption(o);
    var mode = getRoundingModeOption(o, 'trunc');
    var smallest = getUnitOption(o, 'smallestUnit', undefined);
    validateUnit(smallest, 'smallestUnit', 'time');
    if (smallest === 'hour') throw RE('smallestUnit cannot be hour');
    var pr = secondsPrecision(smallest, digits);
    var r = roundISODateTime(dtOf(s), pr.inc, pr.unit, mode);
    checkDateTimeLimits(r);
    return isoDateTimeToString(r, s.cal, pr.precision, show);
  },
  function toJSON() { var s = slotOf(this, 'PlainDateTime'); return isoDateTimeToString(dtOf(s), s.cal, 'auto', 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'PlainDateTime'), a = arguments;
    return localeString('PlainDateTime', this, a[0], a[1], function () { return isoDateTimeToString(dtOf(s), s.cal, 'auto', 'auto'); });
  },
  function valueOf() { noValueOf(); },
  function toZonedDateTime(temporalTimeZoneLike) {
    var s = slotOf(this, 'PlainDateTime');
    var zone = toTimeZoneIdentifier(temporalTimeZoneLike);
    var o = getOptionsObject(arguments[1]);
    var dis = getDisambiguationOption(o);
    return createZoned(epochNsFor(zone, dtOf(s), dis), zone, s.cal);
  },
  function toPlainDate() { var s = slotOf(this, 'PlainDateTime'); return createDate(s.date, s.cal); },
  function toPlainTime() { var s = slotOf(this, 'PlainDateTime'); return createTime(s.time); }
]);
fixWith(PlainDateTime);
getter(PlainDateTime.prototype, 'calendarId', function () { return slotOf(this, 'PlainDateTime', 'calendarId').cal; });
addCalendarDateGetters(PlainDateTime.prototype, 'PlainDateTime', CAL_DATE_GETTERS, calFields);
TIME_FIELDS.forEach(function (n) {
  getter(PlainDateTime.prototype, n, function () { return slotOf(this, 'PlainDateTime', n).time[n]; });
});

// ---- PlainYearMonth
function PlainYearMonth(isoYear, isoMonth) {
  needNew(new.target, 'PlainYearMonth');
  var a = arguments;
  var y = toIntegerWithTruncation(isoYear), m = toIntegerWithTruncation(isoMonth);
  var cal = calArg(a[2]);
  var ref = a[3] === undefined ? 1 : toIntegerWithTruncation(a[3]);
  if (!isValidISODate(y, m, ref)) throw RE('invalid year-month');
  return createYearMonth(isoDate(y, m, ref), cal, new.target);
}
function ymAddOrSub(self, like, options, sign) {
  var s = slotOf(self, 'PlainYearMonth');
  var d = toTemporalDurationRec(like);
  if (sign < 0) d = negRec(d);
  var ov = readOverflow(options);
  for (var i = 2; i < 10; i++) if (d[DUR_FIELDS[i]] !== 0) throw RE('a PlainYearMonth can only add years and months');
  var dd = toDateDurationWithoutTime(d);
  var f = isoDateToFields(s.cal, s.date, 'year-month');
  f.day = 1;
  var inter = calendarDateFromFields(s.cal, f, 'constrain');
  var added = calendarDateAdd(s.cal, inter, dd, ov);
  var af = isoDateToFields(s.cal, added, 'year-month');
  return createYearMonth(calendarYearMonthFromFields(s.cal, af, ov), s.cal);
}
function ymDiff(op, self, other, options) {
  var s = slotOf(self, 'PlainYearMonth');
  var os = SLOTS.get(toTemporalYearMonth(other));
  checkCalendars(s.cal, os.cal);
  var o = getOptionsObject(options);
  var st = getDifferenceSettings(op, o, 'date', ['week', 'day'], 'month', 'year');
  if (compareISODate(s.date, os.date) === 0) return newDuration(durRec(0, 0, 0, 0, 0, 0, 0, 0, 0, 0));
  var tf = isoDateToFields(s.cal, s.date, 'year-month'); tf.day = 1;
  var td = calendarDateFromFields(s.cal, tf, 'constrain');
  var of = isoDateToFields(s.cal, os.date, 'year-month'); of.day = 1;
  var od = calendarDateFromFields(s.cal, of, 'constrain');
  var dd = calendarDateUntil(s.cal, td, od, st.largest);
  var dur = combineDT(adjustDate(dd, 0, 0), 0n);
  if (!(st.smallest === 'month' && st.inc === 1)) {
    var a = combine(td, MIDNIGHT), b = combine(od, MIDNIGHT);
    dur = roundRelativeDuration(dur, utcEpochNs(b), a, undefined, s.cal, st.largest, st.inc, st.smallest, st.mode);
  }
  var r = fromInternal(dur, 'day');
  if (op === 'since') r = negRec(r);
  return newDuration(r);
}
function ymToString(s, show) {
  var out = padYear(s.date.year) + '-' + padN(s.date.month, 2);
  if (show === 'always' || show === 'critical' || s.cal !== 'iso8601') out += '-' + padN(s.date.day, 2);
  return out + formatCalendarAnnotation(s.cal, show);
}
klass('PlainYearMonth', PlainYearMonth, [
  function from(item) { return toTemporalYearMonth(item, arguments[1]); },
  function compare(one, two) { var a = SLOTS.get(toTemporalYearMonth(one)), b = SLOTS.get(toTemporalYearMonth(two)); return compareISODate(a.date, b.date); }
], [
  function with_(temporalYearMonthLike) {
    var s = slotOf(this, 'PlainYearMonth', 'PlainYearMonth.prototype.with');
    requirePartial(temporalYearMonthLike);
    var f = isoDateToFields(s.cal, s.date, 'year-month');
    var p = prepareCalendarFields(s.cal, temporalYearMonthLike, ['year', 'month', 'monthCode'], [], 'partial');
    f = calendarMergeFields(s.cal, f, p);
    var ov = readOverflow(arguments[1]);
    return createYearMonth(calendarYearMonthFromFields(s.cal, f, ov), s.cal);
  },
  function add(temporalDurationLike) { return ymAddOrSub(this, temporalDurationLike, arguments[1], 1); },
  function subtract(temporalDurationLike) { return ymAddOrSub(this, temporalDurationLike, arguments[1], -1); },
  function until(other) { return ymDiff('until', this, other, arguments[1]); },
  function since(other) { return ymDiff('since', this, other, arguments[1]); },
  function equals(other) {
    var s = slotOf(this, 'PlainYearMonth');
    var o = SLOTS.get(toTemporalYearMonth(other));
    return compareISODate(s.date, o.date) === 0 && s.cal === o.cal;
  },
  function toString() {
    var s = slotOf(this, 'PlainYearMonth');
    return ymToString(s, getCalendarNameOption(getOptionsObject(arguments[0])));
  },
  function toJSON() { return ymToString(slotOf(this, 'PlainYearMonth'), 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'PlainYearMonth'), a = arguments;
    return localeString('PlainYearMonth', this, a[0], a[1], function () { return ymToString(s, 'auto'); });
  },
  function valueOf() { noValueOf(); },
  function toPlainDate(item) {
    var s = slotOf(this, 'PlainYearMonth');
    if (!isObject(item)) throw TE('toPlainDate needs an object with day');
    var f = isoDateToFields(s.cal, s.date, 'year-month');
    var inp = prepareCalendarFields(s.cal, item, ['day'], [], []);
    var m = calendarMergeFields(s.cal, f, inp);
    return createDate(calendarDateFromFields(s.cal, m, 'constrain'), s.cal);
  }
]);
fixWith(PlainYearMonth);
getter(PlainYearMonth.prototype, 'calendarId', function () { return slotOf(this, 'PlainYearMonth', 'calendarId').cal; });
addCalendarDateGetters(PlainYearMonth.prototype, 'PlainYearMonth', ['era', 'eraYear', 'year', 'month', 'monthCode', 'daysInYear', 'daysInMonth', 'monthsInYear', 'inLeapYear'], calFields);

// ---- PlainMonthDay
function PlainMonthDay(isoMonth, isoDay) {
  needNew(new.target, 'PlainMonthDay');
  var a = arguments;
  var m = toIntegerWithTruncation(isoMonth), d = toIntegerWithTruncation(isoDay);
  var cal = calArg(a[2]);
  var ref = a[3] === undefined ? 1972 : toIntegerWithTruncation(a[3]);
  if (!isValidISODate(ref, m, d)) throw RE('invalid month-day');
  return createMonthDay(isoDate(ref, m, d), cal, new.target);
}
function mdToString(s, show) {
  var out = padN(s.date.month, 2) + '-' + padN(s.date.day, 2);
  if (show === 'always' || show === 'critical' || s.cal !== 'iso8601') out = padYear(s.date.year) + '-' + out;
  return out + formatCalendarAnnotation(s.cal, show);
}
klass('PlainMonthDay', PlainMonthDay, [
  function from(item) { return toTemporalMonthDay(item, arguments[1]); }
], [
  function with_(temporalMonthDayLike) {
    var s = slotOf(this, 'PlainMonthDay', 'PlainMonthDay.prototype.with');
    requirePartial(temporalMonthDayLike);
    var f = isoDateToFields(s.cal, s.date, 'month-day');
    var p = prepareCalendarFields(s.cal, temporalMonthDayLike, DATE_NAMES, [], 'partial');
    f = calendarMergeFields(s.cal, f, p);
    var ov = readOverflow(arguments[1]);
    return createMonthDay(calendarMonthDayFromFields(s.cal, f, ov), s.cal);
  },
  function equals(other) {
    var s = slotOf(this, 'PlainMonthDay');
    var o = SLOTS.get(toTemporalMonthDay(other));
    return compareISODate(s.date, o.date) === 0 && s.cal === o.cal;
  },
  function toString() {
    var s = slotOf(this, 'PlainMonthDay');
    return mdToString(s, getCalendarNameOption(getOptionsObject(arguments[0])));
  },
  function toJSON() { return mdToString(slotOf(this, 'PlainMonthDay'), 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'PlainMonthDay'), a = arguments;
    return localeString('PlainMonthDay', this, a[0], a[1], function () { return mdToString(s, 'auto'); });
  },
  function valueOf() { noValueOf(); },
  function toPlainDate(item) {
    var s = slotOf(this, 'PlainMonthDay');
    if (!isObject(item)) throw TE('toPlainDate needs an object with year');
    var f = isoDateToFields(s.cal, s.date, 'month-day');
    var inp = prepareCalendarFields(s.cal, item, ['year'], [], []);
    var m = calendarMergeFields(s.cal, f, inp);
    return createDate(calendarDateFromFields(s.cal, m, 'constrain'), s.cal);
  }
]);
fixWith(PlainMonthDay);
getter(PlainMonthDay.prototype, 'calendarId', function () { return slotOf(this, 'PlainMonthDay', 'calendarId').cal; });
addCalendarDateGetters(PlainMonthDay.prototype, 'PlainMonthDay', ['monthCode', 'day'], calFields);

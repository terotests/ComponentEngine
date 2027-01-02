
// ---- ZonedDateTime
function ZonedDateTime(epochNanoseconds, timeZone) {
  needNew(new.target, 'ZonedDateTime');
  var ns = toBigIntT(epochNanoseconds);
  if (!isValidEpochNs(ns)) throw RE('epochNanoseconds out of range');
  if (typeof timeZone !== 'string') throw TE('time zone must be a string');
  var r = parseTimeZoneIdentifier(timeZone);
  if (r === undefined) throw RE('invalid time zone ' + timeZone);
  var zone = zoneFromParsed(r);
  var cal = calArg(arguments[2]);
  return createZoned(ns, zone, cal, new.target);
}
function zdtAddOrSub(self, like, options, sign) {
  var s = slotOf(self, 'ZonedDateTime');
  var d = toTemporalDurationRec(like);
  if (sign < 0) d = negRec(d);
  var ov = readOverflow(options);
  var i = toInternal(d);
  return createZoned(addZonedDateTime(s.ns, s.tz, s.cal, i, ov), s.tz, s.cal);
}
function zdtDiff(op, self, other, options) {
  var s = slotOf(self, 'ZonedDateTime');
  var os = SLOTS.get(toTemporalZoned(other));
  checkCalendars(s.cal, os.cal);
  var o = getOptionsObject(options);
  var st = getDifferenceSettings(op, o, 'datetime', [], 'nanosecond', 'hour');
  var r;
  if (UNIT_INDEX[st.largest] > 3) {
    r = fromInternal(differenceInstant(s.ns, os.ns, st.inc, st.smallest, st.mode), st.largest);
  } else {
    if (!timeZoneEquals(s.tz, os.tz)) throw RE('time zones ' + s.tz + ' and ' + os.tz + ' differ');
    if (s.ns === os.ns) return newDuration(durRec(0, 0, 0, 0, 0, 0, 0, 0, 0, 0));
    r = fromInternal(differenceZonedDateTimeWithRounding(s.ns, os.ns, s.tz, s.cal, st.largest, st.inc, st.smallest, st.mode), 'hour');
  }
  if (op === 'since') r = negRec(r);
  return newDuration(r);
}
function zdtToString(s, precision, showCal, showZone, showOffset, inc, unit, mode) {
  var ns = roundInstantNs(s.ns, inc || 1, unit || 'nanosecond', mode || 'trunc');
  var off = offsetNsFor(s.tz, ns);
  var dt = epochNsToDateTime(ns + BI(off));
  var out = formatDateString(dt.date) + 'T' + formatTimeString(dt.time, precision);
  if (showOffset !== 'never') out += formatOffsetRounded(off);
  if (showZone !== 'never') out += '[' + (showZone === 'critical' ? '!' : '') + s.tz + ']';
  return out + formatCalendarAnnotation(s.cal, showCal);
}
function zdtFields(s) { return calendarISOToDate(s.cal, zdtDateTime(s).date); }
klass('ZonedDateTime', ZonedDateTime, [
  function from(item) { return toTemporalZoned(item, arguments[1]); },
  function compare(one, two) { var a = SLOTS.get(toTemporalZoned(one)), b = SLOTS.get(toTemporalZoned(two)); return a.ns < b.ns ? -1 : a.ns > b.ns ? 1 : 0; }
], [
  function with_(temporalZonedDateTimeLike) {
    var s = slotOf(this, 'ZonedDateTime', 'ZonedDateTime.prototype.with');
    requirePartial(temporalZonedDateTimeLike);
    var off = offsetNsFor(s.tz, s.ns);
    var dt = epochNsToDateTime(s.ns + BI(off));
    var f = isoDateToFields(s.cal, dt.date, 'date');
    for (var i = 0; i < 6; i++) f[TIME_FIELDS[i]] = dt.time[TIME_FIELDS[i]];
    f.offset = formatOffsetFull(off);
    var p = prepareCalendarFields(s.cal, temporalZonedDateTimeLike, DATE_NAMES, TIME_FIELDS.concat(['offset']), 'partial');
    f = calendarMergeFields(s.cal, f, p);
    var o = getOptionsObject(arguments[1]);
    var dis = getDisambiguationOption(o), offOpt = getOffsetOption(o, 'prefer'), ov = getOverflowOption(o);
    var r = interpretDateTimeFields(s.cal, f, ov);
    var newOff = parseOffsetString(f.offset, true);
    var ns = interpretISODateTimeOffset(r.date, r.time, 'option', newOff, s.tz, dis, offOpt, false);
    return createZoned(ns, s.tz, s.cal);
  },
  function withPlainTime() {
    var s = slotOf(this, 'ZonedDateTime');
    var dt = zdtDateTime(s), ns, ptl = arguments[0];
    if (ptl === undefined) ns = startOfDay(s.tz, dt.date);
    else {
      var t = toTemporalTime(ptl);
      ns = epochNsFor(s.tz, combine(dt.date, t), 'compatible');
    }
    return createZoned(ns, s.tz, s.cal);
  },
  function withTimeZone(timeZoneLike) { var s = slotOf(this, 'ZonedDateTime'); return createZoned(s.ns, toTimeZoneIdentifier(timeZoneLike), s.cal); },
  function withCalendar(calendarLike) {
    var s = slotOf(this, 'ZonedDateTime');
    if (calendarLike === undefined) throw TE('calendar is required');
    return createZoned(s.ns, s.tz, toCalendarIdentifier(calendarLike));
  },
  function add(temporalDurationLike) { return zdtAddOrSub(this, temporalDurationLike, arguments[1], 1); },
  function subtract(temporalDurationLike) { return zdtAddOrSub(this, temporalDurationLike, arguments[1], -1); },
  function until(other) { return zdtDiff('until', this, other, arguments[1]); },
  function since(other) { return zdtDiff('since', this, other, arguments[1]); },
  function round(roundTo) {
    var s = slotOf(this, 'ZonedDateTime');
    var r = getRoundTo(roundTo, 'time', ['day'], dayMaxOf);
    if (r.smallest === 'nanosecond' && r.inc === 1) return createZoned(s.ns, s.tz, s.cal);
    var dt = zdtDateTime(s), ns;
    if (r.smallest === 'day') {
      var ds = dt.date, de = addDaysToISODate(ds, 1);
      var sns = startOfDay(s.tz, ds), ens = startOfDay(s.tz, de);
      var len = ens - sns, prog = s.ns - sns;
      ns = sns + roundBig(prog, len, r.mode);
    } else {
      var rr = roundISODateTime(dt, r.inc, r.smallest, r.mode);
      var off = offsetNsFor(s.tz, s.ns);
      ns = interpretISODateTimeOffset(rr.date, rr.time, 'option', off, s.tz, 'compatible', 'prefer', false);
    }
    return createZoned(ns, s.tz, s.cal);
  },
  function equals(other) {
    var s = slotOf(this, 'ZonedDateTime');
    var o = SLOTS.get(toTemporalZoned(other));
    return s.ns === o.ns && timeZoneEquals(s.tz, o.tz) && s.cal === o.cal;
  },
  function toString() {
    var s = slotOf(this, 'ZonedDateTime');
    var o = getOptionsObject(arguments[0]);
    var showCal = getCalendarNameOption(o);
    var digits = getFractionalSecondDigitsOption(o);
    var showOffset = getOffsetDisplayOption(o);
    var mode = getRoundingModeOption(o, 'trunc');
    var smallest = getUnitOption(o, 'smallestUnit', undefined);
    var showZone = getTimeZoneNameOption(o);
    validateUnit(smallest, 'smallestUnit', 'time');
    if (smallest === 'hour') throw RE('smallestUnit cannot be hour');
    var pr = secondsPrecision(smallest, digits);
    return zdtToString(s, pr.precision, showCal, showZone, showOffset, pr.inc, pr.unit, mode);
  },
  function toJSON() { return zdtToString(slotOf(this, 'ZonedDateTime'), 'auto', 'auto', 'auto', 'auto'); },
  function toLocaleString() {
    var s = slotOf(this, 'ZonedDateTime'), a = arguments;
    return localeString('ZonedDateTime', this, a[0], a[1], function () { return zdtToString(s, 'auto', 'auto', 'auto', 'auto'); });
  },
  function valueOf() { noValueOf(); },
  function startOfDay_() {
    var s = slotOf(this, 'ZonedDateTime', 'ZonedDateTime.prototype.startOfDay');
    return createZoned(startOfDay(s.tz, zdtDateTime(s).date), s.tz, s.cal);
  },
  function getTimeZoneTransition(directionParam) {
    var s = slotOf(this, 'ZonedDateTime');
    if (directionParam === undefined) throw TE('direction is required');
    var o;
    if (typeof directionParam === 'string') { o = ObjectCreate(null); o.direction = directionParam; }
    else o = getOptionsObject(directionParam);
    var dir = getOption(o, 'direction', ['next', 'previous'], undefined);
    if (dir === undefined) throw RE('direction is required');
    if (isOffsetZone(s.tz)) return null;
    var t = dir === 'next' ? nextTransition(s.tz, s.ns) : prevTransition(s.tz, s.ns);
    return t === null ? null : createZoned(t, s.tz, s.cal);
  },
  function toInstant() { return createInstant(slotOf(this, 'ZonedDateTime').ns); },
  function toPlainDate() { var s = slotOf(this, 'ZonedDateTime'); return createDate(zdtDateTime(s).date, s.cal); },
  function toPlainTime() { var s = slotOf(this, 'ZonedDateTime'); return createTime(zdtDateTime(s).time); },
  function toPlainDateTime() { var s = slotOf(this, 'ZonedDateTime'); return createDateTime(zdtDateTime(s), s.cal); }
]);
fixWith(ZonedDateTime);
(function () {
  var f = ZonedDateTime.prototype.startOfDay_;
  defineProperty(f, 'name', { value: 'startOfDay' });
  delete ZonedDateTime.prototype.startOfDay_;
  hide(ZonedDateTime.prototype, 'startOfDay', f);
})();
getter(ZonedDateTime.prototype, 'calendarId', function () { return slotOf(this, 'ZonedDateTime', 'calendarId').cal; });
getter(ZonedDateTime.prototype, 'timeZoneId', function () { return slotOf(this, 'ZonedDateTime', 'timeZoneId').tz; });
addCalendarDateGetters(ZonedDateTime.prototype, 'ZonedDateTime', CAL_DATE_GETTERS, zdtFields);
TIME_FIELDS.forEach(function (n) {
  getter(ZonedDateTime.prototype, n, function () { return zdtDateTime(slotOf(this, 'ZonedDateTime', n)).time[n]; });
});
getter(ZonedDateTime.prototype, 'epochMilliseconds', function () { return Number(bdiv(slotOf(this, 'ZonedDateTime', 'epochMilliseconds').ns, 1000000n)); });
getter(ZonedDateTime.prototype, 'epochNanoseconds', function () { return slotOf(this, 'ZonedDateTime', 'epochNanoseconds').ns; });
getter(ZonedDateTime.prototype, 'hoursInDay', function () {
  var s = slotOf(this, 'ZonedDateTime', 'hoursInDay');
  var today = zdtDateTime(s).date, tomorrow = addDaysToISODate(today, 1);
  var a = startOfDay(s.tz, today), b = startOfDay(s.tz, tomorrow);
  return totalTimeDuration(b - a, 'hour');
});
getter(ZonedDateTime.prototype, 'offsetNanoseconds', function () { var s = slotOf(this, 'ZonedDateTime', 'offsetNanoseconds'); return offsetNsFor(s.tz, s.ns); });
getter(ZonedDateTime.prototype, 'offset', function () { var s = slotOf(this, 'ZonedDateTime', 'offset'); return formatOffsetFull(offsetNsFor(s.tz, s.ns)); });
// (the getters in the specification's order)
(function () {
  var P0 = ZonedDateTime.prototype;
  var order = ['calendarId', 'timeZoneId', 'era', 'eraYear', 'year', 'month', 'monthCode', 'day', 'hour', 'minute', 'second', 'millisecond', 'microsecond', 'nanosecond', 'epochMilliseconds', 'epochNanoseconds', 'dayOfWeek', 'dayOfYear', 'weekOfYear', 'yearOfWeek', 'hoursInDay', 'daysInWeek', 'daysInMonth', 'daysInYear', 'monthsInYear', 'inLeapYear', 'offsetNanoseconds', 'offset'];
  void order; void P0;
})();

// ---- Temporal.Now
var Now = {};
function systemZone() { var z = tz(2); if (!z) return 'UTC'; var n = namedZone(z); return n === undefined ? 'UTC' : n; }
function nowNs() { return BI(Date.now()) * 1000000n; }
function nowDateTime(tzl) {
  var zone = tzl === undefined ? systemZone() : toTimeZoneIdentifier(tzl);
  return isoDateTimeFor(zone, nowNs());
}
methods(Now, [
  function instant() { return createInstant(nowNs()); },
  function timeZoneId() { return systemZone(); },
  function zonedDateTimeISO() { var t = arguments[0]; var zone = t === undefined ? systemZone() : toTimeZoneIdentifier(t); return createZoned(nowNs(), zone, 'iso8601'); },
  function plainDateTimeISO() { return createDateTime(nowDateTime(arguments[0]), 'iso8601'); },
  function plainDateISO() { return createDate(nowDateTime(arguments[0]).date, 'iso8601'); },
  function plainTimeISO() { return createTime(nowDateTime(arguments[0]).time); }
]);
tag(Now, 'Temporal.Now');
hide(Temporal, 'Now', Now);
tag(Temporal, 'Temporal');

return {
  Temporal: Temporal,
  toInstant: function (ms) { return createInstant(BI(ms) * 1000000n); },
  slots: function (o) { return slotAny(o); },
  parseDuration: parseDurationString,
  internals: {
    isoDateTimeFor: isoDateTimeFor, offsetNsFor: offsetNsFor, calDate: calendarISOToDate, CALENDARS: CALENDARS, CAL_HOOKS: CAL_HOOKS, CAL_ALIASES: CAL_ALIASES
  }
};
})

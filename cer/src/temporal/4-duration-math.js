
// ---- durations. An internal duration is { date: {years, months, weeks,
// days}, time: BigInt nanoseconds }.
var DUR_FIELDS = ['years', 'months', 'weeks', 'days', 'hours', 'minutes', 'seconds', 'milliseconds', 'microseconds', 'nanoseconds'];
var DUR_FIELDS_SORTED = ['days', 'hours', 'microseconds', 'milliseconds', 'minutes', 'months', 'nanoseconds', 'seconds', 'weeks', 'years'];
function bigOf(n) { return BI(n); }
function timeDurationFromComponents(h, mi, s, ms, us, ns) {
  return bigOf(h) * 3600000000000n + bigOf(mi) * 60000000000n + bigOf(s) * 1000000000n + bigOf(ms) * 1000000n + bigOf(us) * 1000n + bigOf(ns);
}
function checkTimeDuration(t) { if (t > MAX_TIME_DURATION || t < -MAX_TIME_DURATION) throw RE('duration out of range'); return t; }
function durationSignOf(r) {
  for (var i = 0; i < 10; i++) { var v = r[DUR_FIELDS[i]]; if (v < 0) return -1; if (v > 0) return 1; }
  return 0;
}
function isValidDuration(r) {
  var sign = 0;
  for (var i = 0; i < 10; i++) {
    var v = r[DUR_FIELDS[i]];
    if (v !== v || v === Infinity || v === -Infinity) return false;
    if (v < 0) { if (sign > 0) return false; sign = -1; }
    else if (v > 0) { if (sign < 0) return false; sign = 1; }
  }
  if (MathAbs(r.years) >= 4294967296 || MathAbs(r.months) >= 4294967296 || MathAbs(r.weeks) >= 4294967296) return false;
  var t = bigOf(r.days) * NS_PER_DAY_N + timeDurationFromComponents(r.hours, r.minutes, r.seconds, r.milliseconds, r.microseconds, r.nanoseconds);
  return t <= MAX_TIME_DURATION && t >= -MAX_TIME_DURATION;
}
function durRec(y, mo, w, d, h, mi, s, ms, us, ns) {
  return { years: y, months: mo, weeks: w, days: d, hours: h, minutes: mi, seconds: s, milliseconds: ms, microseconds: us, nanoseconds: ns };
}
function defaultLargestUnit(r) {
  for (var i = 0; i < 10; i++) if (r[DUR_FIELDS[i]] !== 0) return UNITS[i];
  return 'nanosecond';
}
function toInternal(r) {
  return { date: dateDuration(r.years, r.months, r.weeks, r.days), time: timeDurationFromComponents(r.hours, r.minutes, r.seconds, r.milliseconds, r.microseconds, r.nanoseconds) };
}
function toInternal24(r) {
  var t = bigOf(r.days) * NS_PER_DAY_N + timeDurationFromComponents(r.hours, r.minutes, r.seconds, r.milliseconds, r.microseconds, r.nanoseconds);
  return { date: dateDuration(r.years, r.months, r.weeks, 0), time: t };
}
function toDateDurationWithoutTime(r) {
  var i = toInternal24(r);
  var days = Number(i.time / NS_PER_DAY_N);
  return dateDuration(r.years, r.months, r.weeks, days);
}
function combineDT(date, time) { return { date: date, time: time }; }
function dateDurationSign(d) {
  var a = [d.years, d.months, d.weeks, d.days];
  for (var i = 0; i < 4; i++) { if (a[i] < 0) return -1; if (a[i] > 0) return 1; }
  return 0;
}
function internalSign(i) { var s = dateDurationSign(i.date); return s !== 0 ? s : bsign(i.time); }
function adjustDate(d, days, weeks, months) {
  return dateDuration(d.years, months === undefined ? d.months : months, weeks === undefined ? d.weeks : weeks, days);
}
function fromInternal(i, largest) {
  var sign = bsign(i.time), ns = babs(i.time);
  var days = 0n, hours = 0n, minutes = 0n, seconds = 0n, ms = 0n, us = 0n;
  var li = UNIT_INDEX[largest];
  if (li <= 3) {
    us = ns / 1000n; ns %= 1000n; ms = us / 1000n; us %= 1000n; seconds = ms / 1000n; ms %= 1000n;
    minutes = seconds / 60n; seconds %= 60n; hours = minutes / 60n; minutes %= 60n; days = hours / 24n; hours %= 24n;
  } else if (li === 4) {
    us = ns / 1000n; ns %= 1000n; ms = us / 1000n; us %= 1000n; seconds = ms / 1000n; ms %= 1000n;
    minutes = seconds / 60n; seconds %= 60n; hours = minutes / 60n; minutes %= 60n;
  } else if (li === 5) {
    us = ns / 1000n; ns %= 1000n; ms = us / 1000n; us %= 1000n; seconds = ms / 1000n; ms %= 1000n;
    minutes = seconds / 60n; seconds %= 60n;
  } else if (li === 6) {
    us = ns / 1000n; ns %= 1000n; ms = us / 1000n; us %= 1000n; seconds = ms / 1000n; ms %= 1000n;
  } else if (li === 7) {
    us = ns / 1000n; ns %= 1000n; ms = us / 1000n; us %= 1000n;
  } else if (li === 8) {
    us = ns / 1000n; ns %= 1000n;
  }
  function f(b) { return sign < 0 ? -Number(b) + 0 : Number(b); }
  var r = durRec(i.date.years, i.date.months, i.date.weeks, i.date.days + f(days), f(hours), f(minutes), f(seconds), f(ms), f(us), f(ns));
  return r;
}
// a BigInt quotient a / b as the Number nearest to it
function ratioToNumber(a, b) {
  if (b < 0n) { a = -a; b = -b; }
  var neg = a < 0n; if (neg) a = -a;
  var q = a / b, r = a % b;
  if (r === 0n) return neg ? -Number(q) : Number(q);
  var s = q.toString() + '.';
  for (var k = 0; k < 40; k++) { r *= 10n; s += (r / b).toString(); r %= b; if (r === 0n) break; }
  if (r !== 0n) s += '1';
  var v = +s;
  return neg ? -v : v;
}
function totalTimeDuration(t, unit) { return ratioToNumber(t, BI(UNIT_NS[unit])); }
function roundTimeDuration(t, inc, unit, mode) { return checkTimeDuration(roundBig(t, BI(UNIT_NS[unit]) * BI(inc), mode)); }
function addInstant(ns, t) { var r = ns + t; if (!isValidEpochNs(r)) throw RE('instant out of range'); return r; }
function differenceTime(a, b) { return BI(timeToNs(b) - timeToNs(a)); }
function differenceISODateTime(a, b, cal, largest) {
  var td = differenceTime(a.time, b.time);
  var ts = bsign(td), ds = compareISODate(a.date, b.date);
  var adj = b.date;
  if (ts === ds) {
    adj = addDaysToISODate(adj, ts);
    td = td - BI(ts) * NS_PER_DAY_N;
  }
  var dl = largerUnit('day', largest);
  var dd = calendarDateUntil(cal, a.date, adj, dl);
  if (largest !== dl) {
    td = td + BI(dd.days) * NS_PER_DAY_N;
    dd = adjustDate(dd, 0);
  }
  return combineDT(dd, td);
}
function differenceZonedDateTime(ns1, ns2, zone, cal, largest) {
  if (ns1 === ns2) return combineDT(ZERO_DATE, 0n);
  var sdt = isoDateTimeFor(zone, ns1), edt = isoDateTimeFor(zone, ns2);
  if (compareISODate(sdt.date, edt.date) === 0) return combineDT(ZERO_DATE, ns2 - ns1);
  var sign = ns2 - ns1 < 0n ? -1 : 1;
  var maxCorr = sign === 1 ? 2 : 1, corr = 0;
  var td = differenceTime(sdt.time, edt.time);
  if (bsign(td) === -sign) corr++;
  var ok = false, interDate;
  while (corr <= maxCorr && !ok) {
    interDate = addDaysToISODate(edt.date, corr * -sign);
    var ins = epochNsFor(zone, combine(interDate, sdt.time), 'compatible');
    td = ns2 - ins;
    if (sign !== -bsign(td)) ok = true;
    corr++;
  }
  if (!ok) throw RE('time zone changed too much');
  var dd = calendarDateUntil(cal, sdt.date, interDate, largerUnit(largest, 'day'));
  return combineDT(dd, td);
}
function differenceInstant(ns1, ns2, inc, unit, mode) {
  return combineDT(ZERO_DATE, roundTimeDuration(ns2 - ns1, inc, unit, mode));
}
function differencePlainDateTimeWithRounding(a, b, cal, largest, inc, smallest, mode) {
  if (compareISODateTime(a, b) === 0) return combineDT(ZERO_DATE, 0n);
  checkDateTimeLimits(a); checkDateTimeLimits(b);
  var diff = differenceISODateTime(a, b, cal, largest);
  if (smallest === 'nanosecond' && inc === 1) return diff;
  return roundRelativeDuration(diff, utcEpochNs(b), a, undefined, cal, largest, inc, smallest, mode);
}
function differencePlainDateTimeWithTotal(a, b, cal, unit) {
  if (compareISODateTime(a, b) === 0) return 0;
  checkDateTimeLimits(a); checkDateTimeLimits(b);
  var diff = differenceISODateTime(a, b, cal, unit);
  if (unit === 'nanosecond') return Number(diff.time);
  return totalRelativeDuration(diff, utcEpochNs(b), a, undefined, cal, unit);
}
function differenceZonedDateTimeWithRounding(ns1, ns2, zone, cal, largest, inc, smallest, mode) {
  if (UNIT_INDEX[largest] > 3) return differenceInstant(ns1, ns2, inc, smallest, mode);
  var diff = differenceZonedDateTime(ns1, ns2, zone, cal, largest);
  if (smallest === 'nanosecond' && inc === 1) return diff;
  return roundRelativeDuration(diff, ns2, isoDateTimeFor(zone, ns1), zone, cal, largest, inc, smallest, mode);
}
function differenceZonedDateTimeWithTotal(ns1, ns2, zone, cal, unit) {
  if (UNIT_INDEX[unit] > 3) return totalTimeDuration(ns2 - ns1, unit);
  var diff = differenceZonedDateTime(ns1, ns2, zone, cal, unit);
  return totalRelativeDuration(diff, ns2, isoDateTimeFor(zone, ns1), zone, cal, unit);
}
function epochNsOfDT(zone, dt) { return zone === undefined ? utcEpochNs(dt) : epochNsFor(zone, dt, 'compatible'); }
function nudgeToCalendarUnit(sign, dur, dest, dt, zone, cal, inc, unit, mode) {
  var r1, base;
  if (unit === 'year') r1 = roundNum(dur.date.years, inc, 'trunc');
  else if (unit === 'month') r1 = roundNum(dur.date.months, inc, 'trunc');
  else if (unit === 'week') {
    var ym = adjustDate(dur.date, 0, 0);
    var ws = calendarDateAdd(cal, dt.date, ym, 'constrain');
    var we = addDaysToISODate(ws, dur.date.days);
    var ur = calendarDateUntil(cal, ws, we, 'week');
    r1 = roundNum(dur.date.weeks + ur.weeks, inc, 'trunc');
  } else r1 = roundNum(dur.date.days, inc, 'trunc');
  function bound(v) {
    if (unit === 'year') return dateDuration(v, 0, 0, 0);
    if (unit === 'month') return adjustDate(dur.date, 0, 0, v);
    if (unit === 'week') return adjustDate(dur.date, 0, v);
    return adjustDate(dur.date, v);
  }
  function nsOf(dd) { return epochNsOfDT(zone, combine(calendarDateAdd(cal, dt.date, dd, 'constrain'), dt.time)); }
  var r2 = r1 + inc * sign, sd = bound(r1), ed = bound(r2);
  var sns = nsOf(sd), ens = nsOf(ed);
  // (a destination past the window's end, as when the start day does not
  // occur in the end month: the window moves on, proposal-temporal#3168)
  var guard = 0, shifted = false;
  while ((sign === 1 ? dest > ens : dest < ens) && guard++ < 4) {
    r1 = r2; r2 = r1 + inc * sign; sd = ed; sns = ens; ed = bound(r2); ens = nsOf(ed); shifted = true;
  }
  if (sign === 1 ? !(sns <= dest && dest <= ens) : !(ens <= dest && dest <= sns)) throw RE('invalid rounding relative to the start');
  if (sns === ens) throw RE('invalid rounding relative to the start');
  var num = dest - sns, den = ens - sns;
  var bigInc = BI(inc);
  var total = ratioToNumber(BI(r1) * den + BI(sign) * bigInc * num, den);
  // |total| between |r1| and |r2|: pick by the unsigned mode
  var anum = babs(num), aden = babs(den), um = unsignedMode(mode, sign < 0), pickEnd;
  if (anum === 0n) pickEnd = false;
  else if (anum === aden) pickEnd = true;
  else if (um === 'zero') pickEnd = false;
  else if (um === 'inf') pickEnd = true;
  else {
    var c = anum * 2n;
    if (c < aden) pickEnd = false;
    else if (c > aden) pickEnd = true;
    else if (um === 'half-zero') pickEnd = false;
    else if (um === 'half-inf') pickEnd = true;
    else pickEnd = (MathAbs(r1) / inc) % 2 !== 0;
  }
  var res = pickEnd ? { duration: combineDT(ed, 0n), nudged: ens, expanded: true } : { duration: combineDT(sd, 0n), nudged: sns, expanded: shifted };
  return { nudge: res, total: total };
}
function nudgeToZonedTime(sign, dur, dt, zone, cal, inc, unit, mode) {
  var start = calendarDateAdd(cal, dt.date, dur.date, 'constrain');
  var sdt = combine(start, dt.time);
  var end = addDaysToISODate(start, sign);
  var edt = combine(end, dt.time);
  var sns = epochNsFor(zone, sdt, 'compatible'), ens = epochNsFor(zone, edt, 'compatible');
  var span = ens - sns;
  if (bsign(span) !== sign) throw RE('day length has the wrong sign');
  var ui = BI(UNIT_NS[unit]) * BI(inc);
  var rt = roundBig(dur.time, ui, mode);
  var beyond = rt - span, expanded, delta, nudged;
  if (bsign(beyond) !== -sign) {
    expanded = true; delta = sign;
    rt = roundBig(beyond, ui, mode);
    nudged = ens + rt;
  } else {
    expanded = false; delta = 0;
    nudged = sns + rt;
  }
  var dd = adjustDate(dur.date, dur.date.days + delta);
  return { duration: combineDT(dd, checkTimeDuration(rt)), nudged: nudged, expanded: expanded };
}
function nudgeToDayOrTime(dur, dest, largest, inc, smallest, mode) {
  var td = checkTimeDuration(dur.time + BI(dur.date.days) * NS_PER_DAY_N);
  var rt = roundBig(td, BI(UNIT_NS[smallest]) * BI(inc), mode);
  checkTimeDuration(rt);
  var diff = rt - td;
  var whole = td / NS_PER_DAY_N, rwhole = rt / NS_PER_DAY_N;
  var delta = rwhole - whole;
  var expanded = bsign(delta) === bsign(td);
  var nudged = dest + diff;
  var days = 0, rem = rt;
  if (UNIT_INDEX[largest] <= 3) { days = Number(rwhole); rem = rt - rwhole * NS_PER_DAY_N; }
  var dd = adjustDate(dur.date, days);
  return { duration: combineDT(dd, rem), nudged: nudged, expanded: expanded };
}
function bubbleRelativeDuration(sign, dur, nudged, dt, zone, cal, largest, smallest) {
  if (smallest === largest) return dur;
  var li = UNIT_INDEX[largest], ui = UNIT_INDEX[smallest] - 1, done = false;
  while (ui >= li && !done) {
    var unit = UNITS[ui];
    if (unit !== 'week' || largest === 'week') {
      var ed;
      if (unit === 'year') ed = dateDuration(dur.date.years + sign, 0, 0, 0);
      else if (unit === 'month') ed = adjustDate(dur.date, 0, 0, dur.date.months + sign);
      else if (unit === 'week') ed = adjustDate(dur.date, 0, dur.date.weeks + sign);
      else ed = adjustDate(dur.date, dur.date.days + sign);
      var end = calendarDateAdd(cal, dt.date, ed, 'constrain');
      var ens = epochNsOfDT(zone, combine(end, dt.time));
      var beyond = nudged - ens;
      if (bsign(beyond) !== -sign) dur = combineDT(ed, 0n);
      else done = true;
    }
    ui--;
  }
  return dur;
}
function roundRelativeDuration(dur, dest, dt, zone, cal, largest, inc, smallest, mode) {
  var irregular = isCalendarUnit(smallest) || (zone !== undefined && smallest === 'day');
  var sign = internalSign(dur) < 0 ? -1 : 1, nr;
  if (irregular) nr = nudgeToCalendarUnit(sign, dur, dest, dt, zone, cal, inc, smallest, mode).nudge;
  else if (zone !== undefined) nr = nudgeToZonedTime(sign, dur, dt, zone, cal, inc, smallest, mode);
  else nr = nudgeToDayOrTime(dur, dest, largest, inc, smallest, mode);
  dur = nr.duration;
  if (nr.expanded && smallest !== 'week') {
    dur = bubbleRelativeDuration(sign, dur, nr.nudged, dt, zone, cal, largest, largerUnit(smallest, 'day'));
  }
  return dur;
}
function totalRelativeDuration(dur, dest, dt, zone, cal, unit) {
  if (isCalendarUnit(unit) || (zone !== undefined && unit === 'day')) {
    var sign = internalSign(dur) < 0 ? -1 : 1;
    return nudgeToCalendarUnit(sign, dur, dest, dt, zone, cal, 1, unit, 'trunc').total;
  }
  var td = checkTimeDuration(dur.time + BI(dur.date.days) * NS_PER_DAY_N);
  return totalTimeDuration(td, unit);
}
function addZonedDateTime(ns, zone, cal, dur, overflow) {
  if (dateDurationSign(dur.date) === 0) return addInstant(ns, dur.time);
  var dt = isoDateTimeFor(zone, ns);
  var added = calendarDateAdd(cal, dt.date, dur.date, overflow);
  var inter = combine(added, dt.time);
  checkDateTimeLimits(inter);
  var ins = epochNsFor(zone, inter, 'compatible');
  return addInstant(ins, dur.time);
}
// ---- duration strings
function parseDurationString(str) {
  var p = new P(str), sign = 1, c = p.peek();
  if (c === 43 || c === 45) { if (c === 45) sign = -1; p.i++; }
  if (!(p.eat(80) || p.eat(112))) throw badString(str);
  var vals = {}, any = false, fracUnit, fracDigits = '';
  function num() {
    var st = p.i;
    while (isDigit(p.peek())) p.i++;
    if (p.i === st) return undefined;
    return p.s.slice(st, p.i);
  }
  var dateUnits = [[89, 'years'], [77, 'months'], [87, 'weeks'], [68, 'days']], di = 0;
  for (;;) {
    var st = p.i, n = num();
    if (n === undefined) break;
    var u = p.peek() & ~32, found = false;
    while (di < 4) { if (dateUnits[di][0] === u) { found = true; break; } di++; }
    if (!found) { p.i = st; break; }
    p.i++; vals[dateUnits[di][1]] = n; di++; any = true;
  }
  var timeAny = false;
  if (p.peek() === 84 || p.peek() === 116) {
    p.i++;
    var timeUnits = [[72, 'hours'], [77, 'minutes'], [83, 'seconds']], ti = 0;
    for (;;) {
      var n2 = num();
      if (n2 === undefined) break;
      if (fracUnit !== undefined) throw badString(str);
      var frac = '';
      if (p.peek() === 46 || p.peek() === 44) {
        p.i++;
        var fs = p.i;
        while (isDigit(p.peek())) p.i++;
        frac = p.s.slice(fs, p.i);
        if (frac.length < 1 || frac.length > 9) throw badString(str);
      }
      var u2 = p.peek() & ~32, found2 = false;
      while (ti < 3) { if (timeUnits[ti][0] === u2) { found2 = true; break; } ti++; }
      if (!found2) throw badString(str);
      p.i++; vals[timeUnits[ti][1]] = n2;
      if (frac !== '') { fracUnit = timeUnits[ti][1]; fracDigits = frac; }
      ti++; timeAny = true;
    }
    if (!timeAny) throw badString(str);
  }
  if (!p.eof() || (!any && !timeAny)) throw badString(str);
  function big(k) { return vals[k] === undefined ? 0n : BI(vals[k]); }
  var r = {};
  r.years = Number(big('years')); r.months = Number(big('months')); r.weeks = Number(big('weeks')); r.days = Number(big('days'));
  var h = big('hours'), mi = big('minutes'), s = big('seconds'), extraNs = 0n;
  if (fracUnit !== undefined) {
    var f = fracDigits; while (f.length < 9) f += '0';
    var fr = BI(f);
    extraNs = fracUnit === 'hours' ? fr * 3600n : fracUnit === 'minutes' ? fr * 60n : fr;
  }
  var total = extraNs, subMin;
  // the fraction of an hour fills minutes down; of a minute, seconds down
  if (fracUnit === 'hours') {
    r.hours = Number(h);
    var mins = total / 60000000000n; total %= 60000000000n;
    r.minutes = Number(mins);
    subMin = total;
  } else {
    r.hours = Number(h);
    if (fracUnit === 'minutes') {
      r.minutes = Number(mi);
      subMin = total;
    } else {
      r.minutes = Number(mi);
      subMin = s * 1000000000n + total;
    }
  }
  var secs = subMin / 1000000000n; subMin %= 1000000000n;
  if (fracUnit === 'hours' || fracUnit === 'minutes') r.seconds = Number(secs);
  else r.seconds = Number(s);
  r.milliseconds = Number(subMin / 1000000n); subMin %= 1000000n;
  r.microseconds = Number(subMin / 1000n); r.nanoseconds = Number(subMin % 1000n);
  if (sign < 0) for (var i = 0; i < 10; i++) r[DUR_FIELDS[i]] = -r[DUR_FIELDS[i]] + 0;
  if (!isValidDuration(r)) throw RE('duration out of range: ' + str);
  return r;
}
function intString(n) { return BI(n).toString(); }
function fracString(sub, precision) {
  if (precision === 'auto') {
    if (sub === 0) return '';
    var s = padN(sub, 9);
    while (s.charCodeAt(s.length - 1) === 48) s = s.slice(0, -1);
    return '.' + s;
  }
  if (precision === 0) return '';
  return '.' + padN(sub, 9).slice(0, precision);
}
function durationToString(r, precision) {
  var sign = durationSignOf(r), dp = '', tp = '';
  if (r.years !== 0) dp += intString(MathAbs(r.years)) + 'Y';
  if (r.months !== 0) dp += intString(MathAbs(r.months)) + 'M';
  if (r.weeks !== 0) dp += intString(MathAbs(r.weeks)) + 'W';
  if (r.days !== 0) dp += intString(MathAbs(r.days)) + 'D';
  if (r.hours !== 0) tp += intString(MathAbs(r.hours)) + 'H';
  if (r.minutes !== 0) tp += intString(MathAbs(r.minutes)) + 'M';
  var zeroAbove = r.years === 0 && r.months === 0 && r.weeks === 0 && r.days === 0 && r.hours === 0 && r.minutes === 0;
  var sd = timeDurationFromComponents(0, 0, r.seconds, r.milliseconds, r.microseconds, r.nanoseconds);
  if (sd !== 0n || zeroAbove || precision !== 'auto') {
    var a = babs(sd);
    tp += (a / 1000000000n).toString() + fracString(Number(a % 1000000000n), precision) + 'S';
  }
  var out = (sign < 0 ? '-' : '') + 'P' + dp;
  if (tp !== '') out += 'T' + tp;
  return out;
}
function secondsPrecision(smallest, digits) {
  if (smallest === 'minute') return { precision: 'minute', unit: 'minute', inc: 1 };
  if (smallest === 'second') return { precision: 0, unit: 'second', inc: 1 };
  if (smallest === 'millisecond') return { precision: 3, unit: 'millisecond', inc: 1 };
  if (smallest === 'microsecond') return { precision: 6, unit: 'microsecond', inc: 1 };
  if (smallest === 'nanosecond') return { precision: 9, unit: 'nanosecond', inc: 1 };
  if (digits === 'auto') return { precision: 'auto', unit: 'nanosecond', inc: 1 };
  if (digits === 0) return { precision: 0, unit: 'second', inc: 1 };
  if (digits <= 3) return { precision: digits, unit: 'millisecond', inc: MathPow10(3 - digits) };
  if (digits <= 6) return { precision: digits, unit: 'microsecond', inc: MathPow10(6 - digits) };
  return { precision: digits, unit: 'nanosecond', inc: MathPow10(9 - digits) };
}
function MathPow10(n) { var r = 1; while (n-- > 0) r *= 10; return r; }
function formatTimeString(t, precision) {
  var s = padN(t.hour, 2) + ':' + padN(t.minute, 2);
  if (precision === 'minute') return s;
  return s + ':' + padN(t.second, 2) + fracString(t.millisecond * 1e6 + t.microsecond * 1e3 + t.nanosecond, precision);
}
function padYear(y) {
  if (y < 0 || y > 9999) return (y < 0 ? '-' : '+') + padN(y, 6);
  return padN(y, 4);
}
function formatDateString(d) { return padYear(d.year) + '-' + padN(d.month, 2) + '-' + padN(d.day, 2); }
function formatCalendarAnnotation(cal, show) {
  if (show === 'never') return '';
  if (show === 'auto' && cal === 'iso8601') return '';
  return '[' + (show === 'critical' ? '!' : '') + 'u-ca=' + cal + ']';
}

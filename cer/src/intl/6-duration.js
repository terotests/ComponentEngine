// ---- Intl.DurationFormat per ECMA-402, over NumberFormat and ListFormat
var DUR_UNITS = ['years', 'months', 'weeks', 'days', 'hours', 'minutes', 'seconds', 'milliseconds', 'microseconds', 'nanoseconds'];
var DUR_DATE_STYLES = ['long', 'short', 'narrow'];
var DUR_TIME_STYLES = ['long', 'short', 'narrow', 'numeric', '2-digit'];
var DUR_SUB_STYLES = ['long', 'short', 'narrow', 'numeric'];
// CLDR 49.1: latn timeSeparator is "." here, ":" everywhere else
var TIME_SEP_DOT = ['da', 'en-DK', 'en-FI', 'fi', 'id', 'ms-ID', 'smn', 'su', 'sv-FI'];
function timeSeparator(tag) {
  var p = tag.split('-u-')[0].split('-');
  for (var n = p.length; n > 0; n--) if (TIME_SEP_DOT.indexOf(p.slice(0, n).join('-')) >= 0) return '.';
  return ':';
}
// GetDurationUnitOptions
function durationUnitOptions(unit, o, baseStyle, styles, digitalBase, prevStyle) {
  var style = getOption(o, unit, 'string', styles, undefined), displayDefault = 'always';
  var hms = unit === 'hours' || unit === 'minutes' || unit === 'seconds';
  if (style === undefined) {
    if (baseStyle === 'digital') {
      style = digitalBase;
      if (!hms) displayDefault = 'auto';
    } else if (prevStyle === 'fractional' || prevStyle === 'numeric' || prevStyle === '2-digit') {
      style = 'numeric';
      if (unit !== 'minutes' && unit !== 'seconds') displayDefault = 'auto';
    } else {
      style = baseStyle;
      displayDefault = 'auto';
    }
  }
  var sub = unit === 'milliseconds' || unit === 'microseconds' || unit === 'nanoseconds';
  if (style === 'numeric' && sub) { style = 'fractional'; displayDefault = 'auto'; }
  var display = getOption(o, unit + 'Display', 'string', ['auto', 'always'], displayDefault);
  if (display === 'always' && style === 'fractional') throw new RangeError(unit + 'Display "always" needs a non-numeric ' + unit + ' style');
  if (prevStyle === 'fractional' && style !== 'fractional') throw new RangeError('Invalid ' + unit + ' style after a numeric unit: ' + style);
  if (prevStyle === 'numeric' || prevStyle === '2-digit') {
    if (style !== 'fractional' && style !== 'numeric' && style !== '2-digit') throw new RangeError('Invalid ' + unit + ' style after a numeric unit: ' + style);
    if (unit === 'minutes' || unit === 'seconds') style = '2-digit';
  }
  return { style: style, display: display };
}
function DurationFormat() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  needNew(new.target, 'DurationFormat');
  var df = newIntl(new.target, DurationFormatP), s = slotRec('DurationFormat');
  var requested = localeList(arguments[0]), o = getOptionsObject(arguments[1]);
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var nu = getOption(o, 'numberingSystem', 'string', null, undefined);
  if (nu !== undefined && !RE_TYPE.test(nu)) throw new RangeError('Invalid numberingSystem : ' + nu);
  var r = resolveLocale(numHas, requested, { nu: nu === undefined ? undefined : nu.toLowerCase() }, ['nu'], nuAllowed);
  s.locale = r.locale;
  s.dataLocale = r.dataLocale;
  s.nu = r.nu;
  var style = getOption(o, 'style', 'string', ['long', 'short', 'narrow', 'digital'], 'short');
  s.style = style;
  var prev = '';
  for (var i = 0; i < DUR_UNITS.length; i++) {
    var u = DUR_UNITS[i];
    var u_ = durationUnitOptions(u, o, style, i < 4 ? DUR_DATE_STYLES : i < 7 ? DUR_TIME_STYLES : DUR_SUB_STYLES, i < 4 ? 'short' : 'numeric', prev);
    s[u] = u_.style;
    s[u + 'Display'] = u_.display;
    if (i >= 4) prev = u_.style;
  }
  s.fractionalDigits = defaultNumberOption(o.fractionalDigits, 0, 9, undefined);
  SLOTS.set(df, s);
  return df;
  } finally { intlTz(10); }
}
var DurationFormatP = sealProto(DurationFormat);

// ToIntegerIfIntegral
function integralOf(v) {
  var n = Number(v);
  if (n !== n || n === Infinity || n === -Infinity || Math.floor(n) !== n) throw new RangeError('Invalid duration value: ' + n);
  return n + 0;
}
var NS_2_53 = 9007199254740992000000000n;
function validDuration(r) {
  var sign = 0;
  for (var i = 0; i < 10; i++) {
    var v = r[DUR_UNITS[i]];
    if (v < 0) { if (sign > 0) return false; sign = -1; } else if (v > 0) { if (sign < 0) return false; sign = 1; }
  }
  if (Math.abs(r.years) >= 4294967296 || Math.abs(r.months) >= 4294967296 || Math.abs(r.weeks) >= 4294967296) return false;
  var ns = BigInt(r.days) * 86400000000000n + BigInt(r.hours) * 3600000000000n + BigInt(r.minutes) * 60000000000n + BigInt(r.seconds) * 1000000000n +
    BigInt(r.milliseconds) * 1000000n + BigInt(r.microseconds) * 1000n + BigInt(r.nanoseconds);
  return ns < NS_2_53 && ns > -NS_2_53;
}
// ToDurationRecord; a Temporal.Duration is read from its slots, a string is
// parsed as a Temporal duration string
function durationRecord(d) {
  var r = create(null), i;
  if (!isObject(d)) {
    if (typeof d !== 'string') throw new TypeError('Invalid duration: ' + (typeof d === 'symbol' ? 'symbol' : String(d)));
    var t = temporalApi().parseDuration(d);
    for (i = 0; i < 10; i++) r[DUR_UNITS[i]] = t[DUR_UNITS[i]] + 0;
    return r;
  }
  var ts = temporalApi.loaded() ? temporalApi().slots(d) : undefined;
  if (ts && ts.k === 'Duration') { for (i = 0; i < 10; i++) r[DUR_UNITS[i]] = ts[DUR_UNITS[i]] + 0; return r; }
  var any = false, keys = ['days', 'hours', 'microseconds', 'milliseconds', 'minutes', 'months', 'nanoseconds', 'seconds', 'weeks', 'years'];
  for (i = 0; i < 10; i++) r[DUR_UNITS[i]] = 0;
  for (i = 0; i < keys.length; i++) {
    var v = d[keys[i]];
    if (v !== undefined) { any = true; r[keys[i]] = integralOf(v); }
  }
  if (!any) throw new TypeError('Invalid duration: no duration units');
  if (!validDuration(r)) throw new RangeError('Invalid duration');
  return r;
}
// the seconds (exponent 9), milliseconds (6) or microseconds (3) with the
// smaller units as their decimal fraction, exactly
function durationFraction(r, exp) {
  if (exp === 9 && r.milliseconds === 0 && r.microseconds === 0 && r.nanoseconds === 0) return r.seconds;
  if (exp === 6 && r.microseconds === 0 && r.nanoseconds === 0) return r.milliseconds;
  if (exp === 3 && r.nanoseconds === 0) return r.microseconds;
  var ns = BigInt(r.nanoseconds);
  if (exp >= 9) ns += BigInt(r.seconds) * 1000000000n;
  if (exp >= 6) ns += BigInt(r.milliseconds) * 1000000n;
  ns += BigInt(r.microseconds) * 1000n;
  var e = exp === 9 ? 1000000000n : exp === 6 ? 1000000n : 1000n;
  var q = ns / e, rem = ns % e, neg = ns < 0n;
  if (rem < 0n) rem = -rem;
  var f = String(rem);
  while (f.length < exp) f = '0' + f;
  f = f.replace(/0+$/, '');
  var int = String(q < 0n ? -q : q);
  return (neg ? '-' : '') + int + (f ? '.' + f : '');
}
var DF_NF_CACHE = create(null);
function durationNF(s, key, opts) {
  var k = s.locale + '|' + key;
  var nf = DF_NF_CACHE[k];
  if (!nf) nf = DF_NF_CACHE[k] = new NumberFormat(s.locale, opts);
  return nf;
}
// PartitionDurationFormatPattern: a list of part lists, one per list element
function durationParts(s, r) {
  var result = [], needSep = false, showSign = true, sep = timeSeparator(s.dataLocale);
  var negative = false;
  for (var j = 0; j < 10; j++) if (r[DUR_UNITS[j]] < 0) negative = true;
  for (var i = 0; i < 10; i++) {
    var unit = DUR_UNITS[i], value = r[unit], style = s[unit], display = s[unit + 'Display'];
    var nfUnit = unit.slice(0, -1), nfo = create(null), done = false, key = '';
    if ((unit === 'seconds' || unit === 'milliseconds' || unit === 'microseconds') && s[DUR_UNITS[i + 1]] === 'fractional') {
      value = durationFraction(r, unit === 'seconds' ? 9 : unit === 'milliseconds' ? 6 : 3);
      nfo.maximumFractionDigits = s.fractionalDigits === undefined ? 9 : s.fractionalDigits;
      nfo.minimumFractionDigits = s.fractionalDigits === undefined ? 0 : s.fractionalDigits;
      nfo.roundingMode = 'trunc';
      key += 'f' + nfo.minimumFractionDigits + nfo.maximumFractionDigits;
      done = true;
    }
    var required = false;
    if (unit === 'minutes' && needSep) required = s.secondsDisplay === 'always' || r.seconds !== 0 || r.milliseconds !== 0 || r.microseconds !== 0 || r.nanoseconds !== 0;
    if (value !== 0 || display !== 'auto' || required) {
      if (showSign) {
        showSign = false;
        if (value === 0 && negative) value = -0;
      } else { nfo.signDisplay = 'never'; key += 'n'; }
      nfo.numberingSystem = s.nu;
      if (style === '2-digit') { nfo.minimumIntegerDigits = 2; key += '2'; }
      if (style !== 'numeric' && style !== '2-digit' && style !== 'fractional') {
        nfo.style = 'unit'; nfo.unit = nfUnit; nfo.unitDisplay = style;
        key += 'u' + nfUnit + style;
      } else { nfo.useGrouping = false; key += 'g'; }
      var nf = durationNF(s, s.nu + key, nfo);
      var list;
      if (!needSep) list = [];
      else { list = result[result.length - 1]; list.push({ type: 'literal', value: sep }); }
      var parts = numberPartsOf(SLOTS.get(nf), typeof value === 'string' ? toIntlMV(value) : numberMV(value), false);
      for (var p = 0; p < parts.length; p++) list.push({ type: parts[p].type, value: parts[p].value, unit: nfUnit });
      if (!needSep) {
        if (style === '2-digit' || style === 'numeric') needSep = true;
        result.push(list);
      }
    }
    if (done) break;
  }
  var lf = new ListFormat(s.locale, { type: 'unit', style: s.style === 'digital' ? 'short' : s.style });
  var strings = [];
  for (var a = 0; a < result.length; a++) { var str = ''; for (var b = 0; b < result[a].length; b++) str += result[a][b].value; strings.push(str); }
  var out = [], lparts = listPartsOf(SLOTS.get(lf), strings), at = 0;
  for (var c = 0; c < lparts.length; c++) {
    if (lparts[c].type === 'element') { var el = result[at++]; for (var d = 0; d < el.length; d++) out.push(el[d]); }
    else out.push({ type: lparts[c].type, value: lparts[c].value });
  }
  return out;
}
hide(DurationFormatP, 'format', function format(duration) {
  var s = slotsOf(this, 'DurationFormat', 'Intl.DurationFormat.prototype.format');
  var parts = durationParts(s, durationRecord(duration)), str = '';
  for (var i = 0; i < parts.length; i++) str += parts[i].value;
  return str;
});
hide(DurationFormatP, 'formatToParts', function formatToParts(duration) {
  var s = slotsOf(this, 'DurationFormat', 'Intl.DurationFormat.prototype.formatToParts');
  var parts = durationParts(s, durationRecord(duration)), out = [];
  for (var i = 0; i < parts.length; i++) {
    var o = parts[i].unit !== undefined ? { type: parts[i].type, value: parts[i].value, unit: parts[i].unit } : { type: parts[i].type, value: parts[i].value };
    defineProperty(out, i, { value: o, writable: true, enumerable: true, configurable: true });
  }
  return out;
});
hide(DurationFormatP, 'resolvedOptions', function resolvedOptions() {
  var s = slotsOf(this, 'DurationFormat', 'Intl.DurationFormat.prototype.resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'numberingSystem', s.nu);
  dataProp(r, 'style', s.style);
  for (var i = 0; i < 10; i++) {
    var u = DUR_UNITS[i];
    dataProp(r, u, s[u] === 'fractional' ? 'numeric' : s[u]);
    dataProp(r, u + 'Display', s[u + 'Display']);
  }
  if (s.fractionalDigits !== undefined) dataProp(r, 'fractionalDigits', s.fractionalDigits);
  return r;
});
tag(DurationFormatP, 'Intl.DurationFormat');
function durationLocale(d, locales, options) {
  return new DurationFormat(locales, options).format(d);
}

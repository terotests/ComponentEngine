// ---- Intl.NumberFormat (ECMA-402 §16 with NumberFormat v3): exact
// decimals, the nine rounding modes, rounding increments and priorities,
// scientific/engineering/compact notation, units, currency names, ranges;
// the locale data of 1-numdata.js (ICU's, per locale)
var ND = create(null);
function numData(tag) {
  var d = ND[tag];
  if (d) return d;
  var s = NUM_LOCALES[tag];
  d = s.charAt(0) === '=' ? numData(s.slice(1)) : JSON.parse(s);
  ND[tag] = d;
  return d;
}
// the data tag for a locale: itself, its language and region when the
// script is that pair's likely one, or its language when the script is
// the language's likely one (de-DE -> de, zh-Hant -> zh-TW)
function dataTag(table, t) {
  if (table[t] !== undefined) return t;
  var r = parseLocale(t);
  if (!r) return undefined;
  // Norwegian is Bokmål's data (ICU's no)
  if (r.lang === 'no' && table.nb !== undefined) return dataTag(table, 'nb' + t.slice(2));
  var m = addLikely({ lang: r.lang, script: r.script, region: r.region });
  if (!m) return undefined;
  var lr = m.lang + '-' + m.region, x = addLikely({ lang: m.lang, script: '', region: m.region });
  if (table[lr] !== undefined && x && x.script === m.script) return lr;
  x = addLikely({ lang: m.lang, script: '', region: '' });
  if (table[m.lang] !== undefined && x && x.script === m.script) return m.lang;
  return undefined;
}
function numHas(t) { return dataTag(NUM_LOCALES, t) !== undefined; }

// ---- exact decimals: {n: negative, d: digits without leading or trailing
// zeros ('' for zero), q: power of ten of the last digit}, or {n, nan} / {n, inf}
function decimalOf(s, neg) {
  var q = 0, e = s.indexOf('e');
  if (e < 0) e = s.indexOf('E');
  if (e >= 0) { q = Number(s.slice(e + 1)); s = s.slice(0, e); }
  var dot = s.indexOf('.'), d = s;
  if (dot >= 0) { d = s.slice(0, dot) + s.slice(dot + 1); q -= s.length - dot - 1; }
  if (d.charCodeAt(0) === 48) {
    var a = 0;
    while (a < d.length && d.charCodeAt(a) === 48) a++;
    d = d.slice(a);
  }
  var b = d.length;
  if (b && d.charCodeAt(b - 1) === 48) {
    while (b > 0 && d.charCodeAt(b - 1) === 48) { b--; q++; }
    d = d.slice(0, b);
  }
  return { n: neg, d: d, q: d ? q : 0 };
}
function numberMV(x) {
  if (x !== x) return { n: false, nan: true };
  var neg = x < 0 || (x === 0 && 1 / x < 0);
  if (x === Infinity || x === -Infinity) return { n: neg, inf: true };
  return decimalOf(String(neg ? -x : x), neg);
}
var WS = '[\\t\\n\\v\\f\\r \\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000\\ufeff]*';
var RE_TRIM = new RegExp('^' + WS + '([\\s\\S]*?)' + WS + '$');
// ToIntlMathematicalValue
function toPrimitiveNumber(v) {
  var ex = v[Symbol.toPrimitive];
  if (ex !== undefined && ex !== null) {
    if (typeof ex !== 'function') throw new TypeError('Symbol.toPrimitive is not a function');
    var r = ex.call(v, 'number');
    if (isObject(r)) throw new TypeError('Cannot convert object to primitive value');
    return r;
  }
  var names = ['valueOf', 'toString'];
  for (var i = 0; i < 2; i++) {
    var f = v[names[i]];
    if (typeof f === 'function') { var p = f.call(v); if (!isObject(p)) return p; }
  }
  throw new TypeError('Cannot convert object to primitive value');
}
function toIntlMV(v) {
  if (isObject(v)) v = toPrimitiveNumber(v);
  if (typeof v === 'bigint') return v < 0 ? decimalOf(String(-v), true) : decimalOf(String(v), false);
  if (typeof v === 'string') {
    var s = RE_TRIM.exec(v)[1];
    if (s === '') return { n: false, d: '', q: 0 };
    if (/^0[xX][0-9a-fA-F]+$|^0[oO][0-7]+$|^0[bB][01]+$/.test(s)) return Number(s) === Infinity ? { n: false, inf: true } : decimalOf(String(BigInt(s)), false);
    var neg = s.charAt(0) === '-';
    var body = s.charAt(0) === '-' || s.charAt(0) === '+' ? s.slice(1) : s;
    if (body === 'Infinity') return { n: neg, inf: true };
    if (!/^(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(body)) return { n: false, nan: true };
    if (Number(body) === Infinity) return { n: neg, inf: true };
    return decimalOf(body, neg);
  }
  if (typeof v === 'symbol') throw new TypeError('Cannot convert a Symbol value to a number');
  return numberMV(Number(v));
}
function mvIsZero(x) { return !x.nan && !x.inf && x.d === ''; }
// the power of ten of the first digit
function msd(x) { return x.q + x.d.length - 1; }
function addOne(d) {
  var i = d.length - 1;
  while (i >= 0 && d.charAt(i) === '9') i--;
  if (i < 0) return '1' + d.replace(/9/g, '0');
  return d.slice(0, i) + String.fromCharCode(d.charCodeAt(i) + 1) + d.slice(i + 1).replace(/9/g, '0');
}
function normalize(neg, d, q) {
  var a = 0;
  while (a < d.length && d.charCodeAt(a) === 48) a++;
  d = d.slice(a);
  var b = d.length;
  while (b > 0 && d.charCodeAt(b - 1) === 48) { b--; q++; }
  d = d.slice(0, b);
  return { n: neg, d: d, q: d ? q : 0 };
}
// whether to round away from zero: dropped digits compared with one half
function roundsUp(mode, neg, lastKept, cmpHalf, nonzero) {
  if (!nonzero) return false;
  switch (mode) {
    case 'ceil': return !neg;
    case 'floor': return neg;
    case 'expand': return true;
    case 'trunc': return false;
  }
  if (cmpHalf > 0) return true;
  if (cmpHalf < 0) return false;
  switch (mode) {
    case 'halfCeil': return !neg;
    case 'halfFloor': return neg;
    case 'halfExpand': return true;
    case 'halfTrunc': return false;
    default: return (lastKept & 1) === 1;
  }
}
// round x to a multiple of inc * 10^p
function roundTo(x, p, mode, inc) {
  if (x.d === '') return x;
  if (inc === 1 || inc === undefined) {
    if (x.q >= p) return x;
    var keep = x.d.length - (p - x.q), kept, rest;
    if (keep > 0) { kept = x.d.slice(0, keep); rest = x.d.slice(keep); }
    else { kept = ''; rest = keep === 0 ? x.d : null; }
    // rest === null: the dropped part is below a tenth of the unit
    var cmp = rest === null ? -1 : rest.charAt(0) > '5' ? 1 : rest.charAt(0) < '5' ? -1 : rest.length > 1 ? 1 : 0;
    var last = kept ? kept.charCodeAt(kept.length - 1) - 48 : 0;
    if (roundsUp(mode, x.n, last, cmp, true)) kept = addOne(kept || '0');
    return normalize(x.n, kept, p);
  }
  // an increment: in units of 10^p, as BigInts
  var N = BigInt(x.d), num = x.q >= p ? N * BigInt('1' + '0'.repeat(x.q - p)) : N;
  var den = BigInt(inc) * (x.q >= p ? 1n : BigInt('1' + '0'.repeat(p - x.q)));
  var k = num / den, rem = num % den;
  if (rem !== 0n) {
    var twice = rem * 2n, c = twice > den ? 1 : twice < den ? -1 : 0;
    if (roundsUp(mode, x.n, Number(k % 2n), c, true)) k += 1n;
  }
  return normalize(x.n, String(k * BigInt(inc)), p);
}
// ToRawPrecision / ToRawFixed: {x: rounded, mag: rounding magnitude, minPos}
function rawPrecision(x, minSD, maxSD, mode) {
  if (x.d === '') return { x: x, mag: 1 - maxSD, show: 1 - minSD };
  var e = msd(x), p = e - maxSD + 1, r = roundTo(x, p, mode, 1);
  if (r.d !== '' && msd(r) > e) e = msd(r);
  return { x: r, mag: e - maxSD + 1, show: e - minSD + 1 };
}
function rawFixed(x, minFD, maxFD, inc, mode) {
  return { x: roundTo(x, -maxFD, mode, inc), mag: -maxFD, show: -minFD };
}
// FormatNumericToString: integer and fraction digit strings and the rounded value
function formatDigits(s, x) {
  var mode = s.roundingMode, r;
  if (s.roundingType === 'significantDigits') r = rawPrecision(x, s.minSD, s.maxSD, mode);
  else if (s.roundingType === 'fractionDigits') r = rawFixed(x, s.minFD, s.maxFD, s.inc, mode);
  else {
    var sr = rawPrecision(x, s.minSD, s.maxSD, mode), fr = rawFixed(x, s.minFD, s.maxFD, s.inc, mode);
    var fixedMore = fr.mag <= sr.mag;
    if (s.roundingType === 'morePrecision') r = fixedMore ? fr : sr;
    else r = fixedMore ? sr : fr;
  }
  var v = r.x, lowest = v.d === '' ? 0 : v.q, show = Math.min(r.show, lowest);
  if (s.trailingZeroDisplay === 'stripIfInteger' && lowest >= 0) show = 0;
  if (show > 0) show = 0;
  // the digits from the first one (or 10^0) down to 10^show
  var str;
  if (v.d === '') str = show < 0 ? '0' + ZEROS(-show) : '0';
  else {
    var m = msd(v), top = m > 0 ? m : 0;
    str = ZEROS(top - m) + v.d + ZEROS(v.q - show);
  }
  var top1 = v.d === '' ? 0 : (msd(v) > 0 ? msd(v) : 0);
  var int = str.slice(0, top1 + 1), frac = str.slice(top1 + 1);
  while (int.length < s.minID) int = '0' + int;
  return { int: int, frac: frac, x: v };
}
function ZEROS(n) { return n > 0 ? '0'.repeat(n) : ''; }
// the power of ten the notation divides by, for a magnitude
function exponentFor(s, mag) {
  if (s.notation === 'scientific') return mag;
  if (s.notation === 'engineering') return Math.floor(mag / 3) * 3;
  if (s.notation === 'compact') {
    if (mag < 0) return 0;
    var rows = numData(s.dataTag).compact[s.compactDisplay], row = rows[Math.min(mag, rows.length - 1)];
    return row ? row[0] : 0;
  }
  return 0;
}
function scaled(x, e) { return x.d === '' ? x : { n: x.n, d: x.d, q: x.q - e }; }
// ComputeExponent: [exponent, magnitude]
function computeExponent(s, x) {
  if (x.d === '') return [0, 0];
  if (s.notation === 'standard') return [0, msd(x)];
  var mag = msd(x), e = exponentFor(s, mag), r = formatDigits(s, scaled(x, e)).x;
  if (r.d === '') return [e, mag];
  if (msd(r) === mag - e) return [e, mag];
  return [exponentFor(s, mag + 1), mag + 1];
}

// ---- patterns: parts as "<type letter><value>" joined by |, # for the number
var PART_TYPE = { l: 'literal', m: 'minusSign', p: 'plusSign', '%': 'percentSign', c: 'currency', u: 'unit', k: 'compact', a: 'approximatelySign' };
var PAT_CACHE = create(null);
function patternParts(pat) {
  var c = PAT_CACHE[pat];
  if (c) return c.slice();
  var out = [], list = pat.split('|');
  for (var i = 0; i < list.length; i++) {
    var t = list[i];
    if (t === '#') out.push(null);
    else out.push({ type: PART_TYPE[t.charAt(0)], value: t.slice(1) });
  }
  PAT_CACHE[pat] = out;
  return out.slice();
}
// a pattern for a plural category: the string, or the one for the category
function byCategory(v, cat) { return typeof v === 'string' ? v : v[cat] !== undefined ? v[cat] : v.other; }
function isLetter(c) { return /[A-Za-z\u00aa\u00b5\u00ba\u00c0-\u02af\u0370-\u03ff\u0400-\u052f\u0590-\u05ff\u0600-\u06ff]/.test(c); }
function currencyText(s, d, cat) {
  var c = s.currency;
  if (s.currencyDisplay === 'code') return c;
  if (s.currencyDisplay === 'name') { var nm = d.names[c]; return nm ? byCategory(nm, cat) : c; }
  var sym = d.symbols[c] !== undefined ? d.symbols[c] : c;
  if (s.currencyDisplay === 'narrowSymbol' && d.narrow[c] !== undefined) sym = d.narrow[c];
  return sym;
}
var UNIT_LIST = ['acre', 'bit', 'byte', 'celsius', 'centimeter', 'day', 'degree', 'fahrenheit', 'fluid-ounce', 'foot', 'gallon', 'gigabit', 'gigabyte', 'gram',
  'hectare', 'hour', 'inch', 'kilobit', 'kilobyte', 'kilogram', 'kilometer', 'liter', 'megabit', 'megabyte', 'meter', 'microsecond', 'mile',
  'mile-scandinavian', 'milliliter', 'millimeter', 'millisecond', 'minute', 'month', 'nanosecond', 'ounce', 'percent', 'petabyte', 'pound',
  'second', 'stone', 'terabit', 'terabyte', 'week', 'yard', 'year'];
function wellFormedUnit(u) {
  if (UNIT_LIST.indexOf(u) >= 0) return true;
  var i = u.indexOf('-per-');
  return i > 0 && UNIT_LIST.indexOf(u.slice(0, i)) >= 0 && UNIT_LIST.indexOf(u.slice(i + 5)) >= 0;
}
function unitPattern(s, d, cat) {
  var u = s.unit, disp = s.unitDisplay;
  if (d.units[u]) return byCategory(d.units[u][disp], cat);
  if (d.compound[u]) return byCategory(d.compound[u][disp], cat);
  var i = u.indexOf('-per-'), x = byCategory(d.units[u.slice(0, i)][disp], cat), per = d.per[u.slice(i + 5)][disp];
  if (!per) return x;
  var parts = x.split('|');
  if (per[0] === '') {
    // the denominator joins the unit's own text (km/h)
    for (var k = parts.length - 1; k >= 0; k--) if (parts[k].charAt(0) === 'u') { parts[k] += per[1]; return parts.join('|'); }
    return parts.join('|') + '|l' + per[1];
  }
  return 'l' + per[0] + '|' + parts.join('|') + (per[1] ? '|l' + per[1] : '');
}

// the parts of a formatted number (PartitionNumberPattern); approx puts an
// approximately sign where the sign goes
function numberPartsOf(s, x, approx, forced) {
  var d = numData(s.dataTag), sym = d.sym, core = [], exponent = 0, cat = 'other', zero = false;
  if (x.nan) core.push({ type: 'nan', value: sym.nan });
  else if (x.inf) core.push({ type: 'infinity', value: sym.inf });
  else {
    if (s.style === 'percent') x = x.d === '' ? x : { n: x.n, d: x.d, q: x.q + 2 };
    var ce = computeExponent(s, x);
    exponent = ce[0];
    var f = formatDigits(s, scaled(x, exponent));
    zero = f.x.d === '';
    var int = f.int, g = s.useGrouping, minG = g === false ? 0 : g === 'always' ? 1 : g === 'min2' ? 2 : d.grp[2];
    if (g !== false && int.length >= d.grp[0] + minG) {
      var groups = [int.slice(int.length - d.grp[0])], end = int.length - d.grp[0];
      while (end > 0) { groups.unshift(int.slice(Math.max(0, end - d.grp[1]), end)); end -= d.grp[1]; }
      for (var gi = 0; gi < groups.length; gi++) {
        if (gi) core.push({ type: 'group', value: sym.grp });
        core.push({ type: 'integer', value: groups[gi] });
      }
    } else core.push({ type: 'integer', value: int });
    if (f.frac) { core.push({ type: 'decimal', value: sym.dec }); core.push({ type: 'fraction', value: f.frac }); }
    if (s.notation === 'scientific' || s.notation === 'engineering') {
      core.push({ type: 'exponentSeparator', value: sym.exp });
      if (exponent < 0) core.push({ type: 'exponentMinusSign', value: sym.minus });
      core.push({ type: 'exponentInteger', value: String(Math.abs(exponent)) });
    }
    if (s.notation === 'compact' || s.style === 'unit' || s.currencyDisplay === 'name') cat = pluralCategory(s.dataTag, f.int + (f.frac ? '.' + f.frac : ''));
    if (s.nu !== 'latn' && NUM_DIGITS[s.nu]) {
      var digits = Array.from(NUM_DIGITS[s.nu]);
      for (var ci = 0; ci < core.length; ci++) {
        var t = core[ci].type;
        if (t === 'integer' || t === 'fraction' || t === 'exponentInteger') core[ci].value = core[ci].value.replace(/[0-9]/g, function (c) { return digits[Number(c)]; });
      }
    }
  }
  // the sign
  var neg = x.n && !x.nan, sign = 0, sd = s.signDisplay;
  if (sd === 'auto') sign = neg ? -1 : 0;
  else if (sd === 'always') sign = neg ? -1 : 1;
  else if (sd === 'exceptZero') sign = zero || x.nan ? 0 : neg ? -1 : 1;
  else if (sd === 'negative') sign = neg && !zero ? -1 : 0;
  if (forced !== undefined) sign = forced;
  // compact: its affixes around the number
  if (s.notation === 'compact' && !x.nan && !x.inf && exponent !== 0) {
    var rows = d.compact[s.compactDisplay], row = rows[Math.max(0, Math.min(ce[1], rows.length - 1))];
    if (row && row[0] === exponent) core = wrap(patternParts(byCategory(row[1], cat)), core);
  }
  // the style's pattern (its negative form: the minus marks where a sign goes), then the sign
  var pat, accounting = false, ctext;
  if (s.style === 'currency') {
    ctext = currencyText(s, d, cat);
    if (s.currencyDisplay === 'name') pat = d.curName;
    else {
      var kind = s.currencyDisplay === 'code' ? 'code' : 'sym', pp = d.cur['standard-sym'];
      // a currency of letters next to the digits is set apart as the code is
      var pre = pp[1].indexOf('c') === 0;
      if (kind === 'sym' && (pre ? isLetter(ctext.charAt(ctext.length - 1)) : isLetter(ctext.charAt(0)))) kind = 'code';
      accounting = s.currencySign === 'accounting' && sign < 0;
      pat = d.cur[(accounting ? 'accounting-' : 'standard-') + kind][0];
    }
  } else if (s.style === 'percent') pat = d.pct;
  else pat = d.dec;
  var parts = patternParts(pat), signAt = -1;
  if (s.style === 'currency') for (var pi = 0; pi < parts.length; pi++) if (parts[pi] && parts[pi].type === 'currency') parts[pi] = { type: 'currency', value: ctext };
  for (var si = 0; si < parts.length; si++) if (parts[si] && parts[si].type === 'minusSign') signAt = si;
  var approxPart = { type: 'approximatelySign', value: sym.approx };
  if (signAt >= 0) {
    if (sign < 0) { parts[signAt] = { type: 'minusSign', value: sym.minus }; if (approx) parts.splice(signAt, 0, approxPart); }
    else if (sign > 0) { parts[signAt] = { type: 'plusSign', value: sym.plus }; if (approx) parts.splice(signAt, 0, approxPart); }
    else if (approx) parts[signAt] = approxPart;
    else parts.splice(signAt, 1);
  } else if (approx) parts.unshift(approxPart);
  var out = wrap(parts, core);
  if (s.style === 'unit') out = wrap(patternParts(unitPattern(s, d, cat)), out);
  return out;
}
function wrap(pattern, inner) {
  var out = [];
  for (var i = 0; i < pattern.length; i++) {
    if (pattern[i] === null) for (var j = 0; j < inner.length; j++) out.push(inner[j]);
    else if (pattern[i].value !== '') out.push({ type: pattern[i].type, value: pattern[i].value });
  }
  return out;
}
function partsString(parts) { var s = ''; for (var i = 0; i < parts.length; i++) s += parts[i].value; return s; }
function partsArray(parts, source) {
  var out = [];
  for (var i = 0; i < parts.length; i++) {
    var o = source ? { type: parts[i].type, value: parts[i].value, source: parts[i].source } : { type: parts[i].type, value: parts[i].value };
    defineProperty(out, i, { value: o, writable: true, enumerable: true, configurable: true });
  }
  return out;
}

// ---- the constructor
var FALLBACK = Symbol('IntlLegacyConstructedSymbol');
function ordinaryHasInstance(C, O) {
  if (!isObject(O)) return false;
  var P = C.prototype;
  for (var o = Object.getPrototypeOf(O); o !== null; o = Object.getPrototypeOf(o)) if (o === P) return true;
  return false;
}
var ROUNDING_INCREMENTS = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000];
function defaultNumberOption(v, min, max, fallback) {
  if (v === undefined) return fallback;
  v = Number(v);
  if (v !== v || v < min || v > max) throw new RangeError('Value ' + v + ' out of range');
  return Math.floor(v);
}
// SetNumberFormatDigitOptions
function digitOptions(s, o, mnfdDefault, mxfdDefault, notation) {
  var mnid = defaultNumberOption(o.minimumIntegerDigits, 1, 21, 1);
  var mnfd = o.minimumFractionDigits, mxfd = o.maximumFractionDigits, mnsd = o.minimumSignificantDigits, mxsd = o.maximumSignificantDigits;
  s.minID = mnid;
  var inc = defaultNumberOption(o.roundingIncrement, 1, 5000, 1);
  if (ROUNDING_INCREMENTS.indexOf(inc) < 0) throw new RangeError('roundingIncrement value is out of range.');
  var mode = getOption(o, 'roundingMode', 'string', ['ceil', 'floor', 'expand', 'trunc', 'halfCeil', 'halfFloor', 'halfExpand', 'halfTrunc', 'halfEven'], 'halfExpand');
  var prio = getOption(o, 'roundingPriority', 'string', ['auto', 'morePrecision', 'lessPrecision'], 'auto');
  var tzd = getOption(o, 'trailingZeroDisplay', 'string', ['auto', 'stripIfInteger'], 'auto');
  if (inc !== 1) mxfdDefault = mnfdDefault;
  s.inc = inc;
  s.roundingMode = mode;
  s.trailingZeroDisplay = tzd;
  var hasSd = mnsd !== undefined || mxsd !== undefined, hasFd = mnfd !== undefined || mxfd !== undefined, needSd = true, needFd = true;
  if (prio === 'auto') {
    needSd = hasSd;
    if (needSd || (!hasFd && notation === 'compact')) needFd = false;
  }
  if (needSd) {
    if (hasSd) {
      s.minSD = defaultNumberOption(mnsd, 1, 21, 1);
      s.maxSD = defaultNumberOption(mxsd, s.minSD, 21, 21);
    } else { s.minSD = 1; s.maxSD = 21; }
  }
  if (needFd) {
    if (hasFd) {
      mnfd = defaultNumberOption(mnfd, 0, 100, undefined);
      mxfd = defaultNumberOption(mxfd, 0, 100, undefined);
      if (mnfd === undefined) mnfd = Math.min(mnfdDefault, mxfd);
      else if (mxfd === undefined) mxfd = Math.max(mxfdDefault, mnfd);
      else if (mnfd > mxfd) throw new RangeError('maximumFractionDigits value is out of range.');
      s.minFD = mnfd;
      s.maxFD = mxfd;
    } else { s.minFD = mnfdDefault; s.maxFD = mxfdDefault; }
  }
  if (!needSd && !needFd) {
    s.minFD = 0; s.maxFD = 0; s.minSD = 1; s.maxSD = 2;
    s.roundingType = 'morePrecision';
    s.computedPriority = 'morePrecision';
  } else if (prio === 'auto') {
    s.roundingType = hasSd ? 'significantDigits' : 'fractionDigits';
    s.computedPriority = 'auto';
  } else {
    s.roundingType = prio;
    s.computedPriority = prio;
  }
  if (inc !== 1) {
    if (s.roundingType !== 'fractionDigits') throw new TypeError('roundingIncrement requires fraction digits rounding');
    if (s.maxFD !== s.minFD) throw new RangeError('maximumFractionDigits must equal minimumFractionDigits with roundingIncrement');
  }
}
function NumberFormat() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  var locales = arguments[0], options = arguments[1], nt = new.target;
  var proto = nt === undefined ? NumberFormatP : nt.prototype;
  if (!isObject(proto)) proto = NumberFormatP;
  var nf = create(proto), s = slotRec('NumberFormat');
  initNumberFormat(s, locales, options);
  SLOTS.set(nf, s);
  if (nt === undefined && ordinaryHasInstance(NumberFormat, this)) {
    defineProperty(this, FALLBACK, { value: nf, writable: false, enumerable: false, configurable: false });
    return this;
  }
  return nf;
  } finally { intlTz(10); }
}
function initNumberFormat(s, locales, options) {
  var requested = localeList(locales), o = coerceOptions(options);
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var nu = getOption(o, 'numberingSystem', 'string', null, undefined);
  if (nu !== undefined && !RE_TYPE.test(nu)) throw new RangeError('Invalid numberingSystem : ' + nu);
  var r = resolveLocale(numHas, requested, { nu: nu === undefined ? undefined : nu.toLowerCase() }, ['nu'], function (key, loc) {
    var dflt = numData(dataTag(NUM_LOCALES, loc)).nu || 'latn', list = [dflt];
    for (var k in NUM_DIGITS) if (k !== dflt) list.push(k);
    return list;
  });
  s.locale = r.locale;
  s.dataTag = dataTag(NUM_LOCALES, r.dataLocale);
  s.nu = r.nu;
  // SetNumberFormatUnitOptions
  var style = getOption(o, 'style', 'string', ['decimal', 'percent', 'currency', 'unit'], 'decimal');
  var currency = getOption(o, 'currency', 'string', null, undefined);
  if (currency === undefined) { if (style === 'currency') throw new TypeError('Currency code is required with currency style.'); }
  else if (!/^[A-Za-z]{3}$/.test(currency)) throw new RangeError('Invalid currency code : ' + currency);
  var cd = getOption(o, 'currencyDisplay', 'string', ['code', 'symbol', 'narrowSymbol', 'name'], 'symbol');
  var cs = getOption(o, 'currencySign', 'string', ['standard', 'accounting'], 'standard');
  var unit = getOption(o, 'unit', 'string', null, undefined);
  if (unit === undefined) { if (style === 'unit') throw new TypeError('Unit is required with unit style.'); }
  else if (!wellFormedUnit(unit)) throw new RangeError('Invalid unit argument for Intl.NumberFormat() \'' + unit + '\'');
  var ud = getOption(o, 'unitDisplay', 'string', ['short', 'narrow', 'long'], 'short');
  s.style = style;
  if (style === 'currency') { s.currency = currency.toUpperCase(); s.currencyDisplay = cd; s.currencySign = cs; }
  if (style === 'unit') { s.unit = unit; s.unitDisplay = ud; }
  var mnfdDefault, mxfdDefault;
  var notation = getOption(o, 'notation', 'string', ['standard', 'scientific', 'engineering', 'compact'], 'standard');
  if (style === 'currency' && notation === 'standard') {
    var cdg = CURRENCY_DIGITS[s.currency];
    mnfdDefault = mxfdDefault = cdg === undefined ? 2 : cdg;
  } else { mnfdDefault = 0; mxfdDefault = style === 'percent' ? 0 : 3; }
  s.notation = notation;
  digitOptions(s, o, mnfdDefault, mxfdDefault, notation);
  s.compactDisplay = getOption(o, 'compactDisplay', 'string', ['short', 'long'], 'short');
  var dflt = notation === 'compact' ? 'min2' : 'auto';
  var ug = o.useGrouping;
  if (ug === undefined) ug = dflt;
  else if (ug === true) ug = 'always';
  else if (!ug) ug = false;
  else {
    ug = String(ug);
    if (ug === 'true' || ug === 'false') ug = dflt;
    else if (ug !== 'min2' && ug !== 'auto' && ug !== 'always') throw new RangeError('Value ' + ug + ' out of range for Intl.NumberFormat options property useGrouping');
  }
  s.useGrouping = ug;
  s.signDisplay = getOption(o, 'signDisplay', 'string', ['auto', 'never', 'always', 'exceptZero', 'negative'], 'auto');
}
var NumberFormatP = NumberFormat.prototype;
defineProperty(NumberFormat, 'prototype', { writable: false, enumerable: false, configurable: false });
// UnwrapNumberFormat
function nfSlots(nf, what) {
  var s = isObject(nf) ? SLOTS.get(nf) : undefined;
  if ((!s || s.brand !== 'NumberFormat') && isObject(nf) && ordinaryHasInstance(NumberFormat, nf)) {
    var inner = nf[FALLBACK];
    s = isObject(inner) ? SLOTS.get(inner) : undefined;
  }
  if (!s || s.brand !== 'NumberFormat') throw new TypeError('Method Intl.NumberFormat.prototype.' + what + ' called on incompatible receiver');
  return s;
}
function nfParts(s, v) { return numberPartsOf(s, toIntlMV(v), false); }
getter(NumberFormatP, 'format', function () {
  var s = nfSlots(this, 'format');
  if (!s.bound) s.bound = [(v) => numberFast(s, v)][0];
  return s.bound;
});
hide(NumberFormatP, 'formatToParts', function formatToParts(v) {
  var s = slotsOf(this, 'NumberFormat', 'Intl.NumberFormat.prototype.formatToParts');
  return partsArray(nfParts(s, v));
});
// the numeric core of a formatted number and what is around it
function splitAffixes(parts) {
  var a = 0, b = parts.length, numeric = /^(integer|group|decimal|fraction|nan|infinity|exponentSeparator|exponentMinusSign|exponentInteger)$/;
  while (a < b && !numeric.test(parts[a].type)) a++;
  while (b > a && !numeric.test(parts[b - 1].type)) b--;
  return [parts.slice(0, a), parts.slice(a, b), parts.slice(b)];
}
function rangeParts(s, a, b) {
  if (a === undefined || b === undefined) throw new TypeError('start or end is undefined');
  var x = toIntlMV(a), y = toIntlMV(b);
  if (x.nan || y.nan) throw new RangeError('Invalid range: NaN');
  var px = numberPartsOf(s, x, false), py = numberPartsOf(s, y, false), out = [], i;
  if (partsString(px) === partsString(py)) {
    var ap = numberPartsOf(s, x, true);
    for (i = 0; i < ap.length; i++) { ap[i].source = 'shared'; out.push(ap[i]); }
    return out;
  }
  var d = numData(s.dataTag), sx = splitAffixes(px), sy = splitAffixes(py);
  var pre1 = partsString(sx[0]), suf1 = partsString(sx[2]), pre2 = partsString(sy[0]), suf2 = partsString(sy[2]);
  var sep = d.sym.range;
  var affix = pre1 + suf1;
  var collapse = pre1 === pre2 && suf1 === suf2 && Array.from(affix).length > 1;
  var push = function (list, src) { for (var k = 0; k < list.length; k++) { list[k].source = src; out.push(list[k]); } };
  if (collapse) {
    push(sx[0], 'shared');
    push(sx[1], 'startRange');
    out.push({ type: 'literal', value: sep, source: 'shared' });
    push(sy[1], 'endRange');
    push(sx[2], 'shared');
  } else {
    if ((pre1 + suf1 + pre2 + suf2) !== '' && !/^\s/.test(sep)) sep = ' ' + sep + ' ';
    push(px, 'startRange');
    out.push({ type: 'literal', value: sep, source: 'shared' });
    push(py, 'endRange');
  }
  return out;
}
hide(NumberFormatP, 'formatRange', function formatRange(a, b) {
  return partsString(rangeParts(slotsOf(this, 'NumberFormat', 'Intl.NumberFormat.prototype.formatRange'), a, b));
});
hide(NumberFormatP, 'formatRangeToParts', function formatRangeToParts(a, b) {
  return partsArray(rangeParts(slotsOf(this, 'NumberFormat', 'Intl.NumberFormat.prototype.formatRangeToParts'), a, b), true);
});
hide(NumberFormatP, 'resolvedOptions', function resolvedOptions() {
  var s = nfSlots(this, 'resolvedOptions'), r = {};
  var put = function (k, v) { if (v !== undefined) dataProp(r, k, v); };
  put('locale', s.locale);
  put('numberingSystem', s.nu);
  put('style', s.style);
  put('currency', s.currency);
  put('currencyDisplay', s.currencyDisplay);
  put('currencySign', s.currencySign);
  put('unit', s.unit);
  put('unitDisplay', s.unitDisplay);
  put('minimumIntegerDigits', s.minID);
  if (s.roundingType !== 'significantDigits') { put('minimumFractionDigits', s.minFD); put('maximumFractionDigits', s.maxFD); }
  if (s.roundingType !== 'fractionDigits') { put('minimumSignificantDigits', s.minSD); put('maximumSignificantDigits', s.maxSD); }
  put('useGrouping', s.useGrouping);
  put('notation', s.notation);
  if (s.notation === 'compact') put('compactDisplay', s.compactDisplay);
  put('signDisplay', s.signDisplay);
  put('roundingIncrement', s.inc);
  put('roundingMode', s.roundingMode);
  put('roundingPriority', s.computedPriority);
  put('trailingZeroDisplay', s.trailingZeroDisplay);
  return r;
});
tag(NumberFormatP, 'Intl.NumberFormat');
// for toLocaleString and the other formatters: a string of x
function numberString(nf, x) { return numberFast(SLOTS.get(nf), x); }
function joinParts(parts) { return partsString(parts); }
// format's string for the common case (standard notation, no units or
// currency names, Latin digits): the digits, grouped, between affixes
// worked out once per sign through numberPartsOf
function numberFast(s, v) {
  var x = typeof v === 'number' ? numberMV(v) : toIntlMV(v);
  if (x.nan || x.inf || s.notation !== 'standard' || s.style === 'unit' || s.currencyDisplay === 'name' || s.nu !== 'latn') return partsString(numberPartsOf(s, x, false));
  var d = s.data || (s.data = numData(s.dataTag));
  var f = formatDigits(s, s.style === 'percent' && x.d !== '' ? { n: x.n, d: x.d, q: x.q + 2 } : x);
  var zero = f.x.d === '', neg = x.n, sd = s.signDisplay, sign = 0;
  if (sd === 'auto') sign = neg ? -1 : 0;
  else if (sd === 'always') sign = neg ? -1 : 1;
  else if (sd === 'exceptZero') sign = zero ? 0 : neg ? -1 : 1;
  else if (sd === 'negative') sign = neg && !zero ? -1 : 0;
  var aff = s.aff || (s.aff = {});
  var a = aff[sign];
  if (!a) {
    var sp = splitAffixes(numberPartsOf(s, { n: sign < 0, d: '1', q: 0 }, false, sign));
    a = aff[sign] = [partsString(sp[0]), partsString(sp[2])];
  }
  var int = f.int, g = s.useGrouping, minG = g === false ? 0 : g === 'always' ? 1 : g === 'min2' ? 2 : d.grp[2], body;
  if (g !== false && int.length >= d.grp[0] + minG) {
    var end = int.length - d.grp[0], sep = d.sym.grp, step = d.grp[1];
    body = int.slice(end);
    while (end > 0) { body = int.slice(end > step ? end - step : 0, end) + sep + body; end -= step; }
  } else body = int;
  if (f.frac) body += d.sym.dec + f.frac;
  return a[0] + body + a[1];
}

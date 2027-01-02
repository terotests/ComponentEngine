var LD = null;
function ld() {
  if (LD) return LD;
  var d = {};
  ['supplement', 'tags', 'num_strings', 'num_ints', 'names', 'pattern_ints', 'pattern_strings', 'currency_strings', 'currency_ints', 'currency_count',
    'plural_keys', 'plural_entries', 'plural_pairs', 'list_separators', 'tailor_locales'].forEach(function (n) { d[n] = intlTable(n); });
  // where each date pattern starts, six per locale
  d.patAt = [];
  for (var p = 0, pi = d.pattern_ints; p < pi.length; p += 1 + pi[p] * 3) d.patAt.push(p);
  d.keyId = create(null);
  for (var k = 0; k < d.plural_keys.length; k++) d.keyId[d.plural_keys[k]] = k;
  d.plurals = [];
  // the tags with a collation tailoring (UnicodeTailor), which a Collator
  // supports whether or not the formatting tables carry them
  d.tailored = [];
  for (var t = 0, tl = d.tailor_locales; t < tl.length; t += 3 + tl[t]) {
    var s = '';
    for (var c = 0; c < tl[t]; c++) s += String.fromCharCode(tl[t + 1 + c]);
    d.tailored.push(s);
  }
  LD = d;
  return d;
}
// The row of the tables a tag reads: the tag itself ("en-GB", "pt-BR"),
// language and region without the script, Traditional Chinese for zh-Hant,
// Norwegian Bokmål for no, the language; -1 when none is carried.
function localeIndex(tag) {
  var tags = ld().tags, want = baseTag(tag).toLowerCase(), i = tags.indexOf(want);
  if (i >= 0) return i;
  var parts = want.split('-'), lang = parts[0];
  if (lang === 'no' || lang === 'nn') lang = 'nb';
  if (lang === 'zh' && (parts.indexOf('hant') > 0 || parts.indexOf('tw') > 0 || parts.indexOf('hk') > 0 || parts.indexOf('mo') > 0)) return tags.indexOf('zh-tw');
  for (var k = 1; k < parts.length; k++) if (parts[k].length === 2 && tags.indexOf(lang + '-' + parts[k]) >= 0) return tags.indexOf(lang + '-' + parts[k]);
  return tags.indexOf(lang);
}
function collatorSupports(tag) {
  if (localeIndex(tag) >= 0) return true;
  var want = baseTag(tag).toLowerCase(), t = ld().tailored;
  if (t.indexOf(want) >= 0 || t.indexOf(want.split('-')[0]) >= 0) return true;
  // the root order serves the languages with number data and those with a collation of their own
  return numHas(tag) || (';' + COLLATIONS).indexOf(';' + want.split('-')[0] + ':') >= 0;
}
// the first requested tag there are tables for, without extensions, else en-US
function pickLocale(locales, supports) {
  var list = localeList(locales);
  for (var i = 0; i < list.length; i++) if ((supports || function (t) { return localeIndex(t) >= 0; })(list[i])) return baseTag(list[i]);
  return 'en-US';
}
function option(o, name, allowed, dflt) {
  var v = o[name];
  if (v === undefined) return dflt;
  v = typeof dflt === 'boolean' ? Boolean(v) : String(v);
  if (allowed && allowed.indexOf(v) < 0) throw new RangeError('Value ' + v + ' out of range for Intl options property ' + name);
  return v;
}
function numOption(o, name, min, max, dflt) {
  var v = o[name];
  if (v === undefined) return dflt;
  v = Number(v);
  if (v !== v || v < min || v > max) throw new RangeError(name + ' value is out of range.');
  return Math.floor(v);
}
function supportedLocalesOf(locales, supports, options) { return filterLocales(supports || function (l) { return localeIndex(l) >= 0; }, locales, options); }
function intlBrand(o, brand, what) { if (!isObject(o) || o.__intl !== brand) throw new TypeError('Method ' + what + ' called on incompatible receiver'); }
function str22(loc, k) { return ld().num_strings[loc * 22 + k]; }
function int5(loc, k) { return ld().num_ints[loc * 5 + k]; }
// the host-ICU supplement: 0 NaN, 1 H or HH, 2 AM|PM, 3 and 4 the short and
// medium date patterns, 5 the stand-alone month names
function sup(loc, k) { return ld().supplement[loc * 9 + k]; }

// ---- numbers: the digits as a decimal string, rounded half away from zero
// as ICU rounds them -- on the shortest representation of the double, so
// 1.005 to two places is 1.01, where toFixed answers 1.00
function decimalDigits(a) {
  var s = String(a), e = s.indexOf('e'), exp = 0;
  if (e >= 0) { exp = Number(s.slice(e + 1)); s = s.slice(0, e); }
  var dot = s.indexOf('.');
  var digits = dot < 0 ? s : s.slice(0, dot) + s.slice(dot + 1);
  var point = (dot < 0 ? s.length : dot) + exp;
  var lead = 0;
  while (lead < digits.length - 1 && digits.charAt(lead) === '0') lead++;
  return { d: digits.slice(lead), p: point - lead };
}
// keep `keep` digits of x (x.d, x.p): round, carry
function roundDigits(x, keep) {
  var d = x.d, p = x.p;
  if (keep < 0) return { d: '0', p: 1 };
  if (d.length <= keep) return x;
  var up = d.charCodeAt(keep) >= 53;
  d = d.slice(0, keep);
  if (up) {
    var i = d.length - 1;
    while (i >= 0 && d.charAt(i) === '9') i--;
    if (i < 0) { d = '1' + d.replace(/9/g, '0'); p++; }
    else d = d.slice(0, i) + String.fromCharCode(d.charCodeAt(i) + 1) + d.slice(i + 1).replace(/9/g, '0');
  }
  if (d === '') { d = '0'; p = 1; }
  return { d: d, p: p };
}
// ---- collation: native (intl.rs), the levels the sensitivity asks for

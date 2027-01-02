var Intl = {};
hide(Intl, 'Locale', Locale);
[['NumberFormat', NumberFormat], ['PluralRules', PluralRules], ['DateTimeFormat', DateTimeFormat], ['Collator', Collator], ['RelativeTimeFormat', RelativeTimeFormat], ['ListFormat', ListFormat], ['DurationFormat', DurationFormat], ['Segmenter', Segmenter], ['DisplayNames', DisplayNames]].forEach(function (e) {
  var supports = { Collator: collatorSupports, NumberFormat: numHas, PluralRules: pluralHas, ListFormat: miscHas(LIST_DATA), RelativeTimeFormat: miscHas(REL_DATA), DurationFormat: numHas, Segmenter: numHas, DisplayNames: miscHas(NAMES_DATA) }[e[0]];
  hide(e[1], 'supportedLocalesOf', function supportedLocalesOf(l) { return filterLocales(supports || function (t) { return localeIndex(t) >= 0; }, l, arguments[1]); });
  tag(e[1].prototype, 'Intl.' + e[0]);
  hide(Intl, e[0], e[1]);
});
hide(Intl, 'getCanonicalLocales', function getCanonicalLocales(l) { return localeList(l); });
hide(Intl, 'supportedValuesOf', function supportedValuesOf(k) {
  k = toStr(k);
  if (k === 'currency') {
    var d = ld(), out = Object.keys(namesData('en').currency);
    for (var i = 0; i < d.currency_count[0]; i++) if (out.indexOf(d.currency_strings[i * 2]) < 0) out.push(d.currency_strings[i * 2]);
    return out.sort();
  }
  if (k === 'timeZone') return intlTz(3);
  if (k === 'calendar') return ['buddhist', 'gregory'];
  if (k === 'numberingSystem') return Object.keys(NUM_DIGITS).sort();
  if (k === 'collation') return allCollations();
  if (k === 'unit') return UNIT_LIST.slice();
  throw new RangeError('Invalid key : ' + k);
});
tag(Intl, 'Intl');
// in place of the accessor that loaded this, unless a script has put a value there
var gd = Object.getOwnPropertyDescriptor(globalThis, 'Intl');
if (gd && gd.get) hide(globalThis, 'Intl', Intl);
function dateLocale(d, locales, options, dflt) {
  if (!dateOk(d)) return 'Invalid Date';
  var o = {};
  if (options !== undefined) { var src = Object(options); for (var k in src) o[k] = src[k]; }
  var has = o.dateStyle !== undefined || o.timeStyle !== undefined;
  for (var i = 0; i < DT_FIELDS.length; i++) if (o[DT_FIELDS[i]] !== undefined) has = true;
  if (!has) o.__dflt = dflt;
  else if (dflt === 'date' && o.timeStyle !== undefined) throw new TypeError('Invalid option : timeStyle');
  else if (dflt === 'time' && o.dateStyle !== undefined) throw new TypeError('Invalid option : dateStyle');
  return new DateTimeFormat(locales, o).format(d);
}
// String.prototype.toLocaleLowerCase / toLocaleUpperCase: the special
// casing of Turkish, Azeri and Lithuanian (SpecialCasing.txt), else the
// locale-free mapping
function cccOf(m) {
  // the canonical combining class, as far as the rules need it: 0, 230 or another
  if ('a\u0345'.concat(m).normalize('NFD') === 'a\u0345' + m) return 0;
  var above = ('a' + m + '\u302b').normalize('NFD') === 'a\u302b' + m && ('a\u0315' + m).normalize('NFD') === 'a' + m + '\u0315';
  return above ? 230 : 1;
}
function marksAt(s, i) {
  // the combining mark at i: [text, next index], or null at a starter
  if (i >= s.length) return null;
  var c = s.codePointAt(i), ch = String.fromCodePoint(c);
  return cccOf(ch) === 0 ? null : [ch, i + ch.length];
}
function moreAbove(s, i) {
  for (var m = marksAt(s, i); m; m = marksAt(s, m[1])) if (cccOf(m[0]) === 230) return true;
  return false;
}
function caseMap(str, locales, upper, lowerFn, upperFn) {
  var list = localeList(locales), tag = list.length ? list[0] : DEFAULT_LOCALE;
  var lang = tag.split('-')[0], out = '', i, c;
  if (lang === 'tr' || lang === 'az') {
    if (upper) return upperFn.call(str.replace(/i/g, '\u0130'));
    for (i = 0; i < str.length; i++) {
      c = str.charAt(i);
      if (c === '\u0130') out += 'i';
      else if (c === 'I') {
        var j = i + 1, marks = '', dot = -1;
        for (var m = marksAt(str, j); m; m = marksAt(str, m[1])) {
          if (m[0] === '\u0307') { dot = m[1]; break; }
          if (cccOf(m[0]) === 230) break;
          marks += m[0];
        }
        if (dot >= 0) { out += 'i' + marks; i = dot - 1; } else out += '\u0131';
      } else out += c;
    }
    return lowerFn.call(out);
  }
  if (lang === 'lt') {
    if (upper) {
      for (i = 0; i < str.length; i++) {
        c = str.charAt(i);
        if (c === '\u0307') {
          var k = i - 1, soft = false;
          while (k >= 0) {
            var p = str.charAt(k);
            if (/\p{Soft_Dotted}/u.test(p)) { soft = true; break; }
            var cc = cccOf(str.charCodeAt(k) >= 0xdc00 && str.charCodeAt(k) <= 0xdfff && k > 0 ? str.slice(k - 1, k + 1) : p);
            if (cc === 0 || cc === 230) break;
            k -= str.charCodeAt(k) >= 0xdc00 && str.charCodeAt(k) <= 0xdfff && k > 0 ? 2 : 1;
          }
          if (soft) continue;
        }
        out += c;
      }
      return upperFn.call(out);
    }
    for (i = 0; i < str.length; i++) {
      c = str.charAt(i);
      if ((c === 'I' || c === 'J' || c === '\u012e') && moreAbove(str, i + 1)) out += lowerFn.call(c) + '\u0307';
      else if (c === '\u00cc') out += 'i\u0307\u0300';
      else if (c === '\u00cd') out += 'i\u0307\u0301';
      else if (c === '\u0128') out += 'i\u0307\u0303';
      else out += lowerFn.call(c);
    }
    return lowerFn.call(out);
  }
  return upper ? upperFn.call(str) : lowerFn.call(str);
}
var NF_CACHE = create(null), NF_COUNT = 0;
return {
  Intl: Intl,
  durationLocale: durationLocale,
  caseMap: caseMap,
  // toLocaleString without options: one NumberFormat per locale string
  numberLocale: function (x, locales, options) {
    if (options !== undefined || (locales !== undefined && typeof locales !== 'string')) return new NumberFormat(locales, options).format(x);
    var key = locales === undefined ? '' : '-' + locales, nf = NF_CACHE[key];
    if (!nf) {
      nf = new NumberFormat(locales);
      if (++NF_COUNT > 64) { NF_CACHE = create(null); NF_COUNT = 1; }
      NF_CACHE[key] = nf;
    }
    return numberString(nf, x);
  },
  collate: function (a, b, locales, options) { return new Collator(locales, options).compare(a, b); },
  dateLocale: dateLocale
};

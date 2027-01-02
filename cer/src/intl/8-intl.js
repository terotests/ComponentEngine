var Intl = {};
hide(Intl, 'Locale', Locale);
[['NumberFormat', NumberFormat], ['PluralRules', PluralRules], ['DateTimeFormat', DateTimeFormat], ['Collator', Collator], ['RelativeTimeFormat', RelativeTimeFormat], ['ListFormat', ListFormat], ['DurationFormat', DurationFormat]].forEach(function (e) {
  var supports = { Collator: collatorSupports, NumberFormat: numHas, PluralRules: pluralHas, ListFormat: miscHas(LIST_DATA), RelativeTimeFormat: miscHas(REL_DATA), DurationFormat: numHas }[e[0]];
  hide(e[1], 'supportedLocalesOf', function supportedLocalesOf(l) { return filterLocales(supports || function (t) { return localeIndex(t) >= 0; }, l, arguments[1]); });
  tag(e[1].prototype, 'Intl.' + e[0]);
  hide(Intl, e[0], e[1]);
});
hide(Intl, 'getCanonicalLocales', function getCanonicalLocales(l) { return localeList(l); });
hide(Intl, 'supportedValuesOf', function supportedValuesOf(k) {
  k = String(k);
  if (k === 'currency') { var d = ld(), out = []; for (var i = 0; i < d.currency_count[0]; i++) out.push(d.currency_strings[i * 2]); return out.sort(); }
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
var NF_CACHE = create(null), NF_COUNT = 0;
return {
  Intl: Intl,
  durationLocale: durationLocale,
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

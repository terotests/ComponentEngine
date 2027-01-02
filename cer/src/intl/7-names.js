// ---- Intl.DisplayNames per ECMA-402, over 1-namesdata.js
var NAMES_CACHE = create(null);
function namesData(t) {
  var d = NAMES_CACHE[t];
  if (!d) d = NAMES_CACHE[t] = JSON.parse(NAMES_DATA[t]);
  return d;
}
var DN_FIELDS = ['era', 'year', 'quarter', 'month', 'weekOfYear', 'weekday', 'day', 'dayPeriod', 'hour', 'minute', 'second', 'timeZoneName'];
function DisplayNames(locales, options) {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  needNew(new.target, 'DisplayNames');
  var dn = newIntl(new.target, DisplayNamesP), s = slotRec('DisplayNames');
  var requested = localeList(locales), o = options;
  if (!isObject(o)) throw new TypeError('Options must be an object');
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var has = miscHas(NAMES_DATA), r = resolveLocale(has, requested, {}, [], null);
  s.style = getOption(o, 'style', 'string', ['narrow', 'short', 'long'], 'long');
  var type = getOption(o, 'type', 'string', ['language', 'region', 'script', 'currency', 'calendar', 'dateTimeField'], undefined);
  if (type === undefined) throw new TypeError('Required option "type" is missing');
  s.type = type;
  s.fallback = getOption(o, 'fallback', 'string', ['code', 'none'], 'code');
  s.locale = r.locale;
  s.dataTag = dataTag(NAMES_DATA, r.dataLocale) || 'en';
  var ld_ = getOption(o, 'languageDisplay', 'string', ['dialect', 'standard'], 'dialect');
  if (type === 'language') s.languageDisplay = ld_;
  SLOTS.set(dn, s);
  return dn;
  } finally { intlTz(10); }
}
var DisplayNamesP = sealProto(DisplayNames);
function nameOf(d, type, code, style) {
  var e = d[type][code];
  if (e === undefined) return undefined;
  if (typeof e === 'string') return e;
  return style === 'narrow' ? e[e.length - 1] : style === 'short' ? e[1] : e[0];
}
// a language tag: its longest named dialect, then the rest in parentheses
function languageName(s, d, r) {
  var lang = r.lang, rest = [], base, used = create(null);
  if (s.languageDisplay === 'dialect') {
    var keys = [];
    if (r.script && r.region) keys.push([lang + '-' + r.script + '-' + r.region, 'sr']);
    if (r.region) keys.push([lang + '-' + r.region, 'r']);
    if (r.script) keys.push([lang + '-' + r.script, 's']);
    for (var i = 0; i < keys.length && base === undefined; i++) {
      base = nameOf(d, 'language', keys[i][0], s.style);
      if (base !== undefined) { if (keys[i][1].indexOf('s') >= 0) used.s = true; if (keys[i][1].indexOf('r') >= 0) used.r = true; }
    }
  }
  if (base === undefined) base = nameOf(d, 'language', lang, s.style);
  if (base === undefined) {
    if (!r.script && !r.region && !r.variants.length) return undefined;
    base = lang;
  }
  if (r.script && !used.s) rest.push(nameOf(d, 'script', r.script, s.style) || r.script);
  if (r.region && !used.r) rest.push(nameOf(d, 'region', r.region, s.style) || r.region);
  for (var v = 0; v < r.variants.length; v++) rest.push(r.variants[v].toUpperCase());
  if (!rest.length) return base;
  return d.pattern.replace('{0}', base).replace('{1}', rest.join(d.sep));
}
hide(DisplayNamesP, 'of', function of(code) {
  var s = slotsOf(this, 'DisplayNames', 'Intl.DisplayNames.prototype.of');
  code = toStr(code);
  var d = namesData(s.dataTag), type = s.type, canon, name;
  if (type === 'language') {
    var r = parseLocale(code);
    if (!r || r.u || r.t || r.other.length || r.priv || /^[a-z]{4}$/i.test(code.split('-')[0])) throw new RangeError('invalid_argument');
    r = canonRec(r);
    canon = localeStr(r);
    name = languageName(s, d, r);
  } else if (type === 'region') {
    if (!/^([A-Za-z]{2}|[0-9]{3})$/.test(code)) throw new RangeError('invalid_argument');
    canon = code.toUpperCase();
    name = nameOf(d, type, canon, s.style);
  } else if (type === 'script') {
    if (!/^[A-Za-z]{4}$/.test(code)) throw new RangeError('invalid_argument');
    canon = code.charAt(0).toUpperCase() + code.slice(1).toLowerCase();
    name = nameOf(d, type, canon, s.style);
  } else if (type === 'currency') {
    if (!/^[A-Za-z]{3}$/.test(code)) throw new RangeError('invalid_argument');
    canon = code.toUpperCase();
    name = nameOf(d, type, canon, s.style);
  } else if (type === 'calendar') {
    if (!RE_TYPE.test(code) || code.indexOf('_') >= 0) throw new RangeError('invalid_argument');
    canon = code.toLowerCase();
    if (canon === 'gregorian') canon = 'gregory';
    else if (canon === 'ethiopic-amete-alem') canon = 'ethioaa';
    else if (canon === 'islamicc') canon = 'islamic-civil';
    name = nameOf(d, type, canon, s.style);
  } else {
    if (DN_FIELDS.indexOf(code) < 0) throw new RangeError('invalid_argument');
    canon = code;
    name = nameOf(d, type, canon, s.style);
  }
  if (name !== undefined) return name;
  return s.fallback === 'code' ? canon : undefined;
});
hide(DisplayNamesP, 'resolvedOptions', function resolvedOptions() {
  var s = slotsOf(this, 'DisplayNames', 'Intl.DisplayNames.prototype.resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'style', s.style);
  dataProp(r, 'type', s.type);
  dataProp(r, 'fallback', s.fallback);
  if (s.languageDisplay !== undefined) dataProp(r, 'languageDisplay', s.languageDisplay);
  return r;
});
tag(DisplayNamesP, 'Intl.DisplayNames');

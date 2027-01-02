// ---- Intl.Segmenter per ECMA-402, with the boundary rules of UAX #29
// (grapheme clusters, words, sentences) over the engine's Unicode
// property escapes. Words in scripts without spaces (Han, Thai...) break
// per character or per run: ICU's dictionaries are not carried.
var RE_GEXT = /[\p{Grapheme_Extend}\p{Emoji_Modifier}\u200c]/u, RE_MC = /\p{Mc}/u, RE_PICT = /\p{Extended_Pictographic}/u;
var RE_CTRL = /[\p{Cc}\p{Zl}\p{Zp}\p{Cf}]/u;
var PREPEND = [0x600, 0x601, 0x602, 0x603, 0x604, 0x605, 0x6dd, 0x70f, 0x890, 0x891, 0x8e2, 0x110bd, 0x110cd];
// Indic conjuncts (GB9c): the viramas that link, and consonants of their scripts
var LINKERS = [0x94d, 0x9cd, 0xacd, 0xb4d, 0xc4d, 0xd4d];
var RE_INDIC_CONS = /[\u0915-\u0939\u0958-\u095f\u0978-\u097f\u0995-\u09b9\u09dc-\u09df\u09f0\u09f1\u0a95-\u0ab9\u0af9\u0b15-\u0b39\u0b5c-\u0b5f\u0b71\u0c15-\u0c39\u0c58-\u0c5a\u0d15-\u0d3a]/;
// grapheme classes
var G_OTHER = 0, G_CR = 1, G_LF = 2, G_CONTROL = 3, G_EXTEND = 4, G_ZWJ = 5, G_RI = 6, G_PREPEND = 7, G_SPACING = 8, G_L = 9, G_V = 10, G_T = 11, G_LV = 12, G_LVT = 13;
var G_CACHE = create(null);
function graphemeClass(c) {
  if (c < 0x7f) return c === 13 ? G_CR : c === 10 ? G_LF : c < 32 ? G_CONTROL : G_OTHER;
  var k = G_CACHE[c];
  if (k !== undefined) return k;
  var ch = String.fromCodePoint(c);
  if (c === 0x200d) k = G_ZWJ;
  else if (c >= 0x1f1e6 && c <= 0x1f1ff) k = G_RI;
  else if (PREPEND.indexOf(c) >= 0) k = G_PREPEND;
  else if (c >= 0xd800 && c <= 0xdfff) k = G_CONTROL;
  else if (RE_GEXT.test(ch)) k = G_EXTEND;
  else if (RE_CTRL.test(ch)) k = G_CONTROL;
  else if (c >= 0x1100 && c <= 0x115f || c >= 0xa960 && c <= 0xa97c) k = G_L;
  else if (c >= 0x1160 && c <= 0x11a7 || c >= 0xd7b0 && c <= 0xd7c6) k = G_V;
  else if (c >= 0x11a8 && c <= 0x11ff || c >= 0xd7cb && c <= 0xd7fb) k = G_T;
  else if (c >= 0xac00 && c <= 0xd7a3) k = (c - 0xac00) % 28 === 0 ? G_LV : G_LVT;
  else if (c === 0xe33 || c === 0xeb3 || RE_MC.test(ch)) k = G_SPACING;
  else k = G_OTHER;
  G_CACHE[c] = k;
  return k;
}
// the code points of s with their UTF-16 offsets
function codePoints(s) {
  var cps = [], at = [];
  for (var i = 0; i < s.length;) {
    var c = s.charCodeAt(i), n = 1;
    if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length) {
      var d = s.charCodeAt(i + 1);
      if (d >= 0xdc00 && d <= 0xdfff) { c = (c - 0xd800) * 0x400 + d - 0xdc00 + 0x10000; n = 2; }
    }
    cps.push(c); at.push(i); i += n;
  }
  at.push(s.length);
  return { cps: cps, at: at };
}
function graphemeBreaks(s) {
  var p = codePoints(s), cps = p.cps, n = cps.length, out = [0];
  if (!n) return out;
  var cls = [];
  for (var i = 0; i < n; i++) cls.push(graphemeClass(cps[i]));
  var ri = 0, pictZwj = false, pict = false, conj = 0;
  for (var j = 1; j <= n; j++) {
    var a = cls[j - 1];
    // running state for GB11, GB12/13 and GB9c, over what precedes the boundary
    if (a === G_RI) ri++; else ri = 0;
    if (RE_PICT.test(String.fromCodePoint(cps[j - 1]))) { pict = true; pictZwj = false; }
    else if (a === G_ZWJ) { pictZwj = pict; pict = false; }
    else if (a !== G_EXTEND) { pict = false; pictZwj = false; }
    if (RE_INDIC_CONS.test(String.fromCodePoint(cps[j - 1]))) conj = 1;
    else if (LINKERS.indexOf(cps[j - 1]) >= 0) { if (conj) conj = 2; }
    else if (a !== G_EXTEND && a !== G_ZWJ) conj = 0;
    if (j === n) { out.push(p.at[n]); break; }
    var b = cls[j], brk = true;
    if (a === G_CR && b === G_LF) brk = false;
    else if (a === G_CR || a === G_LF || a === G_CONTROL || b === G_CR || b === G_LF || b === G_CONTROL) brk = true;
    else if (a === G_L && (b === G_L || b === G_V || b === G_LV || b === G_LVT)) brk = false;
    else if ((a === G_LV || a === G_V) && (b === G_V || b === G_T)) brk = false;
    else if ((a === G_LVT || a === G_T) && b === G_T) brk = false;
    else if (b === G_EXTEND || b === G_ZWJ || b === G_SPACING || a === G_PREPEND) brk = false;
    else if (conj === 2 && RE_INDIC_CONS.test(String.fromCodePoint(cps[j]))) brk = false;
    else if (pictZwj && a === G_ZWJ && RE_PICT.test(String.fromCodePoint(cps[j]))) brk = false;
    else if (a === G_RI && b === G_RI && ri % 2 === 1) brk = false;
    if (brk) out.push(p.at[j]);
  }
  return out;
}

// word classes
var W_OTHER = 0, W_CR = 1, W_LF = 2, W_NEWLINE = 3, W_EXTEND = 4, W_ZWJ = 5, W_RI = 6, W_FORMAT = 7, W_KATAKANA = 8, W_HEBREW = 9, W_ALETTER = 10,
  W_SQUOTE = 11, W_DQUOTE = 12, W_MIDNUMLET = 13, W_MIDLETTER = 14, W_MIDNUM = 15, W_NUMERIC = 16, W_EXTENDNUMLET = 17, W_WSEG = 18, W_IDEO = 19, W_SA = 20;
var RE_KATA = /[\p{Script=Katakana}\u3031-\u3035\u309b\u309c\u30a0\u30fc\uff70]/u, RE_HEB = /\p{Script=Hebrew}/u, RE_ALPHA = /\p{Alphabetic}/u;
var RE_IDEO = /[\p{Ideographic}\p{Script=Hiragana}]/u, RE_SA = /[\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;
var RE_ND = /\p{Nd}/u, RE_PC = /\p{Pc}/u, RE_LETTER = /\p{L}/u;
var MIDNUMLET = '.\u2018\u2019\u2024\ufe52\uff07\uff0e', MIDLETTER = ':\u00b7\u0387\u055f\u05f4\u2027\ufe13\ufe55\uff1a',
  MIDNUM = ',;\u037e\u0589\u060c\u060d\u066c\u07f8\u2044\ufe10\ufe14\ufe50\ufe54\uff0c\uff1b';
var WSEG = [0x20, 0x1680, 0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2006, 0x2008, 0x2009, 0x200a, 0x205f, 0x3000];
var W_CACHE = create(null);
function wordClass(c) {
  var k = W_CACHE[c];
  if (k !== undefined) return k;
  var ch = String.fromCodePoint(c);
  if (c === 13) k = W_CR;
  else if (c === 10) k = W_LF;
  else if (c === 11 || c === 12 || c === 0x85 || c === 0x2028 || c === 0x2029) k = W_NEWLINE;
  else if (c === 0x200d) k = W_ZWJ;
  else if (c >= 0x1f1e6 && c <= 0x1f1ff) k = W_RI;
  else if (c >= 0xd800 && c <= 0xdfff) k = W_OTHER;
  else if (RE_GEXT.test(ch) || RE_MC.test(ch)) k = W_EXTEND;
  else if (c !== 0x200b && c !== 0x2060 && /\p{Cf}/u.test(ch)) k = W_FORMAT;
  else if (c === 39) k = W_SQUOTE;
  else if (c === 34) k = W_DQUOTE;
  else if (MIDNUMLET.indexOf(ch) >= 0) k = W_MIDNUMLET;
  else if (MIDLETTER.indexOf(ch) >= 0) k = W_MIDLETTER;
  else if (MIDNUM.indexOf(ch) >= 0) k = W_MIDNUM;
  else if (RE_ND.test(ch) && !(c >= 0xff10 && c <= 0xff19)) k = W_NUMERIC;
  else if (RE_PC.test(ch) || c === 0x202f) k = W_EXTENDNUMLET;
  else if (WSEG.indexOf(c) >= 0) k = W_WSEG;
  else if (RE_KATA.test(ch)) k = W_KATAKANA;
  else if (RE_IDEO.test(ch)) k = W_IDEO;
  else if (RE_SA.test(ch)) k = W_SA;
  else if (RE_HEB.test(ch) && RE_LETTER.test(ch)) k = W_HEBREW;
  else if (RE_ALPHA.test(ch)) k = W_ALETTER;
  else k = W_OTHER;
  W_CACHE[c] = k;
  return k;
}
function ahLetter(k) { return k === W_ALETTER || k === W_HEBREW; }
function midNumLetQ(k) { return k === W_MIDNUMLET || k === W_SQUOTE; }
function wordIgnored(k) { return k === W_EXTEND || k === W_FORMAT || k === W_ZWJ; }
function wordBreaks(s) {
  var p = codePoints(s), cps = p.cps, n = cps.length, out = [0];
  if (!n) return out;
  var cls = [];
  for (var i = 0; i < n; i++) cls.push(wordClass(cps[i]));
  // the nearest class before j and after j-1 that WB4 does not absorb
  function before(j) { j--; while (j > 0 && wordIgnored(cls[j]) && !(cls[j - 1] === W_CR || cls[j - 1] === W_LF || cls[j - 1] === W_NEWLINE)) j--; return j; }
  function after(j) { while (j < n && wordIgnored(cls[j])) j++; return j; }
  var riRun = 0;
  for (var j = 1; j < n; j++) {
    var a = cls[j - 1], b = cls[j], brk = true;
    if (a === W_CR && b === W_LF) brk = false;
    else if (a === W_CR || a === W_LF || a === W_NEWLINE || b === W_CR || b === W_LF || b === W_NEWLINE) brk = true;
    else if (a === W_ZWJ && RE_PICT.test(String.fromCodePoint(cps[j]))) brk = false;
    else if (a === W_WSEG && b === W_WSEG) brk = false;
    else if (wordIgnored(b)) brk = false;
    else {
      var ia = before(j), A = cls[ia], ib = after(j + 1), B2 = ib < n ? cls[ib] : -1;
      var ia2 = ia > 0 ? before(ia) : -1, A0 = ia2 >= 0 ? cls[ia2] : -1;
      if (ahLetter(A) && ahLetter(b)) brk = false;
      else if (ahLetter(A) && (b === W_MIDLETTER || midNumLetQ(b)) && ahLetter(B2)) brk = false;
      else if (ahLetter(A0) && (A === W_MIDLETTER || midNumLetQ(A)) && ahLetter(b)) brk = false;
      else if (A === W_HEBREW && b === W_SQUOTE) brk = false;
      else if (A === W_HEBREW && b === W_DQUOTE && B2 === W_HEBREW) brk = false;
      else if (A0 === W_HEBREW && A === W_DQUOTE && b === W_HEBREW) brk = false;
      else if (A === W_NUMERIC && b === W_NUMERIC) brk = false;
      else if (ahLetter(A) && b === W_NUMERIC) brk = false;
      else if (A === W_NUMERIC && ahLetter(b)) brk = false;
      else if (A0 === W_NUMERIC && (A === W_MIDNUM || midNumLetQ(A)) && b === W_NUMERIC) brk = false;
      else if (A === W_NUMERIC && (b === W_MIDNUM || midNumLetQ(b)) && B2 === W_NUMERIC) brk = false;
      else if (A === W_KATAKANA && b === W_KATAKANA) brk = false;
      else if ((ahLetter(A) || A === W_NUMERIC || A === W_KATAKANA || A === W_EXTENDNUMLET) && b === W_EXTENDNUMLET) brk = false;
      else if (A === W_EXTENDNUMLET && (ahLetter(b) || b === W_NUMERIC || b === W_KATAKANA)) brk = false;
      else if (A === W_SA && b === W_SA) brk = false;
      else if (A === W_RI && b === W_RI) {
        riRun = 0;
        for (var r = ia; r >= 0 && (cls[r] === W_RI || wordIgnored(cls[r])); r--) if (cls[r] === W_RI) riRun++;
        brk = riRun % 2 === 0;
      }
    }
    if (brk) out.push(p.at[j]);
  }
  out.push(s.length);
  return out;
}
function wordLike(s, from, to) {
  var p = codePoints(s.slice(from, to));
  for (var i = 0; i < p.cps.length; i++) {
    var k = wordClass(p.cps[i]);
    if (k === W_ALETTER || k === W_HEBREW || k === W_NUMERIC || k === W_KATAKANA || k === W_IDEO || k === W_SA) return true;
  }
  return false;
}

// sentence classes
var S_OTHER = 0, S_CR = 1, S_LF = 2, S_SEP = 3, S_EXTEND = 4, S_FORMAT = 5, S_SP = 6, S_LOWER = 7, S_UPPER = 8, S_OLETTER = 9, S_NUMERIC = 10, S_ATERM = 11, S_STERM = 12, S_CLOSE = 13, S_SCONT = 14;
var RE_LOWER = /\p{Lowercase}/u, RE_UPPER = /[\p{Uppercase}\p{Lt}]/u, RE_STERM = /\p{Sentence_Terminal}/u, RE_WS = /\p{White_Space}/u,
  RE_CLOSE = /[\p{Ps}\p{Pe}\p{Pi}\p{Pf}"'\u00ab\u00bb]/u;
var SCONT = ',-:;\u037e\u055d\u060c\u060d\u07f8\u1802\u1808\u2013\u2014\u3001\ufe10\ufe11\ufe13\ufe31\ufe32\ufe50\ufe51\ufe55\ufe58\ufe63\uff0c\uff0d\uff1a\uff1b\uff64';
var S_CACHE = create(null);
function sentenceClass(c) {
  var k = S_CACHE[c];
  if (k !== undefined) return k;
  var ch = String.fromCodePoint(c);
  if (c === 13) k = S_CR;
  else if (c === 10) k = S_LF;
  else if (c === 0x85 || c === 0x2028 || c === 0x2029) k = S_SEP;
  else if (c >= 0xd800 && c <= 0xdfff) k = S_OTHER;
  else if (RE_GEXT.test(ch) || RE_MC.test(ch) || c === 0x200d) k = S_EXTEND;
  else if (/\p{Cf}/u.test(ch)) k = S_FORMAT;
  else if (RE_WS.test(ch)) k = S_SP;
  else if (RE_LOWER.test(ch)) k = S_LOWER;
  else if (RE_UPPER.test(ch)) k = S_UPPER;
  else if (RE_ALPHA.test(ch) || c === 0xa0 || c === 0x5f3) k = S_OLETTER;
  else if (RE_ND.test(ch)) k = S_NUMERIC;
  else if (c === 0x2e || c === 0x2024 || c === 0xfe52 || c === 0xff0e) k = S_ATERM;
  else if (RE_STERM.test(ch)) k = S_STERM;
  else if (RE_CLOSE.test(ch)) k = S_CLOSE;
  else if (SCONT.indexOf(ch) >= 0) k = S_SCONT;
  else k = S_OTHER;
  S_CACHE[c] = k;
  return k;
}
function sentenceBreaks(s) {
  var p = codePoints(s), cps = p.cps, n = cps.length, out = [0];
  if (!n) return out;
  // SB5: Extend and Format join what precedes them; the rest are the items
  var cls = [], idx = [];
  for (var i = 0; i < n; i++) {
    var k = sentenceClass(cps[i]);
    if ((k === S_EXTEND || k === S_FORMAT) && cls.length && cls[cls.length - 1] !== S_SEP && cls[cls.length - 1] !== S_CR && cls[cls.length - 1] !== S_LF) continue;
    cls.push(k); idx.push(i);
  }
  function paraSep(k) { return k === S_SEP || k === S_CR || k === S_LF; }
  function saTerm(k) { return k === S_ATERM || k === S_STERM; }
  for (var j = 1; j < cls.length; j++) {
    var a = cls[j - 1], b = cls[j], brk;
    if (a === S_CR && b === S_LF) brk = false;
    else if (paraSep(a)) brk = true;
    else {
      var t = j - 1, sp = false;
      while (t >= 0 && cls[t] === S_SP) { t--; sp = true; }
      var spStart = t;
      while (t >= 0 && cls[t] === S_CLOSE) t--;
      if (t < 0 || !saTerm(cls[t])) brk = false;
      else {
        var term = cls[t], direct = t === j - 1;
        if (direct && term === S_ATERM && b === S_NUMERIC) brk = false;
        else if (direct && term === S_ATERM && t > 0 && (cls[t - 1] === S_UPPER || cls[t - 1] === S_LOWER) && b === S_UPPER) brk = false;
        else if (term === S_ATERM && lowerFollows(cls, j)) brk = false;
        else if (b === S_SCONT || saTerm(b)) brk = false;
        else if (!sp && spStart === j - 1 && (b === S_CLOSE || b === S_SP || paraSep(b))) brk = false;
        else if (!sp && (b === S_CLOSE || b === S_SP || paraSep(b))) brk = false;
        else if (b === S_SP || paraSep(b)) brk = false;
        else brk = true;
      }
    }
    if (brk) out.push(p.at[idx[j]]);
  }
  out.push(s.length);
  return out;
}
// SB8: ATerm Close* Sp* × ( ¬(OLetter | Upper | Lower | ParaSep | SATerm) )* Lower
function lowerFollows(cls, j) {
  for (; j < cls.length; j++) {
    var k = cls[j];
    if (k === S_LOWER) return true;
    if (k === S_OLETTER || k === S_UPPER || k === S_SEP || k === S_CR || k === S_LF || k === S_ATERM || k === S_STERM) return false;
  }
  return false;
}

function Segmenter() {
  // the legacy RegExp statics stay as the caller left them
  intlTz(9);
  try {
  needNew(new.target, 'Segmenter');
  var sg = newIntl(new.target, SegmenterP), s = slotRec('Segmenter');
  var requested = localeList(arguments[0]), o = getOptionsObject(arguments[1]);
  getOption(o, 'localeMatcher', 'string', ['lookup', 'best fit'], 'best fit');
  var r = resolveLocale(numHas, requested, {}, [], null);
  s.locale = r.locale;
  s.granularity = getOption(o, 'granularity', 'string', ['grapheme', 'word', 'sentence'], 'grapheme');
  SLOTS.set(sg, s);
  return sg;
  } finally { intlTz(10); }
}
var SegmenterP = sealProto(Segmenter);
var SegmentsP = create(Object.prototype), SegmentIteratorP = create(Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]())));
function segBreaks(s) {
  if (!s.breaks) s.breaks = s.granularity === 'word' ? wordBreaks(s.string) : s.granularity === 'sentence' ? sentenceBreaks(s.string) : graphemeBreaks(s.string);
  return s.breaks;
}
function segmentData(s, from, to) {
  var o = {};
  dataProp(o, 'segment', s.string.slice(from, to));
  dataProp(o, 'index', from);
  dataProp(o, 'input', s.string);
  if (s.granularity === 'word') dataProp(o, 'isWordLike', wordLike(s.string, from, to));
  return o;
}
hide(SegmenterP, 'segment', function segment(string) {
  var sg = slotsOf(this, 'Segmenter', 'Intl.Segmenter.prototype.segment');
  var str = toStr(string), segs = create(SegmentsP), s = slotRec('Segments');
  s.string = str;
  s.granularity = sg.granularity;
  s.breaks = null;
  SLOTS.set(segs, s);
  return segs;
});
hide(SegmenterP, 'resolvedOptions', function resolvedOptions() {
  var s = slotsOf(this, 'Segmenter', 'Intl.Segmenter.prototype.resolvedOptions'), r = {};
  dataProp(r, 'locale', s.locale);
  dataProp(r, 'granularity', s.granularity);
  return r;
});
tag(SegmenterP, 'Intl.Segmenter');
hide(SegmentsP, 'containing', function containing(index) {
  var s = slotsOf(this, 'Segments', '%Segments.prototype%.containing');
  var n = toIntegerOrInfinity(+index), len = s.string.length;
  if (n < 0 || n >= len) return undefined;
  var b = segBreaks(s), lo = 0, hi = b.length - 1;
  while (hi - lo > 1) { var mid = (lo + hi) >> 1; if (b[mid] <= n) lo = mid; else hi = mid; }
  return segmentData(s, b[lo], b[hi]);
});
hide(SegmentsP, Symbol.iterator, function () {
  var s = slotsOf(this, 'Segments', '%Segments.prototype%[@@iterator]');
  var it = create(SegmentIteratorP), is = slotRec('SegmentIterator');
  is.segments = s;
  is.pos = 0;
  SLOTS.set(it, is);
  return it;
});
defineProperty(SegmentsP[Symbol.iterator], 'name', { value: '[Symbol.iterator]' });
hide(SegmentIteratorP, 'next', function next() {
  var is = slotsOf(this, 'SegmentIterator', '%SegmentIterator.prototype%.next'), s = is.segments;
  var b = segBreaks(s), len = s.string.length;
  if (is.pos >= len) return { value: undefined, done: true };
  var lo = 0, hi = b.length - 1;
  while (hi - lo > 1) { var mid = (lo + hi) >> 1; if (b[mid] <= is.pos) lo = mid; else hi = mid; }
  var from = is.pos, to = b[hi];
  is.pos = to;
  return { value: segmentData(s, from, to), done: false };
});
tag(SegmentIteratorP, 'Segmenter String Iterator');

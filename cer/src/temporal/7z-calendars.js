
// ---- calendars other than ISO 8601 (Intl era and month code proposal)
// Each calendar gives its arithmetic years as epoch-day starts and month
// lengths; the rest (month codes, fields, add, until) is shared.
// Chinese and Korean (dangi) years come from a table for 1800-2200 (ICU4X's
// data for 1900-2122, ICU's results for the rest), Umm al-Qura years from
// ICU's for AH 1300-1600; outside them the Chinese and Korean calendars
// follow mean lunations, Umm al-Qura the civil calendar.

var RD_EPOCH = 719163; // RD of 1970-01-01
function edOfISO(y, m, d) { return epochDays(y, m, d); }
function isoOfEd(ed) { return fromEpochDays(ed); }

var ERA_TABLE = {
  buddhist: [['be', 'epoch']],
  coptic: [['am', 'epoch']],
  ethioaa: [['aa', 'epoch']],
  ethiopic: [['am', 'epoch'], ['aa', 'offset', -5499]],
  gregory: [['ce', 'epoch', 0, 'ad'], ['bce', 'negative', 0, 'bc']],
  hebrew: [['am', 'epoch']],
  indian: [['shaka', 'epoch']],
  'islamic-civil': [['ah', 'epoch'], ['bh', 'negative']],
  'islamic-tbla': [['ah', 'epoch'], ['bh', 'negative']],
  'islamic-umalqura': [['ah', 'epoch'], ['bh', 'negative']],
  japanese: [['reiwa', 'offset', 2019], ['heisei', 'offset', 1989], ['showa', 'offset', 1926], ['taisho', 'offset', 1912], ['meiji', 'offset', 1868], ['ce', 'epoch', 0, 'ad'], ['bce', 'negative', 0, 'bc']],
  persian: [['ap', 'epoch']],
  roc: [['roc', 'epoch'], ['broc', 'negative']]
};
function canonEra(cal, era) {
  var t = ERA_TABLE[cal];
  if (t === undefined) return undefined;
  for (var i = 0; i < t.length; i++) if (t[i][0] === era || (t[i][3] !== undefined && t[i][3] === era)) return t[i][0];
  return undefined;
}
function yearForEra(cal, era, eraYear) {
  var t = ERA_TABLE[cal];
  for (var i = 0; i < t.length; i++) {
    if (t[i][0] !== era) continue;
    if (t[i][1] === 'epoch') return eraYear;
    if (t[i][1] === 'negative') return 1 - eraYear;
    return t[i][2] + eraYear - 1;
  }
}

// ---- year tables
function unpackTable(s) {
  var out = [];
  for (var i = 0; i < s.length; i += 4) out.push(parseInt(s.slice(i, i + 4), 36));
  return out;
}
var LUNATION = 29.530588853;
// a table calendar: years y0.. with packed (leap ordinal << 13 | 30-day bits)
function TableYears(y0, start, data, months12) {
  this.y0 = y0; this.start0 = start; this.data = data; this.v = null; this.starts = null; this.months12 = months12;
}
TableYears.prototype.load = function () {
  if (this.v !== null) return;
  this.v = unpackTable(this.data);
  this.starts = [this.start0];
  for (var i = 0; i < this.v.length; i++) this.starts.push(this.starts[i] + this.lens(i).reduce(function (a, b) { return a + b; }, 0));
};
TableYears.prototype.lens = function (i) {
  var v = this.v[i], leap = v >> 13, n = this.months12 ? 12 : (leap ? 13 : 12), out = [];
  for (var k = 0; k < n; k++) out.push((v >> k) & 1 ? 30 : 29);
  return out;
};
TableYears.prototype.has = function (y) { this.load(); return y >= this.y0 && y < this.y0 + this.v.length; };
TableYears.prototype.info = function (y) {
  var i = y - this.y0;
  return { start: this.starts[i], lens: this.lens(i), leap: this.months12 ? 0 : this.v[i] >> 13 };
};
TableYears.prototype.end = function () { this.load(); return this.starts[this.v.length]; };

// mean-lunation years beyond a lunisolar table: 7 leap years in 19, the
// leap month after the sixth
function metonicMonthsBefore(y) { return fdiv(235 * y - 234, 19); }
function metonicLeap(y) { return mod(7 * y + 1, 19) < 7; }
function lunarApprox(tab, y) {
  var before = y < tab.y0;
  var anchorY = before ? tab.y0 : tab.y0 + tab.v.length;
  var anchorEd = before ? tab.start0 : tab.end();
  var k0 = metonicMonthsBefore(y) - metonicMonthsBefore(anchorY);
  var leap = metonicLeap(y), n = leap ? 13 : 12, lens = [];
  var s = MathFloor(anchorEd + k0 * LUNATION + 0.5);
  var prev = s;
  for (var k = 1; k <= n; k++) {
    var e = MathFloor(anchorEd + (k0 + k) * LUNATION + 0.5);
    lens.push(e - prev); prev = e;
  }
  return { start: s, lens: lens, leap: leap ? 7 : 0 };
}

// ---- the calendars' years
function sumLens(lens) { var t = 0; for (var i = 0; i < lens.length; i++) t += lens[i]; return t; }
function isoLens(y) { var out = []; for (var m = 1; m <= 12; m++) out.push(daysInMonth(y, m)); return out; }
function hebrewElapsed(y) {
  var m = fdiv(235 * y - 234, 19);
  var parts = 12084 + 13753 * m;
  var d = 29 * m + MathFloor(parts / 25920);
  return mod(3 * (d + 1), 7) < 3 ? d + 1 : d;
}
function hebrewNewYear(y) {
  var ny0 = hebrewElapsed(y - 1), ny1 = hebrewElapsed(y), ny2 = hebrewElapsed(y + 1);
  var corr = ny2 - ny1 === 356 ? 2 : ny1 - ny0 === 382 ? 1 : 0;
  return -1373427 + ny1 + corr - RD_EPOCH;
}
function islamicStart(epochRd, y) { return epochRd - 1 + (y - 1) * 354 + fdiv(3 + 11 * y, 30) + 1 - RD_EPOCH; }
function islamicLeap(y) { return mod(14 + 11 * y, 30) < 11; }
function islamicLens(y) {
  var out = [];
  for (var m = 1; m <= 12; m++) out.push(m % 2 === 1 ? 30 : 29);
  if (islamicLeap(y)) out[11] = 30;
  return out;
}
var PERSIAN_EPOCH = epochDays(622, 3, 21);
function persianStart(y) { return PERSIAN_EPOCH + 365 * (y - 1) + fdiv(8 * y + 21, 33); }
function copticStart(epochRd, y) { return epochRd - 1 + 365 * (y - 1) + fdiv(y, 4) + 1 - RD_EPOCH; }
var COPTIC_RD = 103605, ETHIOPIC_RD = 2796;

var CHINESE_TABLE = new TableYears(1800, -62067, '14190252015g0lnt02w51hfu01aj010n13rr01uj02560tsk01g428g50285022z1cff00x901v10xuy02ay02ac0uo502md1jth0239010t1act024502p611gk02w21wzu02mi023a1cfq01220251103u01g202w50thm011n1gnr023v0122145x02ax01g210v902791q2z01u5023x1isq014k02ax17pu02oi02lh0uh901ue1ol1025201ck14mh02x502vm0y7a010n1zkn01uj028q1cr801g401ft16dv0237010r0rbv01v11gtm02p602as17bd02mh02390zsb010t2ca5024502p61e3o02w402mi176d023a01120red02511pea01g202w516bu018r023f0zti012i028p0nki01g21dlx02790217160b00j1012j0l7t02p51keq02vm02lh174d021i00ja0zw501ck02w90p0202vm1aue010r021j15me028q01ck0s7d01ft1j0z0237010r1aaj023x012i110502as02890o7n02391ir10112023x167e014i02p10v2i02mi1mz9023b011y1ad1025101ci0yhx02w5018q0rrr023f1isa012i029516j6028i0279100b02171oyz00j1012l1ai102p502oi11d102lh22q5021i00ja19dh01cl02w917yq02vm02li0rbq021j1p0600nu01cl16fd01ft01ar0zsb010r021n0n6i012i1jyt02as0289176b0239010t0xpp02451vhm015e02p11e1602mi02hh0zse011y02450n8y01ci1b5101et018r14ev02i301220rfa029528gi028i02791dfv021700x712zf014d02960ocy02oi1kbp02lh021h160d00xi014l0rze02x51qxe02vm02li1aae021j011y0wyd01g501ft0s5v01ar1iqz010r021n1656012i0291107e028a1q510239010t1act0245014a0xwl02p102mi0uxh02hi1jke011y0245167m01ci02w50yfe01aj1ndj00x701231ady029601g2106d0285022z0n1700x71gez014d02ay17bm02oi02lh10sr021h1val00xi01bp1ay202x502vm11d102lm021i0tdi01221gph01g501fu14sz01at010r0xnb023f282i012i02911cui028a026t163v011p023x0n6y014a1gv902p102mi17o502l201u60xpp0252014k0fc502w51b4a01aj02l313rq01uj02560tsk01g41j5x0285022z1cff00x901uz0xuy02ay22xg02oy02md1dhx0239010t0xil01bp02p60v5002w21kcm02mi023a1cfq01220251103u01g202w50ll6011n1ac7023v0122142d029501g20ujp02791jrf01u5023x165m014k', false);
var DANGI_TABLE = new TableYears(1800, -62067, '14190252015g0lnt02w51hfu01aj010n13rr01uj02560tsk01g428g50285022z1cff00x901v10xuy02ay02ac0uo502md1jth0239010t1act024502p611gk02w21wzu02mi023a1cfq01220251103u01g202w50thm011n1gnr023v0122145x02ax01g210v902791q2z01u5023x1isq014k02ax17pu02oi02lh0uh901ue1ol1025201ck14mh02x502vm0y7a010n1zkn01uj028q1cr801g401ft16dv0237010r0rbv01v11gtm02p602as17bd02mh02390zsb010t2ca5024502p61e3o02w402mi176d023a011y0red02511pea01g202w516bu018r023f0zti012i028p0nki01g21dlx0279021715ln023x012i0l7t02ax1jyq02oi02lh174d01ue00j90zvx01ck02p50osy02vm1aue010n021j15me025601ck0s6h01ft1j0z0237010r1aaj01v10296110402as02890o7n02391iqz010t023x165m02pe02p00v2h02mi1q51023a011y1ad1025101ci0yhx02w502tm0rrq023f1is6012i028p16j601g201et100b02171okr00j1012j1ai102p502oi10yt02lh22q5021i00ja1cj101ck02p517rm02vm02li0rbq021j1ol2028q01ck14uh01ft01ar0zs7010r021n0n6i00oa1jyt02as0289176b0239010t0rbx023x1vhm015e02p117pm02mi02390zsd011y02450n8q01ci1b5102w502tm14eu02hn01220rf9029528gi01g202791cnf021700x712zf012l02950ocy02oi1kbp02lh0219160d00ja014l0rzd02w91qqa02vm02li1aae021j00ye0wxh01cl02x50s5u01ar1iqz010r021n1656012i028l107d02891q4z0239010t1act0245014a0xwl02p102mi0uj902hh1ir2011y0245167m01ci02w511l6018q1ndj02i301221adx029501g2102t0279018r0tcn00x71fmj014d029517bm02oi02lh10sr021h1val00xi014l1ay202x502vm11d102li021i0tda00ye1fx101cl02x514sy01ar010r0xnb021n282i012i02911cui02890239163v010t023x0n6y014a1gv902p102mi17kl02hi01u60xpp0245014i0fc502w51e8a01ai02hj13rq012302520tsk01g21j51028501aj1cbf00x701uj0xui02ay22xe02oy02md1dhn021h00x90xgt014l02p60v4i02w21kcl02lm021i1cc6011y02510yay01fu02w30ll2010r1glz023f0122142d029101fu0tr902391iqz011p023x165m014a', false);
var UMALQURA_TABLE = new TableYears(1300, -31826, '011x00iz01tj00ja012u00oc028l023u01ue00wu01ul00je014l00q2028b023a010u00j1012l028q01g202zp02ve02l2021i024501bo02p502aa0279018r023f00nu01cp015g02p102mi0239011201v900l001d501ck01bd011100gt00xp01x600qc0295027e021h00x9021p00ka01cp02wa02vo02lm02fq00xa0225012i02mt02mi0237010r021n011601bp02w902mq02ll021h00x9012l025m01d002xd02oy023u01ui00ka014p02b601gk01c9011x00iz00yj024a014k02p502mq023p01t900h901rh00ka0251023p021700wn01tj00ja01v902nd02mq02hh01t700gr00yj01xx015e02p102mi0239011p023x00q202c202bo02a10239010t014d029601ck02q102oi023q01ue00j2012l00oa028l023u01u500wt01ul00je014l014a02mt023e01ta00ha0125025601ck01b9027b021900x9012l028q01g4030p02vm02li021i00nq01bp02ay02aa027901aj023f01220256014k02p5028i023e011200hi012t025u01ck01bd011x00j100xp01x6012s0295028i0239010t021p00yi025501bm02vp02sq02hi01ta023x012i02n902mi02l1017v02fv011601bp02pe02n802ll021h00x901v1025m01d402xd02p002mi022200ka014p029e029401ch019100x701uj00je014l02p502mq02hy01u600vi01ul00yi0251023u021900wr01tj00xi01v902ne02mq023p01u300iz01230255015e02px02oi0279011x0245014k02ax01ia01fp013n023v00ye01xy015e02at028a023900x9009p00kd01y2014k0149010t00gr01pz00ae012l0296024q023a010r009n00jf014m02p602ac02me0231010t023h012201g501ft02z702tm023a011y01bp02ay02ac', true);

// info(y): { start: epoch day of the year's first day, lens: month lengths,
// leap: the leap month's ordinal or 0 }; approx(ed): a year near ed's
var CAL_DEFS = {};
function isoBased(offset) {
  return {
    info: function (y) { var iy = y - offset; return { start: epochDays(iy, 1, 1), lens: isoLens(iy), leap: 0 }; },
    approx: function (ed) { return fromEpochDays(ed).year + offset; },
    leapYear: function (y, inf) { return isLeap(y - offset); },
    isoBased: true, offset: offset
  };
}
CAL_DEFS.gregory = isoBased(0);
CAL_DEFS.japanese = isoBased(0);
CAL_DEFS.buddhist = isoBased(543);
CAL_DEFS.roc = isoBased(-1911);
function copticDef(epochRd, yoff) {
  return {
    info: function (y) {
      var ay = y - yoff, lens = [];
      for (var m = 0; m < 12; m++) lens.push(30);
      lens.push(mod(ay, 4) === 3 ? 6 : 5);
      return { start: copticStart(epochRd, ay), lens: lens, leap: 0 };
    },
    approx: function (ed) { return MathFloor((ed - (epochRd - RD_EPOCH)) / 365.25) + 1 + yoff; },
    leapYear: function (y) { return mod(y - yoff, 4) === 3; },
    m13: true
  };
}
CAL_DEFS.coptic = copticDef(COPTIC_RD, 0);
CAL_DEFS.ethiopic = copticDef(ETHIOPIC_RD, 0);
CAL_DEFS.ethioaa = copticDef(ETHIOPIC_RD, 5500);
CAL_DEFS.indian = {
  info: function (y) {
    var gy = y + 78, lp = isLeap(gy);
    var lens = [lp ? 31 : 30, 31, 31, 31, 31, 31, 30, 30, 30, 30, 30, 30];
    return { start: epochDays(gy, 3, lp ? 21 : 22), lens: lens, leap: 0 };
  },
  approx: function (ed) { return fromEpochDays(ed).year - 78; },
  leapYear: function (y) { return isLeap(y + 78); }
};
CAL_DEFS.persian = {
  info: function (y) {
    var s = persianStart(y), n = persianStart(y + 1) - s;
    return { start: s, lens: [31, 31, 31, 31, 31, 31, 30, 30, 30, 30, 30, n - 336], leap: 0 };
  },
  approx: function (ed) { return MathFloor((ed - PERSIAN_EPOCH) / 365.2424) + 1; },
  leapYear: function (y) { return persianStart(y + 1) - persianStart(y) === 366; }
};
function islamicDef(epochRd, table) {
  return {
    info: function (y) {
      if (table !== undefined && table.has(y)) return table.info(y);
      return { start: islamicStart(epochRd, y), lens: islamicLens(y), leap: 0 };
    },
    approx: function (ed) { return MathFloor((ed - (epochRd - RD_EPOCH)) / 354.36667) + 1; },
    leapYear: function (y, inf) { return sumLens(inf.lens) > 354; }
  };
}
CAL_DEFS['islamic-civil'] = islamicDef(227015);
CAL_DEFS['islamic-tbla'] = islamicDef(227014);
CAL_DEFS['islamic-umalqura'] = islamicDef(227015, UMALQURA_TABLE);
CAL_DEFS.hebrew = {
  info: function (y) {
    var s = hebrewNewYear(y), n = hebrewNewYear(y + 1) - s;
    var leap = metonicLeap(y);
    var long = n === 355 || n === 385, short = n === 353 || n === 383;
    var lens = [30, long ? 30 : 29, short ? 29 : 30, 29, 30];
    if (leap) lens.push(30);
    lens.push(29, 30, 29, 30, 29, 30, 29);
    return { start: s, lens: lens, leap: leap ? 6 : 0 };
  },
  approx: function (ed) { return MathFloor((ed - (-1373427 - RD_EPOCH)) / 365.2468) + 1; },
  leapYear: function (y) { return metonicLeap(y); },
  lunisolar: 'hebrew'
};
function chineseDef(table) {
  return {
    info: function (y) { return table.has(y) ? table.info(y) : lunarApprox(table, y); },
    approx: function (ed) { return fromEpochDays(ed).year; },
    leapYear: function (y, inf) { return inf.lens.length === 13; },
    lunisolar: 'chinese'
  };
}
CAL_DEFS.chinese = chineseDef(CHINESE_TABLE);
CAL_DEFS.dangi = chineseDef(DANGI_TABLE);

var YEAR_CACHE = new Map();
function calYear(cal, y) {
  var key = cal + ':' + y;
  var r = YEAR_CACHE.get(key);
  if (r !== undefined) return r;
  if (YEAR_CACHE.size > 4000) YEAR_CACHE.clear();
  r = CAL_DEFS[cal].info(y);
  r.days = sumLens(r.lens);
  YEAR_CACHE.set(key, r);
  return r;
}
// a year far outside any date Temporal can hold
var MAX_CAL_YEAR = 300000;
function checkCalYear(y) { if (!(MathAbs(y) <= MAX_CAL_YEAR)) throw RE('date out of range'); }
function calFromEd(cal, ed) {
  var def = CAL_DEFS[cal], y = def.approx(ed);
  while (calYear(cal, y).start > ed) y--;
  while (calYear(cal, y + 1).start <= ed) y++;
  var inf = calYear(cal, y), rest = ed - inf.start, m = 0;
  while (rest >= inf.lens[m]) { rest -= inf.lens[m]; m++; }
  return { year: y, month: m + 1, day: rest + 1, info: inf };
}
function calToEd(cal, y, m, d) {
  var inf = calYear(cal, y), ed = inf.start;
  for (var i = 0; i < m - 1; i++) ed += inf.lens[i];
  return ed + d - 1;
}
function calIntegersToISO(cal, y, m, d) {
  checkCalYear(y);
  var inf = calYear(cal, y);
  if (m < 1 || m > inf.lens.length || d < 1 || d > inf.lens[m - 1]) throw RE('invalid date');
  return isoOfEd(calToEd(cal, y, m, d));
}

// ---- month codes
function calMonthCode(cal, inf, ord) {
  var L = inf.leap;
  if (L && ord === L) return 'M' + padN(ord - 1, 2) + 'L';
  return 'M' + padN(L && ord > L ? ord - 1 : ord, 2);
}
function isValidMonthCodeFor(cal, mc) {
  var p = parseMonthCode(mc);
  if (!p.leap) return p.month <= 12 || (p.month === 13 && CAL_DEFS[cal].m13 === true);
  var ls = CAL_DEFS[cal].lunisolar;
  if (ls === 'chinese') return p.month >= 1 && p.month <= 12;
  if (ls === 'hebrew') return p.month === 5;
  return false;
}
function yearContainsMonthCode(cal, y, mc) {
  var p = parseMonthCode(mc);
  if (!p.leap) return true;
  var inf = calYear(cal, y);
  return inf.leap !== 0 && inf.leap - 1 === p.month;
}
function constrainMonthCode(cal, y, mc, overflow) {
  if (yearContainsMonthCode(cal, y, mc)) return mc;
  if (overflow === 'reject') throw RE('monthCode ' + mc + ' does not occur in year ' + y);
  var p = parseMonthCode(mc);
  if (CAL_DEFS[cal].lunisolar === 'hebrew') return 'M06';
  return 'M' + padN(p.month, 2);
}
function monthCodeToOrdinal(cal, y, mc) {
  var p = parseMonthCode(mc), L = calYear(cal, y).leap;
  if (p.leap) return L;
  return L && p.month >= L ? p.month + 1 : p.month;
}

// ---- eras
function calEra(cal, d, y) {
  switch (cal) {
    case 'gregory': return y >= 1 ? ['ce', y] : ['bce', 1 - y];
    case 'japanese':
      var ed = epochDays(d.year, d.month, d.day);
      if (ed >= epochDays(2019, 5, 1)) return ['reiwa', y - 2018];
      if (ed >= epochDays(1989, 1, 8)) return ['heisei', y - 1988];
      if (ed >= epochDays(1926, 12, 25)) return ['showa', y - 1925];
      if (ed >= epochDays(1912, 7, 30)) return ['taisho', y - 1911];
      if (ed >= epochDays(1873, 1, 1)) return ['meiji', y - 1867];
      return y >= 1 ? ['ce', y] : ['bce', 1 - y];
    case 'buddhist': return ['be', y];
    case 'roc': return y >= 1 ? ['roc', y] : ['broc', 1 - y];
    case 'coptic': return ['am', y];
    case 'ethioaa': return ['aa', y];
    case 'ethiopic': return y >= 1 ? ['am', y] : ['aa', y + 5500];
    case 'hebrew': return ['am', y];
    case 'indian': return ['shaka', y];
    case 'persian': return ['ap', y];
    case 'islamic-civil': case 'islamic-tbla': case 'islamic-umalqura': return y >= 1 ? ['ah', y] : ['bh', 1 - y];
  }
  return [undefined, undefined];
}

// ---- CalendarISOToDate
function nonISOToDate(cal, d) {
  var ed = epochDays(d.year, d.month, d.day);
  var c = calFromEd(cal, ed), inf = c.info;
  var e = calEra(cal, d, c.year);
  return {
    era: e[0], eraYear: e[1], year: c.year, month: c.month, monthCode: calMonthCode(cal, inf, c.month), day: c.day,
    dayOfWeek: dayOfWeek(d), dayOfYear: ed - inf.start + 1, weekOfYear: undefined, yearOfWeek: undefined, daysInWeek: 7,
    daysInMonth: inf.lens[c.month - 1], daysInYear: inf.days, monthsInYear: inf.lens.length,
    inLeapYear: CAL_DEFS[cal].leapYear(c.year, inf)
  };
}

// ---- NonISOResolveFields
function nonISOResolveFields(cal, f, type) {
  var eras = ERA_TABLE[cal] !== undefined;
  var needsYear = type === 'date' || type === 'year-month' || f.monthCode === undefined || f.month !== undefined;
  var needsDay = type === 'date' || type === 'month-day';
  if (needsYear && f.year === undefined) {
    if (!eras) throw TE('year is required');
    if (f.era === undefined || f.eraYear === undefined) throw TE('year, or era and eraYear, are required');
  }
  if (eras) {
    if (f.era !== undefined && f.eraYear === undefined) throw TE('eraYear is required with era');
    if (f.eraYear !== undefined && f.era === undefined) throw TE('era is required with eraYear');
  }
  if (needsDay && f.day === undefined) throw TE('day is required');
  if (f.month === undefined && f.monthCode === undefined) throw TE('month or monthCode is required');
  if (eras && f.eraYear !== undefined) {
    var ce = canonEra(cal, f.era);
    if (ce === undefined) throw RE('invalid era ' + f.era + ' for calendar ' + cal);
    var ay = yearForEra(cal, ce, f.eraYear);
    if (f.year !== undefined && f.year !== ay) throw RE('year and era/eraYear do not agree');
    f.year = ay;
  }
  f.era = undefined; f.eraYear = undefined;
  if (f.monthCode !== undefined) {
    if (!isValidMonthCodeFor(cal, f.monthCode)) throw RE('invalid monthCode ' + f.monthCode + ' for calendar ' + cal);
    if (f.year !== undefined) {
      checkCalYear(f.year);
      var cmc = constrainMonthCode(cal, f.year, f.monthCode, 'constrain');
      var m = monthCodeToOrdinal(cal, f.year, cmc);
      if (f.month !== undefined && f.month !== m) throw RE('month and monthCode do not agree');
      f.month = m;
    }
  }
}
function nonISODateToISO(cal, f, overflow) {
  var y = f.year;
  checkCalYear(y);
  if (f.monthCode !== undefined) constrainMonthCode(cal, y, f.monthCode, overflow);
  var inf = calYear(cal, y), miy = inf.lens.length, month = f.month;
  if (month > miy) { if (overflow === 'reject') throw RE('month out of range'); month = miy; }
  var dim = inf.lens[month - 1], day = f.day;
  if (day > dim) { if (overflow === 'reject') throw RE('day out of range'); day = dim; }
  return calIntegersToISO(cal, y, month, day);
}

// ---- PlainMonthDay reference dates
var CHINESE_REF = {
  M01: [1972, 1970], M01L: [0, 0], M02: [1972, 1972], M02L: [1947, 0], M03: [1972, 1966], M03L: [1966, 1955],
  M04: [1972, 1970], M04L: [1963, 1944], M05: [1972, 1972], M05L: [1971, 1952], M06: [1972, 1971], M06L: [1960, 1941],
  M07: [1972, 1972], M07L: [1968, 1938], M08: [1972, 1971], M08L: [1957, 0], M09: [1972, 1972], M09L: [2014, 0],
  M10: [1972, 1972], M10L: [1984, 0], M11: [1972, 1970], M11L: [2034, 0], M12: [1972, 1972], M12L: [0, 0]
};
// the latest matching date inside [lo, hi] (dir -1) or the earliest (dir 1)
function findMonthDay(cal, mc, day, lo, hi, dir) {
  var y = calFromEd(cal, dir < 0 ? hi : lo).year, yEnd = calFromEd(cal, dir < 0 ? lo : hi).year;
  for (; dir < 0 ? y >= yEnd : y <= yEnd; y += dir) {
    if (!yearContainsMonthCode(cal, y, mc)) continue;
    var m = monthCodeToOrdinal(cal, y, mc), inf = calYear(cal, y);
    if (day > inf.lens[m - 1]) continue;
    var ed = calToEd(cal, y, m, day);
    if (ed >= lo && ed <= hi) return ed;
  }
  return undefined;
}
function maxDaysOfMonthCode(cal, mc) {
  var best = 0, y0 = calFromEd(cal, epochDays(1900, 1, 1)).year, y1 = calFromEd(cal, epochDays(2035, 12, 31)).year;
  for (var y = y0; y <= y1; y++) {
    if (!yearContainsMonthCode(cal, y, mc)) continue;
    var l = calYear(cal, y).lens[monthCodeToOrdinal(cal, y, mc) - 1];
    if (l > best) best = l;
  }
  return best;
}
function nonISOMonthDayToISO(cal, f, overflow) {
  var mc, dim;
  if (f.year !== undefined) {
    checkCalYear(f.year);
    var inf = calYear(cal, f.year), miy = inf.lens.length, month = f.month;
    if (month > miy) { if (overflow === 'reject') throw RE('month out of range'); month = miy; }
    mc = f.monthCode === undefined ? calMonthCode(cal, inf, month) : constrainMonthCode(cal, f.year, f.monthCode, overflow);
    dim = inf.lens[month - 1];
  } else {
    mc = f.monthCode;
    dim = CAL_DEFS[cal].lunisolar === 'chinese' ? 30 : maxDaysOfMonthCode(cal, mc);
  }
  var day = f.day;
  if (day > dim) { if (overflow === 'reject') throw RE('day out of range'); day = dim; }
  var ed;
  if (CAL_DEFS[cal].lunisolar === 'chinese') {
    var row = CHINESE_REF[mc];
    if (row[0] === 0 || (day === 30 && row[1] === 0)) {
      if (overflow === 'reject') throw RE('monthCode ' + mc + ' day ' + day + ' has no reference date');
      mc = 'M' + mc.slice(1, 3);
      row = CHINESE_REF[mc];
    }
    var ry = day === 30 ? row[1] : row[0];
    if (mc === 'M03' && day === 30 && cal === 'dangi') ry = 1968;
    if (mc === 'M11L' && day <= 10) ry = 2033;
    ed = findMonthDay(cal, mc, day, epochDays(ry, 1, 1), epochDays(ry, 12, 31), -1);
  } else {
    ed = findMonthDay(cal, mc, day, epochDays(1900, 1, 1), epochDays(1972, 12, 31), -1);
    if (ed === undefined) ed = findMonthDay(cal, mc, day, epochDays(1973, 1, 1), epochDays(2035, 12, 31), 1);
  }
  if (ed === undefined) throw RE('no reference date for ' + mc + ' day ' + day);
  return isoOfEd(ed);
}

// ---- arithmetic
function calMonthsInYear(cal, y) { checkCalYear(y); return calYear(cal, y).lens.length; }
// BalanceNonISODate for a day of 0 or of the month itself
function balanceYM(cal, y, m) {
  var miy = calMonthsInYear(cal, y);
  while (m <= 0) { y--; miy = calMonthsInYear(cal, y); m += miy; }
  while (m > miy) { m -= miy; y++; miy = calMonthsInYear(cal, y); }
  return { year: y, month: m };
}
function endOfMonthBefore(cal, y, m) {
  // BalanceNonISODate(y, m, 0): the last day of the month before
  var r = balanceYM(cal, y, m - 1);
  return { year: r.year, month: r.month, day: calYear(cal, r.year).lens[r.month - 1] };
}
function compareSurpasses(sign, y, mOrCode, d, t) {
  if (y !== t.year) { if (sign * (y - t.year) > 0) return true; }
  else if (typeof mOrCode === 'string' && mOrCode !== t.monthCode) {
    if (sign > 0 ? mOrCode > t.monthCode : mOrCode < t.monthCode) return true;
  } else if (typeof mOrCode === 'number' && mOrCode !== t.month) {
    if (sign * (mOrCode - t.month) > 0) return true;
  } else if (d !== t.day) { if (sign * (d - t.day) > 0) return true; }
  return false;
}
function nonISOSurpasses(cal, sign, parts, cal2, years, months) {
  var y0 = parts.year + years;
  if (compareSurpasses(sign, y0, parts.monthCode, parts.day, cal2)) return true;
  checkCalYear(y0);
  var m0 = monthCodeToOrdinal(cal, y0, constrainMonthCode(cal, y0, parts.monthCode, 'constrain'));
  var ma = balanceYM(cal, y0, m0 + months);
  return compareSurpasses(sign, ma.year, ma.month, parts.day, cal2);
}
function nonISODateAdd(cal, d, dur, overflow) {
  if (MathAbs(dur.years) > 2 * MAX_CAL_YEAR || MathAbs(dur.months) > 26 * MAX_CAL_YEAR) throw RE('date out of range');
  var parts = nonISOToDate(cal, d);
  var y0 = parts.year + dur.years;
  checkCalYear(y0);
  var m0 = monthCodeToOrdinal(cal, y0, constrainMonthCode(cal, y0, parts.monthCode, overflow));
  var eom = endOfMonthBefore(cal, y0, m0 + dur.months + 1);
  var day = parts.day;
  if (day > eom.day) { if (overflow === 'reject') throw RE('day out of range'); day = eom.day; }
  var ed = calToEd(cal, eom.year, eom.month, day) + 7 * dur.weeks + dur.days;
  if (!(MathAbs(ed) <= 100000001)) throw RE('date out of range');
  return checkDateLimits(isoOfEd(ed));
}
function nonISODateUntil(cal, one, two, largest) {
  var sign = -compareISODate(one, two);
  if (sign === 0) return dateDuration(0, 0, 0, 0);
  var p1 = nonISOToDate(cal, one), p2 = nonISOToDate(cal, two);
  var years = 0, months = 0;
  if (largest === 'year') {
    var cy = p2.year - p1.year;
    if (cy !== 0) cy -= sign;
    if (sign * cy < 0) cy = 0;
    while (!nonISOSurpasses(cal, sign, p1, p2, cy, 0)) { years = cy; cy += sign; }
  }
  if (largest === 'year' || largest === 'month') {
    var cm = sign;
    if (largest === 'month') {
      // near the answer: months in the whole years between, less one year
      var yy = 0, ccy = p2.year - p1.year;
      if (ccy !== 0) ccy -= sign;
      if (sign * ccy < 0) ccy = 0;
      while (!nonISOSurpasses(cal, sign, p1, p2, ccy, 0)) { yy = ccy; ccy += sign; }
      var tot = 0;
      for (var k = 0; k !== yy; k += sign) tot += calMonthsInYear(cal, sign > 0 ? p1.year + k : p1.year + k - 1);
      tot -= 13 * sign;
      if (sign * tot > sign * cm) cm = tot;
    }
    while (!nonISOSurpasses(cal, sign, p1, p2, years, cm)) { months = cm; cm += sign; }
  }
  var y0 = p1.year + years;
  var m0 = monthCodeToOrdinal(cal, y0, constrainMonthCode(cal, y0, p1.monthCode, 'constrain'));
  var eom = endOfMonthBefore(cal, y0, m0 + months + 1);
  var day = p1.day > eom.day ? eom.day : p1.day;
  var from = calToEd(cal, eom.year, eom.month, day);
  var days = epochDays(two.year, two.month, two.day) - from, weeks = 0;
  if (largest === 'week') { weeks = MathTrunc(days / 7); days = days - weeks * 7; }
  return dateDuration(years, months, weeks + 0, days + 0);
}

// ---- hooks
function nonISOFieldKeysToIgnore(cal, keys) {
  var out = [], eras = ERA_TABLE[cal] !== undefined, mid = cal === 'japanese';
  for (var i = 0; i < keys.length; i++) {
    var k = keys[i];
    out.push(k);
    if (k === 'month') out.push('monthCode');
    else if (k === 'monthCode') out.push('month');
    if ((k === 'era' || k === 'eraYear' || k === 'year') && eras) out.push('era', 'eraYear', 'year');
    if ((k === 'day' || k === 'month' || k === 'monthCode') && mid) out.push('era', 'eraYear');
  }
  return out;
}
CAL_HOOKS.usesEras = function (cal) { return ERA_TABLE[cal] !== undefined; };
CAL_HOOKS.isoToDate = nonISOToDate;
CAL_HOOKS.dateFromFields = function (cal, f, overflow) {
  nonISOResolveFields(cal, f, 'date');
  return checkDateLimits(nonISODateToISO(cal, f, overflow));
};
CAL_HOOKS.yearMonthFromFields = function (cal, f, overflow) {
  nonISOResolveFields(cal, f, 'year-month');
  f.day = 1;
  var d = nonISODateToISO(cal, f, overflow);
  if (!isoYearMonthWithinLimits(d.year, d.month)) throw RE('year-month out of range');
  return d;
};
CAL_HOOKS.monthDayFromFields = function (cal, f, overflow) {
  nonISOResolveFields(cal, f, 'month-day');
  return nonISOMonthDayToISO(cal, f, overflow);
};
CAL_HOOKS.fieldKeysToIgnore = nonISOFieldKeysToIgnore;
CAL_HOOKS.dateAdd = nonISODateAdd;
CAL_HOOKS.dateUntil = nonISODateUntil;
CALENDARS.push('buddhist', 'chinese', 'coptic', 'dangi', 'ethioaa', 'ethiopic', 'gregory', 'hebrew', 'indian',
  'islamic-civil', 'islamic-tbla', 'islamic-umalqura', 'japanese', 'persian', 'roc');

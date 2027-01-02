// SPDX-License-Identifier: AGPL-3.0-or-later
// Writes cer/src/intl/1-datedata.js: Intl.DateTimeFormat's tables for the
// locales that have number data (1-numdata.js), from the CLDR JSON packages
// cldr-dates-full and cldr-cal-*-full, and cldr-core's dayPeriods and
// timeData.
//
//   node cer/tools/gen-intl-dates.cjs <dir with the cldr-*-full-NN packages unpacked> <cldr-core package dir>
"use strict";
const fs = require("fs");
const path = require("path");
const [root, core] = process.argv.slice(2);
if (!root || !core) throw new Error("usage: gen-intl-dates.cjs <cldr-dates dir> <cldr-core package dir>");
const numSrc = fs.readFileSync(path.join(__dirname, "..", "src", "intl", "1-numdata.js"), "utf8");
const LOCALES = [...numSrc.matchAll(/^  '([A-Za-z0-9-]+)':/gm)].map((m) => m[1]);
const pkg = (name) => {
  const d = fs.readdirSync(root).find((f) => f.startsWith(name + "-") && !f.endsWith(".tgz"));
  return path.join(root, d, "package", "main");
};
const DATES = pkg("cldr-dates-full");
// the locales with each calendar's own skeleton patterns; the rest use
// their Gregorian ones with the calendar's names
const CAL_FULL = ["en", "ja", "zh", "zh-TW", "ko", "ar", "he", "fa", "th", "hi"];
// calendars that share another's names and patterns
const CAL_SAME = { ethioaa: "ethiopic", "islamic-civil": "islamic", "islamic-tbla": "islamic", "islamic-umalqura": "islamic", "islamic-rgsa": "islamic" };
const CALS = { buddhist: "buddhist", chinese: "chinese", coptic: "coptic", dangi: "dangi", ethiopic: "ethiopic", ethioaa: "ethiopic-amete-alem",
  hebrew: "hebrew", indian: "indian", islamic: "islamic", "islamic-civil": "islamic-civil", "islamic-tbla": "islamic-tbla",
  "islamic-umalqura": "islamic-umalqura", "islamic-rgsa": "islamic-rgsa", japanese: "japanese", persian: "persian", roc: "roc" };
const calPkg = { ethioaa: "ethiopic", "islamic-civil": "islamic", "islamic-tbla": "islamic", "islamic-umalqura": "islamic", "islamic-rgsa": "islamic" };
const dayPeriodRules = JSON.parse(fs.readFileSync(path.join(core, "supplemental/dayPeriods.json"))).supplemental.dayPeriodRuleSet;

function cldrDir(tag) {
  // CLDR spells Chinese (Taiwan / Hong Kong) with their scripts
  return { "zh-TW": "zh-Hant", "zh-HK": "zh-Hant-HK", "pt-BR": "pt" }[tag] || tag;
}
function readCal(dir, tag, cal) {
  const file = cal === "gregorian" ? path.join(DATES, dir, "ca-gregorian.json") : path.join(pkg("cldr-cal-" + (calPkg[cal] || cal) + "-full"), dir, "ca-" + CALS[cal] + ".json");
  if (!fs.existsSync(file)) return null;
  const j = JSON.parse(fs.readFileSync(file, "utf8"));
  const m = j.main[Object.keys(j.main)[0]];
  return m.dates.calendars[CALS[cal] || cal];
}
const arr = (o, n, base) => { if (!o) return null; const a = []; for (let i = 0; i < n; i++) a.push(o[String(i + base)]); return a; };
const DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
function names(block, n, base, keys) {
  // [format abbr, wide, narrow, stand-alone abbr, wide, narrow]; a stand-alone
  // list equal to its format list is left out (null)
  const f = block.format, s = block["stand-alone"];
  const get = (o, w) => keys ? keys.map((k) => o[w][k]) : arr(o[w], n, base);
  const out = [get(f, "abbreviated"), get(f, "wide"), get(f, "narrow")];
  for (const w of ["abbreviated", "wide", "narrow"]) {
    const v = s && s[w] ? get(s, w) : null;
    const same = v && JSON.stringify(v) === JSON.stringify(out[["abbreviated", "wide", "narrow"].indexOf(w)]);
    out.push(same ? null : v);
  }
  return out;
}
// a pattern with a numbering override ({ _value, _numbers }) as its pattern
const pv = (v) => (v && typeof v === "object" && v._value !== undefined ? v._value : v);
function patterns(c) {
  const af = {};
  for (const [k, v] of Object.entries(c.dateTimeFormats.availableFormats)) {
    if (k.includes("-alt-") || k.includes("-count-")) continue;
    af[k] = pv(v);
  }
  const itv = {};
  for (const [k, v] of Object.entries(c.dateTimeFormats.intervalFormats || {})) {
    if (k.includes("-alt-")) continue;
    itv[k] = v;
  }
  const at = c["dateTimeFormats-atTime"] && c["dateTimeFormats-atTime"].standard;
  return {
    df: ["full", "long", "medium", "short"].map((k) => pv(c.dateFormats[k])),
    tf: ["full", "long", "medium", "short"].map((k) => pv(c.timeFormats[k])),
    dt: ["full", "long", "medium", "short"].map((k) => pv(c.dateTimeFormats[k])),
    at: at ? ["full", "long", "medium", "short"].map((k) => pv(at[k])) : null,
    af, itv,
  };
}
function eraList(e) {
  const keys = Object.keys(e.eraAbbr).sort((a, b) => a - b);
  return { keys, abbr: keys.map((k) => e.eraAbbr[k]), wide: keys.map((k) => (e.eraNames || e.eraAbbr)[k]), narrow: keys.map((k) => (e.eraNarrow || e.eraAbbr)[k]) };
}
function dayPeriods(c) {
  const f = c.dayPeriods.format;
  const pick = (o) => { const r = {}; for (const [k, v] of Object.entries(o)) if (!k.includes("-alt-")) r[k] = v; return r; };
  return [pick(f.abbreviated), pick(f.wide), pick(f.narrow)];
}
const out = {}, calOut = {};
for (const tag of LOCALES) {
  const dir = cldrDir(tag);
  const g = readCal(dir, tag, "gregorian");
  if (!g) { console.error("no dates for", tag); continue; }
  const tzj = JSON.parse(fs.readFileSync(path.join(DATES, dir, "timeZoneNames.json"), "utf8"));
  const tzn = tzj.main[Object.keys(tzj.main)[0]].dates.timeZoneNames;
  const lang = tag.split("-")[0];
  const rules = dayPeriodRules[tag.replace("-", "_")] || dayPeriodRules[lang] || dayPeriodRules.en;
  const rec = {
    M: names(g.months, 12, 1), D: names(g.days, 7, 0, DAYS), P: dayPeriods(g), E: eraList(g.eras),
    rules, tz: [tzn.gmtFormat, tzn.gmtZeroFormat, tzn.hourFormat],
    ...patterns(g),
  };
  out[tag] = JSON.stringify(rec);
  for (const cal of Object.keys(CALS)) {
    if (CAL_SAME[cal] && cal !== "ethioaa") continue;
    const c = readCal(dir, tag, cal);
    if (!c) continue;
    const r = {};
    const M = names(c.months, 13, 1);
    // months 1..13 (Hebrew and Ethiopic have 13; the rest end at 12)
    for (const l of M) if (l) while (l.length && l[l.length - 1] === undefined) l.pop();
    if (JSON.stringify(M) !== JSON.stringify(rec.M)) r.M = M;
    if (c.eras) r.E = eraList(c.eras);
    const p = patterns(c);
    for (const k of ["df", "dt", "at"]) if (JSON.stringify(p[k]) !== JSON.stringify(rec[k])) r[k] = p[k];
    if (CAL_FULL.includes(tag)) {
      const af = {};
      for (const [k, v] of Object.entries(p.af)) if (rec.af[k] !== v) af[k] = v;
      r.af = af;
      const itv = {};
      for (const [k, v] of Object.entries(p.itv)) if (JSON.stringify(rec.itv[k]) !== JSON.stringify(v)) itv[k] = v;
      if (Object.keys(itv).length) r.itv = itv;
    }
    if (cal === "ethioaa") { if (r.E) calOut.ethiopic[tag] = JSON.stringify(Object.assign(JSON.parse(calOut.ethiopic[tag]), { Eaa: r.E })); continue; }
    if (c.monthPatterns) r.mp = c.monthPatterns.format && c.monthPatterns.format.wide ? [c.monthPatterns.format.abbreviated.leap, c.monthPatterns.format.wide.leap, c.monthPatterns.format.narrow.leap] : null;
    if (c.cyclicNameSets && c.cyclicNameSets.years && CAL_FULL.includes(tag)) {
      const y = c.cyclicNameSets.years.format;
      r.cy = [arr(y.abbreviated, 60, 1), arr(y.wide, 60, 1), arr(y.narrow, 60, 1)];
    }
    (calOut[cal] = calOut[cal] || {})[tag] = JSON.stringify(r);
  }
}
// as browsers do, a plain space where CLDR puts U+202F (3:04 PM)
const nnbsp = (o) => JSON.parse(JSON.stringify(o).replace(/\u202f/g, " "));
for (const t of Object.keys(out)) out[t] = JSON.stringify(nnbsp(JSON.parse(out[t])));
for (const c of Object.keys(calOut)) for (const t of Object.keys(calOut[c])) calOut[c][t] = JSON.stringify(nnbsp(JSON.parse(calOut[c][t])));
let js = "// GENERATED by cer/tools/gen-intl-dates.cjs from CLDR's cldr-dates-full and cldr-cal-*-full JSON\n";
js += "var DATE_LOCALES = {\n" + Object.keys(out).map((t) => "  '" + t + "': " + JSON.stringify(out[t])).join(",\n") + "\n};\n";
js += "var CAL_SAME = " + JSON.stringify(CAL_SAME) + ";\n";
js += "var DATE_CALS = {\n" + Object.keys(calOut).map((c) => "  '" + c + "': {\n" + Object.keys(calOut[c]).map((t) => "    '" + t + "': " + JSON.stringify(calOut[c][t])).join(",\n") + "\n  }").join(",\n") + "\n};\n";
fs.writeFileSync(path.join(__dirname, "..", "src", "intl", "1-datedata.js"), js);
console.log("1-datedata.js", js.length, "bytes,", Object.keys(out).length, "locales");

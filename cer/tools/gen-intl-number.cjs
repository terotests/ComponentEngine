#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-or-later
// Writes cer/src/intl/1-numdata.js: what Intl.NumberFormat needs per locale
// (symbols, grouping, sign/currency/percent patterns, currency symbols and
// names, unit patterns, compact patterns, range separator), read off the
// ICU of the Node that runs this (a full-ICU build) through formatToParts,
// plus the digits of CLDR's numeric numbering systems from cldr-core.
//
//   node cer/tools/gen-intl-number.cjs <folder with cldr-core's package/>
"use strict";
const fs = require("fs");
const path = require("path");
const root = path.join(process.argv[2] || ".", "package");

if (new Intl.NumberFormat("fi").resolvedOptions().locale !== "fi") throw new Error("this Node has no full ICU");

// the locales of LocaleData (gen-intl.cjs), in canonical case, and a few
// regional ones whose numbers differ from their language's
const BASE = ["en", "en-GB", "de", "fr", "es", "it", "nl", "pt", "pt-BR", "sv", "da", "nb", "fi", "is", "et", "cs", "sk", "pl", "hu", "tr", "ru", "uk", "el", "ro",
  "bg", "hr", "sl", "lt", "lv", "ja", "ko", "zh", "zh-TW", "he", "hi", "th", "vi", "id", "ca"];
const EXTRA = ["en-IN", "en-AU", "en-CA", "pt-PT", "de-AT", "de-CH", "fr-CA", "fr-CH", "es-MX", "es-419", "zh-HK", "ar", "nn", "sr", "ms", "fa", "bn", "ur", "sw"];
const LOCALES = BASE.concat(EXTRA);

const UNITS = ["acre", "bit", "byte", "celsius", "centimeter", "day", "degree", "fahrenheit", "fluid-ounce", "foot", "gallon", "gigabit", "gigabyte", "gram",
  "hectare", "hour", "inch", "kilobit", "kilobyte", "kilogram", "kilometer", "liter", "megabit", "megabyte", "meter", "microsecond", "mile",
  "mile-scandinavian", "milliliter", "millimeter", "millisecond", "minute", "month", "nanosecond", "ounce", "percent", "petabyte", "pound",
  "second", "stone", "terabit", "terabyte", "week", "yard", "year"];
const CURRENCIES = Intl.supportedValuesOf("currency");
const NAMED = ["USD", "EUR", "JPY", "GBP", "CNY", "KRW", "INR", "CHF", "CAD", "AUD", "SEK", "NOK", "DKK", "ISK", "PLN", "CZK", "HUF", "RUB", "UAH", "TRY",
  "BRL", "MXN", "TWD", "HKD", "ILS", "THB", "VND", "IDR", "KWD", "BHD", "JOD", "OMR", "TND", "CLP", "PYG", "XAF", "XOF", "ZAR", "SGD", "NZD", "EGP", "SAR", "AED", "RON", "BGN"];

const NUMERIC = new Set(["integer", "group", "decimal", "fraction"]);
// parts around the number: prefix and suffix, each a list of [type, value]
function around(parts) {
  let i = 0;
  while (i < parts.length && !NUMERIC.has(parts[i].type) && parts[i].type !== "nan" && parts[i].type !== "infinity") i++;
  let j = i;
  while (j < parts.length && NUMERIC.has(parts[j].type)) j++;
  return enc(parts.slice(0, i)).concat(["#"], enc(parts.slice(j))).join("|");
}
// a part as one string: a letter for its type, then its value
const CODE = { literal: "l", minusSign: "m", plusSign: "p", percentSign: "%", currency: "c", unit: "u", compact: "k", approximatelySign: "a",
  exponentSeparator: "E", exponentMinusSign: "M", exponentInteger: "I" };
function enc(ps) {
  return ps.map((p) => {
    if (!CODE[p.type]) throw new Error("part type " + p.type);
    if (p.value.includes("|")) throw new Error("a | in " + p.value);
    return CODE[p.type] + p.value;
  });
}
// per plural category, or one string when all categories agree
function cats(o) {
  const v = Object.values(o);
  return v.every((x) => x === v[0]) ? v[0] : o;
}
function pluralSamples(loc) {
  const pr = new Intl.PluralRules(loc), out = {};
  for (let n = 1; n < 200; n++) { const c = pr.select(n); if (!(c in out)) out[c] = n; }
  if (!("other" in out)) out.other = 1.5;
  return out;
}

function localeData(loc) {
  const nf = (o) => new Intl.NumberFormat(loc, Object.assign({ numberingSystem: "latn" }, o));
  const d = {};
  d.nu = new Intl.NumberFormat(loc).resolvedOptions().numberingSystem;
  const p = nf({ useGrouping: "always", minimumFractionDigits: 1 }).formatToParts(-1234567.5);
  const get = (ps, t) => { const x = ps.find((q) => q.type === t); return x ? x.value : ""; };
  const ints = p.filter((q) => q.type === "integer").map((q) => q.value.length);
  d.sym = {
    dec: get(p, "decimal"), grp: get(p, "group"), minus: get(p, "minusSign"),
    plus: get(nf({ signDisplay: "always" }).formatToParts(1), "plusSign"),
    pct: get(nf({ style: "percent" }).formatToParts(1), "percentSign"),
    exp: get(nf({ notation: "scientific" }).formatToParts(12345), "exponentSeparator"),
    nan: nf({}).format(NaN), inf: get(nf({}).formatToParts(Infinity), "infinity"),
    approx: get(nf({}).formatRangeToParts(3, 3), "approximatelySign"),
    range: nf({}).formatRange(3, 5).replace(/^3/, "").replace(/5$/, "")
  };
  // grouping: primary and secondary sizes, minimum grouping digits
  d.grp = [ints[ints.length - 1], ints.length > 2 ? ints[ints.length - 2] : ints[ints.length - 1], nf({}).format(1000).length === 4 && nf({}).format(10000).length > 5 ? 2 : 1];
  d.dec = around(nf({}).formatToParts(-1));
  d.pct = around(nf({ style: "percent" }).formatToParts(-0.01));
  // currency patterns, with a symbol that is a sign (€) and one that is letters (the code)
  d.cur = {};
  for (const sign of ["standard", "accounting"]) for (const kind of ["sym", "code"]) {
    const o = { style: "currency", currency: "EUR", currencySign: sign, currencyDisplay: kind === "sym" ? "symbol" : "code" };
    d.cur[sign + "-" + kind] = [around(nf(o).formatToParts(-1)), around(nf(o).formatToParts(1))];
  }
  d.curName = around(nf({ style: "currency", currency: "EUR", currencyDisplay: "name" }).formatToParts(-1));
  // symbols that are not the code, narrow ones that are not the symbol
  d.symbols = {};
  d.narrow = {};
  for (const c of CURRENCIES) {
    const s = get(nf({ style: "currency", currency: c }).formatToParts(1), "currency");
    const n = get(nf({ style: "currency", currency: c, currencyDisplay: "narrowSymbol" }).formatToParts(1), "currency");
    if (s !== c) d.symbols[c] = s;
    if (n !== s) d.narrow[c] = n;
  }
  const samples = pluralSamples(loc);
  d.names = {};
  for (const c of NAMED) {
    const e = {};
    for (const cat in samples) {
      // the plural category of the formatted number: n with two fraction digits is "other" in English
      const fmt = nf({ style: "currency", currency: c, currencyDisplay: "name" });
      e[cat] = get(fmt.formatToParts(samples[cat]), "currency");
    }
    d.names[c] = e;
  }
  d.samples = samples;
  // units: the pattern around the number, per display and plural category
  d.units = {};
  for (const u of UNITS) {
    const e = {};
    for (const disp of ["short", "narrow", "long"]) {
      const f = nf({ style: "unit", unit: u, unitDisplay: disp });
      const c = {};
      for (const cat in samples) c[cat] = around(f.formatToParts(samples[cat]));
      e[disp] = cats(c);
    }
    d.units[u] = e;
  }
  // X-per-Y: the pattern around "X" when ICU composes it, and the compounds it names itself
  d.per = {};
  d.compound = {};
  for (const y of UNITS) {
    const e = {};
    for (const disp of ["short", "narrow", "long"]) {
      const num = new Intl.NumberFormat(loc, { style: "unit", unit: "gram", unitDisplay: disp }).format(1);
      const whole = new Intl.NumberFormat(loc, { style: "unit", unit: "gram-per-" + y, unitDisplay: disp }).format(1);
      const at = whole.indexOf(num);
      e[disp] = at < 0 ? null : [whole.slice(0, at), whole.slice(at + num.length)];
    }
    d.per[y] = e;
  }
  for (const x of UNITS) for (const y of UNITS) {
    if (x === y) continue;
    const u = x + "-per-" + y, e = {};
    let special = false;
    for (const disp of ["short", "narrow", "long"]) {
      const f = nf({ style: "unit", unit: u, unitDisplay: disp });
      const c = {};
      for (const cat in samples) {
        const got = f.format(samples[cat]);
        const xs = nf({ style: "unit", unit: x, unitDisplay: disp }).format(samples[cat]);
        const per = d.per[y][disp];
        if (!per || per[0] + xs + per[1] !== got) special = true;
        c[cat] = around(f.formatToParts(samples[cat]));
      }
      e[disp] = cats(c);
    }
    if (special) d.compound[u] = e;
  }
  // compact: for 10^k, the exponent the pattern divides by and the affixes per plural category
  d.compact = {};
  for (const disp of ["short", "long"]) {
    const rows = [];
    for (let k = 0; k <= 14; k++) {
      const row = { e: 0, f: {} };
      for (const cat in samples) {
        const n = samples[cat];
        if (n !== Math.floor(n) || n >= 10) continue;
        const ps = nf({ notation: "compact", compactDisplay: disp, maximumSignificantDigits: 1 }).formatToParts(n * Math.pow(10, k));
        const int = ps.filter((q) => q.type === "integer").map((q) => q.value).join("");
        if (!ps.some((q) => q.type === "compact")) continue;
        row.e = k - Math.round(Math.log10(Number(int) / n));
        row.f[cat] = around(ps);
      }
      rows.push(Object.keys(row.f).length ? [row.e, cats(row.f)] : 0);
    }
    d.compact[disp] = rows;
  }
  return d;
}

// numbering systems with digits (cldr-core supplemental)
const ns = JSON.parse(fs.readFileSync(path.join(root, "supplemental", "numberingSystems.json"), "utf8")).supplemental.numberingSystems;
const digits = {};
const fr = JSON.parse(fs.readFileSync(path.join(root, "supplemental", "currencyData.json"), "utf8")).supplemental.currencyData.fractions;
const curDigits = {};
for (const [k, v] of Object.entries(fr)) if (k !== "DEFAULT" && v._digits !== "2") curDigits[k] = Number(v._digits);
for (const [k, v] of Object.entries(ns)) if (v._type === "numeric") digits[k] = v._digits;

const quote = (x) => "'" + x.replace(/\\/g, "\\\\").replace(/'/g, "\\'").replace(/\n/g, "\\n") + "'";
const seen = new Map();
const body = LOCALES.map((l) => {
  const j = JSON.stringify(localeData(l));
  // a regional locale with its language's numbers names that one
  if (seen.has(j)) return "  '" + l + "': '=" + seen.get(j) + "'";
  seen.set(j, l);
  return "  '" + l + "': " + quote(j);
}).join(",\n");
let js = "// GENERATED by cer/tools/gen-intl-number.cjs from the ICU " + process.versions.icu + " (CLDR " + process.versions.cldr + ") of Node " + process.version + "\n" +
  "// and cldr-core: NumberFormat's data per locale, one JSON string each, parsed on first use.\n" +
  "var NUM_DIGITS = " + JSON.stringify(digits) + ";\n" +
  "var CURRENCY_DIGITS = " + JSON.stringify(curDigits) + ";\n" +
  "var NUM_LOCALES = {\n" + body + "\n};\n";
if (js.includes('"###')) throw new Error('the data holds "###');
fs.writeFileSync(path.join(__dirname, "..", "src", "intl", "1-numdata.js"), js);
console.log("1-numdata.js", js.length, "bytes,", LOCALES.length, "locales");

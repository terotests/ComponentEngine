#!/usr/bin/env node
// SPDX-License-Identifier: AGPL-3.0-or-later
// Writes cer/src/intl/1-data.js, the CLDR data behind locale identifiers
// (UTS #35 Annex C canonicalization and Likely Subtags) from the npm
// packages cldr-core and cldr-bcp47, unpacked in one folder:
//
//   npm pack cldr-core cldr-bcp47 && for f in cldr-*.tgz; do tar xzf $f; done
//   node cer/tools/gen-intl-locale.cjs <folder with package/> [<cldr-numbers-full folder>]
//
// Collations come from the ICU of the Node that runs this.
"use strict";
const fs = require("fs");
const path = require("path");
const root = path.join(process.argv[2] || ".", "package");
const read = (f) => JSON.parse(fs.readFileSync(path.join(root, f), "utf8"));
const version = read("package.json").version;
const alias = read("supplemental/aliases.json").supplemental.metadata.alias;

// ---- alias rules as multimaps, in the order Annex C's preprocessing gives
function parseId(s) {
  const p = s.replace(/_/g, "-").split("-");
  const r = { L: [], S: [], R: [], V: [] };
  let i = 0;
  if (!/^([a-z]{2,3}|[a-z]{5,8})$/i.test(p[0])) return null;
  if (p[0].toLowerCase() !== "und") r.L.push(p[0].toLowerCase());
  i = 1;
  if (i < p.length && /^[a-z]{4}$/i.test(p[i])) { r.S.push(p[i][0].toUpperCase() + p[i].slice(1).toLowerCase()); i++; }
  if (i < p.length && /^([a-z]{2}|\d{3})$/i.test(p[i])) { r.R.push(p[i].toUpperCase()); i++; }
  for (; i < p.length; i++) {
    if (!/^([a-z0-9]{5,8}|\d[a-z0-9]{3})$/i.test(p[i])) return null;
    r.V.push(p[i].toLowerCase());
  }
  r.V.sort();
  return r;
}
const rules = [];
function add(type, repl, field) {
  const t = parseId(field ? "und-" + type : type);
  if (!t) return;
  const reps = repl.split(" ").map((x) => parseId(field ? "und-" + x : x));
  if (reps.some((x) => !x)) return;
  rules.push({ t, reps });
}
for (const [k, v] of Object.entries(alias.languageAlias)) add(k, v._replacement, false);
for (const [k, v] of Object.entries(alias.scriptAlias)) add(k, v._replacement, true);
for (const [k, v] of Object.entries(alias.territoryAlias)) add(k, v._replacement, true);
for (const [k, v] of Object.entries(alias.variantAlias)) add(k, v._replacement, true);
const F = ["L", "S", "R", "V"];
const count = (r) => F.reduce((a, f) => a + r.t[f].length, 0);
rules.sort((a, b) => {
  const c = count(b) - count(a);
  if (c) return c;
  for (const f of F) {
    const x = a.t[f].length > 0, y = b.t[f].length > 0;
    if (x !== y) return x ? -1 : 1;
  }
  for (const f of F) {
    const x = a.t[f], y = b.t[f];
    for (let i = 0; i < Math.max(x.length, y.length); i++) {
      if (x[i] === y[i]) continue;
      if (x[i] === undefined) return -1;
      if (y[i] === undefined) return 1;
      return x[i] < y[i] ? -1 : 1;
    }
  }
  return 0;
});
const idStr = (r) => [r.L[0] || "und", ...r.S, ...r.R, ...r.V].join("-");
const ruleStr = rules.map((r) => idStr(r.t) + ">" + r.reps.map(idStr).join(" ")).join(";");

// ---- likely subtags, the "to" values through a table of their script-region endings
const likely = read("supplemental/likelySubtags.json").supplemental.likelySubtags;
const ends = new Map();
const lk = [];
for (const [from, to] of Object.entries(likely)) {
  const p = to.split("-");
  const end = p.slice(1).join("-");
  if (!ends.has(end)) ends.set(end, ends.size);
  const lang = p[0];
  const f = from.replace(/_/g, "-");
  // the common case: the language of "to" is the language of "from"
  const sameLang = f.split("-")[0] === lang;
  lk.push(f + (sameLang ? ">" : ">" + lang + ":") + ends.get(end).toString(36));
}
const endStr = [...ends.keys()].join(",");

// ---- -u- and -t- keyword values: alias -> canonical name, deprecated -> preferred
const uAlias = {}, tAlias = {};
for (const f of fs.readdirSync(path.join(root, "bcp47"))) {
  const k = read("bcp47/" + f).keyword;
  for (const ext of Object.keys(k)) {
    for (const key of Object.keys(k[ext])) {
      const e = k[ext][key];
      for (const v of Object.keys(e)) {
        if (v.startsWith("_")) continue;
        const x = e[v];
        const out = ext === "u" ? uAlias : tAlias;
        const put = (from, to) => {
          if (!/^[a-z0-9]{3,8}(-[a-z0-9]{3,8})*$/.test(from) || from === to) return;
          (out[key] = out[key] || {})[from] = to;
        };
        if (x._alias && !x._deprecated) for (const a of x._alias.split(" ")) put(a.toLowerCase(), v);
        if (x._deprecated && x._preferred) put(v, x._preferred);
      }
    }
  }
}
const kv = (o) => Object.keys(o).sort().map((key) => key + ":" + Object.entries(o[key]).map(([a, b]) => a + ">" + b).join(",")).join(";");

// ---- subdivision aliases (values of -u-rg and -u-sd)
const sub = Object.entries(alias.subdivisionAlias).map(([k, v]) => k + ">" + v._replacement.split(" ")[0]).join(";");

// ---- Intl.Locale info: calendars, hour cycles, week data by region
const sup = (f, k) => read("supplemental/" + f).supplemental[k];
const calName = { gregorian: "gregory", "ethiopic-amete-alem": "ethioaa" };
const calPref = Object.entries(sup("calendarPreferenceData.json", "calendarPreferenceData"))
  .map(([r, l]) => r + ":" + l.map((c) => calName[c] || c).join(",")).join(";");
const HC = { h: "h12", H: "h23", K: "h11", k: "h24" };
const timeData = Object.entries(sup("timeData.json", "timeData"))
  .map(([r, v]) => r.replace("_", "-") + ":" + v._preferred.replace(/[^hHKk]/g, "")).join(";");
const week = sup("weekData.json", "weekData");
const DAY = { mon: 1, tue: 2, wed: 3, thu: 4, fri: 5, sat: 6, sun: 7 };
const weekStr = ["firstDay", "weekendStart", "weekendEnd", "minDays"].map((k) =>
  Object.entries(week[k]).filter(([r]) => !r.includes("-")).map(([r, v]) => r + ":" + (DAY[v] || v)).join(",")).join(";");
const scripts = read("scriptMetadata.json").scriptMetadata;
const rtl = Object.keys(scripts).filter((k) => scripts[k].rtl === "YES").join(",");
const ltr = Object.keys(scripts).filter((k) => scripts[k].rtl === "NO").join(",");
// time zones by region: the bcp47 ids start with the ISO region code
const tzk = read("bcp47/timezone.json").keyword.u.tz;
const tzr = {};
for (const [id, v] of Object.entries(tzk)) {
  if (id.startsWith("_") || v._deprecated || !v._alias || id.length < 5 || /^(utc|gmt|unk)/.test(id)) continue;
  const name = v._iana || v._alias.split(" ")[0];
  if (name.startsWith("Etc/")) continue;
  (tzr[id.slice(0, 2).toUpperCase()] = tzr[id.slice(0, 2).toUpperCase()] || []).push(name);
}
const tzStr = Object.keys(tzr).sort().map((r) => r + ":" + tzr[r].sort().join(",")).join(";");
// numbering systems: locales whose default is not latn or that have a native one
const numRoot = path.join(process.argv[3] || path.join(process.argv[2] || ".", "..", "cldr-num"), "package", "main");
const nums = [];
if (fs.existsSync(numRoot)) for (const l of fs.readdirSync(numRoot).sort()) {
  const n = JSON.parse(fs.readFileSync(path.join(numRoot, l, "numbers.json"), "utf8")).main[l].numbers;
  const list = [n.defaultNumberingSystem];
  const nat = n.otherNumberingSystems && n.otherNumberingSystems.native;
  if (nat && list.indexOf(nat) < 0) list.push(nat);
  if (list.join() !== "latn") nums.push(l + ":" + list.join(","));
}
// collations per language: ICU's, through the Node that runs this
const colls = [];
for (const l of ["af","ar","as","az","be","bn","bs","ca","cs","cy","da","de","dsb","ee","el","en","eo","es","et","fa","fi","fil","fo","fr","gl","gu","ha","haw","he","hi","hr","hsb","hu","hy","ig","is","ja","ka","kk","kl","km","kn","ko","kok","ku","ky","lkt","ln","lo","lt","lv","mk","ml","mn","mr","mt","my","nb","ne","nl","nn","no","om","or","pa","pl","ps","ro","ru","se","si","sk","sl","smn","sq","sr","sv","ta","te","th","tk","to","tr","ug","uk","ur","uz","vi","wo","yi","yo","zh"]) {
  const c = new Intl.Locale(l).collations;
  if (c && c.join() !== "emoji,eor") colls.push(l + ":" + c.join(","));
}

const out = `// GENERATED by cer/tools/gen-intl-locale.cjs from CLDR ${version} (cldr-core,
// cldr-bcp47): the alias rules of UTS #35 Annex C in their processing order,
// Likely Subtags, and the aliases of -u- and -t- keyword values.
var CLDR_VERSION = '${version}';
var ALIAS_RULES = '${ruleStr}';
var LIKELY_ENDS = '${endStr}';
var LIKELY = '${lk.join(";")}';
var U_VALUE_ALIAS = '${kv(uAlias)}';
var T_VALUE_ALIAS = '${kv(tAlias)}';
var SUBDIVISION_ALIAS = '${sub}';
var CAL_PREF = '${calPref}';
var TIME_DATA = '${timeData}';
var WEEK_DATA = '${weekStr}';
var RTL_SCRIPTS = '${rtl}';
var LTR_SCRIPTS = '${ltr}';
var TZ_BY_REGION = '${tzStr}';
var NUMBERING = '${nums.join(";")}';
var COLLATIONS = '${colls.join(";")}';
`;
fs.writeFileSync(path.join(__dirname, "..", "src", "intl", "1-data.js"), out);
console.log("1-data.js", out.length, "bytes;", rules.length, "alias rules,", lk.length, "likely subtags");

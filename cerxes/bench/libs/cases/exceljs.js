import ExcelJS from "exceljs";
// text with characters outside the BMP (surrogate pairs in UTF-16): emoji,
// math letters, CJK extension B; ExcelJS escapes XML with regular expressions
const texts = ["plain", "emoji 😀👍🏽", "math 𝒳𝒴𝒵", "cjk 𠀀𠀁", "mixed ä€😀<&>\"'", "flag 🇫🇮 zwj 👩‍💻"];
function fnv(b) { let h = 0x811c9dc5; for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i], 0x01000193); return (h >>> 0).toString(16) + ":" + b.length; }
function make(rows) {
  const wb = new ExcelJS.Workbook();
  wb.creator = "bench"; wb.created = wb.modified = new Date(Date.UTC(2020, 0, 1));
  const ws = wb.addWorksheet("Data 😀");
  ws.columns = [{ header: "Id", key: "id", width: 8 }, { header: "Text", key: "t", width: 30 }, { header: "Value", key: "v", width: 12 }];
  for (let i = 0; i < rows; i++) ws.addRow({ id: i, t: texts[i % texts.length] + " " + i, v: (i * 7919) % 1000 / 7 });
  ws.getCell("E1").value = { formula: "SUM(C2:C" + (rows + 1) + ")" };
  ws.getCell("E2").value = { richText: [{ text: "bold 😀", font: { bold: true } }, { text: " 𝒳" }] };
  ws.getCell("B2").note = "note 👍";
  return wb;
}
async function roundTrip(rows) {
  const buf = await make(rows).xlsx.writeBuffer();
  const wb = new ExcelJS.Workbook();
  await wb.xlsx.load(buf);
  const ws = wb.worksheets[0];
  const got = [];
  ws.eachRow((r) => got.push(r.getCell(2).value));
  return [ws.name, got.length, got.slice(0, 8), ws.getCell("E2").value.richText.map((x) => x.text), ws.getCell("B2").note && (ws.getCell("B2").note.texts ? ws.getCell("B2").note.texts.map((x) => x.text).join("") : ws.getCell("B2").note)];
}
async function csvRoundTrip() {
  const wb = make(12);
  const buf = await wb.csv.writeBuffer();
  const s = new TextDecoder().decode(buf);
  return s.split("\n").slice(0, 8);
}
export default {
  check: {
    roundTrip: () => roundTrip(30),
    csv: () => csvRoundTrip(),
    sheetXmlUnits: async () => { const buf = await make(6).xlsx.writeBuffer(); return buf.byteLength > 0; },
  },
  bench: {
    write200: async () => (await make(200).xlsx.writeBuffer()).byteLength,
    roundTrip200: async () => (await roundTrip(200))[1],
  },
};

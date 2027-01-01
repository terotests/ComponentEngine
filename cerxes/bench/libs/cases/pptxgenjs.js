import PptxGenJS from "pptxgenjs";
import JSZip from "jszip";
// slides with text outside the BMP (surrogate pairs): emoji, math letters
const texts = ["Title 😀", "math 𝒳𝒴𝒵 and cjk 𠀀", "mixed ä€😀<&>\"'", "flag 🇫🇮 zwj 👩‍💻"];
function make(n) {
  const p = new PptxGenJS();
  p.author = "bench"; p.company = "c"; p.title = "deck 😀";
  for (let i = 0; i < n; i++) {
    const s = p.addSlide();
    s.addText(texts[i % texts.length] + " " + i, { x: 0.5, y: 0.5, w: 8, h: 1, fontSize: 28, bold: true });
    s.addText([{ text: "bullet 👍 ", options: { bullet: true } }, { text: "second 𝒳", options: { bullet: true, breakLine: true } }], { x: 0.5, y: 2, w: 8, h: 2 });
    s.addTable([[{ text: "A 😀" }, { text: "B" }], [{ text: "1" }, { text: "2 🇫🇮" }]], { x: 0.5, y: 4, w: 6 });
    s.addShape(p.ShapeType.rect, { x: 7, y: 4, w: 1, h: 1, fill: { color: "FF0000" } });
    s.addNotes("notes 😀 " + i);
  }
  return p;
}
async function slideTexts(n) {
  const u8 = await make(n).write({ outputType: "uint8array" });
  const z = await JSZip.loadAsync(u8);
  const xml = await z.file("ppt/slides/slide1.xml").async("string");
  const ts = [];
  xml.replace(/<a:t>([^<]*)<\/a:t>/g, (_m, t) => { ts.push(t); return ""; });
  return [Object.keys(z.files).filter((f) => f.startsWith("ppt/slides/slide")).length, ts];
}
export default {
  check: {
    slide1: () => slideTexts(3),
    slide2: async () => { const u8 = await make(2).write({ outputType: "uint8array" }); const z = await JSZip.loadAsync(u8); const x = await z.file("ppt/slides/slide2.xml").async("string"); return x.match(/<a:t>[^<]*<\/a:t>/g); },
  },
  bench: {
    write20: async () => (await make(20).write({ outputType: "uint8array" })).length,
  },
};

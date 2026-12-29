import { copyFileSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import opentype from "opentype.js";

const here = dirname(fileURLToPath(import.meta.url));
const source = join(here, "../node_modules/geist");
const file = readFileSync(join(source, "dist/fonts/geist-sans/Geist-SemiBold.ttf"));
const font = opentype.parse(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength));

const wanted =
  "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789" +
  "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞ" +
  "ĀĂĄĆĈĊČĎĐĒĔĖĘĚĜĞĠĢĤĦĨĪĬĮİĴĶĹĻĽŁŃŅŇŌŎŐŒŔŖŘŚŜŞŠŢŤŨŪŬŮŰŲŴŶŸŹŻŽȘȚẞ";

const outlines = {};
const missing = [];
for (const letter of wanted) {
  const glyph = font.charToGlyph(letter);
  if (glyph.index === 0) {
    missing.push(letter);
    continue;
  }
  outlines[letter] = glyph.getPath(0, 0, 1000).toPathData(0);
}

const capHeight = Math.round((font.tables.os2.sCapHeight / font.unitsPerEm) * 1000);
const lines = Object.entries(outlines).map(([letter, path]) => `${JSON.stringify(letter)}: ${JSON.stringify(path)}`);
writeFileSync(
  join(here, "../data/letters.json"),
  `{\n"capHeight": ${capHeight},\n"outlines": {\n${lines.join(",\n")}\n}\n}\n`,
);
copyFileSync(join(source, "LICENSE.txt"), join(here, "../licenses/geist.txt"));
console.log(`${lines.length} letters, cap height ${capHeight}${missing.length ? `, not in Geist: ${missing.join("")}` : ""}`);

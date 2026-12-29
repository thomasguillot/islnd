import { copyFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import * as fontkit from "fontkit";

const here = dirname(fileURLToPath(import.meta.url));
const source = join(here, "../node_modules/@fontsource-variable/google-sans-flex");
const files = ["latin", "latin-ext"].map((part) => `google-sans-flex-${part}-rond-normal.woff2`);
const fonts = files.map((file) => fontkit.openSync(join(source, "files", file)).getVariation({ wght: 600, ROND: 100 }));

const wanted =
  "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789" +
  "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞ" +
  "ĀĂĄĆĈĊČĎĐĒĔĖĘĚĜĞĠĢĤĦĨĪĬĮİĴĶĹĻĽŁŃŅŇŌŎŐŒŔŖŘŚŜŞŠŢŤŨŪŬŮŰŲŴŶŸŹŻŽȘȚẞ";

const [{ unitsPerEm, capHeight: height }] = fonts;
const scale = 1000 / unitsPerEm;
const letterOf = { moveTo: "M", lineTo: "L", quadraticCurveTo: "Q", bezierCurveTo: "C", closePath: "Z" };

const pathOf = (letter) =>
  fonts.find((font) => font.hasGlyphForCodePoint(letter.codePointAt(0)))?.glyphForCodePoint(letter.codePointAt(0)).path;

// These have no glyph of their own. The accent of another letter goes above the middle of theirs.
const lenders = { "\u0302": ["I", "Î"], "\u0306": ["A", "Ă"] };
const middleOf = ({ bbox }) => (bbox.minX + bbox.maxX) / 2;

function compose(letter) {
  const [base, accent] = letter.normalize("NFD");
  const [plain, accented] = lenders[accent].map(pathOf);
  const own = pathOf(base);
  const move = middleOf(own) - middleOf(plain);
  const mark = accented.commands.slice(plain.commands.length);
  return [
    ...own.commands,
    ...mark.map(({ command, args }) => ({ command, args: args.map((value, at) => (at % 2 ? value : value + move)) })),
  ];
}

const outlines = {};
for (const letter of wanted) {
  outlines[letter] = (pathOf(letter)?.commands ?? compose(letter))
    .map(({ command, args }) => {
      const values = args.map((value, at) => Math.round(value * scale * (at % 2 ? -1 : 1)) || 0);
      return letterOf[command] + values.join(" ");
    })
    .join("");
}

const capHeight = Math.round(height * scale);
const lines = Object.entries(outlines).map(([letter, path]) => `${JSON.stringify(letter)}: ${JSON.stringify(path)}`);
writeFileSync(
  join(here, "../data/letters.json"),
  `{\n"capHeight": ${capHeight},\n"outlines": {\n${lines.join(",\n")}\n}\n}\n`,
);
for (const file of files) copyFileSync(join(source, "files", file), join(here, "../fonts", file));
copyFileSync(join(source, "LICENSE"), join(here, "../licenses/google-sans-flex.txt"));
console.log(`${lines.length} letters, cap height ${capHeight}`);

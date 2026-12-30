import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";
import { moreRules } from "./more-rules.mjs";
import { pick } from "./pick.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const read = (file) => JSON.parse(readFileSync(join(here, "../node_modules/@duckduckgo/autoconsent", file), "utf8"));
const { version } = read("package.json");

const notice = `/*
 * Selectors of DuckDuckGo's Autoconsent ${version}, under the Mozilla Public License 2.0:
 * https://mozilla.org/MPL/2.0/. Their source code is at
 * https://www.npmjs.com/package/@duckduckgo/autoconsent/v/${version}, and packages/cookies/scripts
 * of islnd picks them from there, adds a few and writes this file.
 */
`;

/** Without letters outside ASCII, as with one of them WebKit keeps the whole text at twice the size. */
const ascii = (code) => code.replace(/[\u0080-\uffff]/g, (letter) => `\\u${letter.charCodeAt(0).toString(16).padStart(4, "0")}`);
const isWhole = (selector) => selector.split("[").length === selector.split("]").length;

export function pickAll() {
  const { autoconsent } = read("rules/rules.json");
  const picked = autoconsent.map(pick).filter(Boolean);
  return { picked: [...moreRules, ...picked], counts: { library: autoconsent.length, picked: picked.length, more: moreRules.length } };
}

/** One line for each shadow root a rule looks in, as `start.ts` reads them. */
export function toLines({ url, buttons, banners }) {
  const hosts = [...new Set(buttons.map((place) => (place.length > 1 ? place[0] : "")))];
  const named = [...new Set([...banners.flat(), ...hosts.filter(Boolean)])].filter(isWhole).join() || ":not(*)";
  return hosts.map((host) => {
    const inside = buttons.filter((place) => (place.length > 1 ? place[0] : "") === host).map((place) => place.at(-1));
    return [host, inside.filter(isWhole).join(), named, url];
  });
}

export async function make() {
  const { picked, counts } = pickAll();
  const file = (rules, sets) => {
    const lines = [...new Map(rules.flatMap(toLines).filter(([, buttons]) => buttons).map((line) => [`${line}`, line])).values()];
    const hosts = [...new Set(lines.map(([host]) => host).filter(Boolean))].join();
    return `${notice}globalThis.cookieRules ${sets} ${ascii(JSON.stringify({ hosts, rules: JSON.stringify(lines) }))};\n`;
  };
  const { outputFiles } = await build({
    entryPoints: [join(here, "../src/start.ts")],
    bundle: true,
    write: false,
    format: "iife",
    target: "safari16.4",
    minify: true,
  });
  return {
    counts,
    files: {
      "page-rules.js": file(picked.filter(({ main }) => main), "="),
      "frame-rules.js": file(picked.filter(({ frame }) => frame), "??="),
      "reject.js": `globalThis.signInPlaces = ["__SIGN_IN__"];\n${ascii(outputFiles[0].text)}`,
    },
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const out = join(here, "../../../runtime/cookies");
  const { files, counts } = await make();
  mkdirSync(out, { recursive: true });
  for (const [name, text] of Object.entries(files)) writeFileSync(join(out, name), text);
  console.log(counts, Object.entries(files).map(([name, text]) => `${name} ${text.length}`).join(", "));
}

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";
import { moreRules } from "./more-rules.mjs";
import { alternatives, pick, surroundings, telling } from "./pick.mjs";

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
  const isUsed = (rule) => toLines(rule).some(([, buttons]) => buttons);
  const used = picked.filter(isUsed);
  const counts = { library: autoconsent.length, used: used.length, vague: picked.length - used.length, more: moreRules.length };
  return { picked: [...moreRules, ...used], counts, vague: picked.filter((rule) => !isUsed(rule)) };
}

/**
 * One line for each shadow root a rule looks in, as `start.ts` reads them. A rule for any address only
 * keeps banners whose names an ordinary page wouldn't have. The button has to be in one of them, unless
 * its own name is as clear.
 */
export function toLines({ url, buttons, banners }) {
  const hosts = [...new Set(buttons.map((place) => (place.length > 1 ? place[0] : "")))];
  const all = [...banners.flat(), ...hosts, ...buttons.map((place) => surroundings(place.at(-1)))].flatMap(alternatives);
  const named = [...new Set(all)].filter((banner) => isWhole(banner) && (url || telling(banner) > 0));
  const isStrict = !url && named.some((banner) => telling(banner) < 2);
  return hosts.map((host) => {
    const inside = buttons.filter((place) => (place.length > 1 ? place[0] : "") === host).map((place) => place.at(-1)).filter(isWhole);
    const mayClimb = Boolean(url) || inside.every((button) => telling(button) === 2);
    const isUsable = named.length > 0 || mayClimb;
    return [host, isUsable ? inside.join() : "", named.join() || ":not(*)", url, isStrict ? 1 : 0, mayClimb ? 1 : 0];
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

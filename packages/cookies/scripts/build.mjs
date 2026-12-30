import { mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";
import { choose } from "./choose.mjs";
import { hints, marks } from "./hint.mjs";
import { plainRules } from "./plain-rules.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const library = realpathSync(join(here, "../node_modules/@duckduckgo/autoconsent"));
const read = (file) => JSON.parse(readFileSync(join(library, file), "utf8"));

/** Goes before the name of a rule whose buttons have to say themselves that they reject. */
const ASK_THE_BUTTON = "?";
/** The two that the library handles in code, without the page's world. */
const CODE_RULES = ["onetrust", "sourcepoint-frame"];

const notice = `/*
 * For the most part DuckDuckGo's Autoconsent ${read("package.json").version}, under the Mozilla Public License 2.0:
 * https://mozilla.org/MPL/2.0/. Its source code is at
 * https://www.npmjs.com/package/@duckduckgo/autoconsent/v/${read("package.json").version}, and what was
 * left out or added is in packages/cookies of islnd. Made by packages/cookies/scripts/build.mjs.
 */
`;

/** Without letters outside ASCII, as with one of them WebKit keeps the whole text at twice the size. */
const plain = (code) => code.replace(/[\u0080-\uffff]/g, (letter) => `\\u${letter.charCodeAt(0).toString(16).padStart(4, "0")}`);

export function chooseAll() {
  const { autoconsent } = read("rules/rules.json");
  const counts = {};
  const rules = [];
  for (const rule of [...autoconsent, ...plainRules]) {
    const isPlain = plainRules.includes(rule);
    const chosen = choose(rule);
    const { reason } = chosen;
    if (isPlain && reason) throw new Error(`${rule.name} doesn't reject`);
    const kind = reason ?? (isPlain ? "plain" : chosen.isTrimmed ? "trimmed" : "whole");
    counts[kind] = (counts[kind] ?? 0) + 1;
    if (!chosen.rule) continue;
    if (chosen.needsLabel) counts.needsLabel = (counts.needsLabel ?? 0) + 1;
    rules.push({ ...chosen.rule, name: `${chosen.needsLabel ? ASK_THE_BUTTON : ""}${rule.name}` });
  }
  return { rules, counts };
}

/** Bundles a file against the library's sources, without its code for the page's world and without guessing. */
async function bundle(contents, format) {
  const nothing = {
    "eval-snippets": "export const snippets = {}; export const getFunctionBody = () => '';",
    heuristics: "export const getActionablePopups = () => [];",
    "heuristic-classify": "export const checkHeuristicPatterns = () => ({ patterns: [], snippets: [] });",
    all: `${CODE_RULES.map((name, at) => `import Rule${at} from "./${name}";`).join("\n")}
      export const dynamicCMPs = [${CODE_RULES.map((_, at) => `Rule${at}`).join(", ")}];`,
  };
  const { outputFiles } = await build({
    stdin: { contents, resolveDir: join(here, "../src"), loader: "ts" },
    bundle: true,
    write: false,
    format,
    target: "safari16.4",
    minify: true,
    legalComments: "none",
    plugins: [
      {
        name: "library",
        setup({ onResolve, onLoad }) {
          onResolve({ filter: /^autoconsent\// }, ({ path }) => ({
            path: join(library, "lib", `${path.slice("autoconsent/".length)}.ts`),
            sideEffects: false,
          }));
          onResolve({ filter: /^@duckduckgo\/autoconsent$/ }, () => ({ path: join(library, "lib/web.ts") }));
          onResolve({ filter: /\/(eval-snippets|heuristics|heuristic-classify|all)$/ }, ({ path, importer, resolveDir }) => {
            const name = path.split("/").at(-1);
            if (importer.startsWith(library) && !importer.includes("heuristic-")) {
              return { path: join(resolveDir, path), namespace: "nothing", pluginData: { name, resolveDir: join(resolveDir, dirname(path)) } };
            }
          });
          onLoad({ filter: /./, namespace: "nothing" }, ({ pluginData }) => ({
            contents: nothing[pluginData.name],
            resolveDir: pluginData.resolveDir,
          }));
        },
      },
    ],
  });
  return plain(outputFiles[0].text);
}

export async function make() {
  const { rules, counts } = chooseAll();
  const encoded = await bundle('export { encodeRules } from "autoconsent/encoding";', "esm");
  const { encodeRules } = await import(`data:text/javascript;base64,${Buffer.from(encoded).toString("base64")}`);
  const encode = (chosen) => {
    const { v, s, r } = encodeRules(structuredClone(chosen), null, { selfTests: false });
    return JSON.stringify({ v, s, r });
  };
  const inFrames = rules.filter(({ runContext }) => runContext?.frame);
  const inPages = rules.filter(({ runContext }) => runContext?.main !== false);
  const pack = (chosen) => {
    const always = chosen.filter((rule) => !rule.runContext?.urlPattern && !marks(rule.detectCmp));
    const marked = chosen.filter((rule) => !rule.runContext?.urlPattern && marks(rule.detectCmp));
    const sites = chosen.filter(({ runContext }) => runContext?.urlPattern);
    return plain(
      JSON.stringify({
        always: encode(always),
        marked: marked.map((rule) => [marks(rule.detectCmp), encode([rule])]),
        sites: sites.map((rule) => [hints(rule.runContext.urlPattern), encode([rule])]),
      }),
    );
  };
  const script = await bundle('import "./start";', "iife");
  return {
    counts: { ...counts, inFrames: inFrames.length, inPages: inPages.length },
    files: {
      "page-rules.js": `${notice}globalThis.pageRules = ${pack(inPages)};\n`,
      "reject.js": `${notice}globalThis.signInPlaces = ["__SIGN_IN__"];\nglobalThis.frameRules = ${pack(inFrames)};\n${script}`,
    },
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const out = join(here, "../../../runtime/cookies");
  const { files, counts } = await make();
  mkdirSync(out, { recursive: true });
  for (const [name, text] of Object.entries(files)) writeFileSync(join(out, name), text);
  console.log(counts);
}

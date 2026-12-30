import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const TARGET = "aarch64-apple-darwin";
const SHIPPED = ["islnd-app", "islnd-runtime"];
const LICENSE_FILE = /^(licen[cs]e|copying|copyright|notice|unlicense)/i;

const json = (file) => JSON.parse(readFileSync(file, "utf8"));
const read = (file) => readFileSync(file, "utf8").replace(/\r\n/g, "\n").trim();

function crates(root) {
  const cargo = ["metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET];
  const out = execFileSync("cargo", cargo, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
  const { packages, resolve: graph } = JSON.parse(out);
  const byId = new Map(packages.map((found) => [found.id, found]));
  const nodes = new Map(graph.nodes.map((node) => [node.id, node]));
  const reached = new Set();
  const waiting = packages.filter(({ name }) => SHIPPED.includes(name)).map(({ id }) => id);
  while (waiting.length > 0) {
    const id = waiting.pop();
    if (reached.has(id)) continue;
    reached.add(id);
    for (const { pkg, dep_kinds } of nodes.get(id).deps) {
      // Build tools and macros run while building and are not part of the apps.
      const macro = byId.get(pkg).targets.some(({ kind }) => kind.includes("proc-macro"));
      if (!macro && dep_kinds.some(({ kind }) => kind === null)) waiting.push(pkg);
    }
  }
  return [...reached]
    .map((id) => byId.get(id))
    .filter(({ source }) => source)
    .map(({ name, version, license, authors, manifest_path }) => ({
      kind: "Rust",
      name,
      version,
      license: license ?? "",
      authors,
      dir: dirname(manifest_path),
    }));
}

function resolvePackage(from, name) {
  for (let dir = from; ; dir = dirname(dir)) {
    const found = join(dir, "node_modules", name);
    if (existsSync(join(found, "package.json"))) return realpathSync(found);
    if (dir === dirname(dir)) throw new Error(`${name} is not installed. Run pnpm install.`);
  }
}

function npmPackages(root) {
  const found = new Map();
  const walk = (dir) => {
    for (const name of Object.keys(json(join(dir, "package.json")).dependencies ?? {})) {
      const at = resolvePackage(dir, name);
      if (found.has(at)) continue;
      const { version, license, author, private: own } = json(join(at, "package.json"));
      const who = typeof author === "string" ? author : author?.name;
      found.set(at, own ? null : { kind: "npm", name, version, license: license ?? "", authors: who ? [who] : [], dir: at });
      walk(at);
    }
  };
  walk(realpathSync(join(root, "app")));
  return [...found.values()].filter(Boolean);
}

export function gather(root) {
  const by = (a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version);
  return [...npmPackages(root).sort(by), ...crates(root).sort(by)];
}

const holder = ({ name, authors }) => authors?.map((who) => who.replace(/\s*<[^>]*>/, "")).join(", ") || `the ${name} authors`;

const templates = {
  MIT: (found) => `MIT License

Copyright (c) ${holder(found)}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`,
  "BSD-3-Clause": (found) => `Copyright (c) ${holder(found)}

Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions
and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions
and the following disclaimer in the documentation and/or other materials provided with the
distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse
or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER
IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT
OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.`,
};

const ownFiles = ({ dir }) =>
  readdirSync(dir)
    .filter((name) => LICENSE_FILE.test(name) && statSync(join(dir, name)).isFile())
    .sort()
    .map((name) => read(join(dir, name)));

/** `shared` holds texts that are the same for every package, such as the Mozilla license. */
export function textsFor(found, shared) {
  const own = ownFiles(found);
  if (own.length > 0) return own;
  const offered = found.license.split(/\s+OR\s+|\s*\/\s*/);
  const template = ["MIT", "BSD-3-Clause"].find((id) => offered.includes(id));
  if (template) return [templates[template](found)];
  const same = offered.map((id) => shared.get(id)).find(Boolean);
  if (same) return [same];
  throw new Error(`${found.name} ${found.version}: no license text for ${found.license || "(no license)"}`);
}

/** What packages/glass was copied from, and what that in turn was made from. */
const glass = [
  ["Liquid Glass UI (MIT)", "packages/glass/LICENSE"],
  ["Liquid Glass by moerat and Glass HQ (MIT)", "packages/glass/licenses/moerat-liquid-glass.txt"],
  ["Glisse (MIT)", "packages/glass/licenses/glisse.txt"],
  ["Liquid Glass Studio (MIT)", "packages/glass/licenses/liquid-glass-studio.txt"],
];

export function document(root) {
  const packages = gather(root);
  const mozilla = packages.flatMap(ownFiles).find((text) => /^Mozilla Public License,? [Vv]ersion 2\.0/.test(text));
  const shared = new Map(mozilla ? [["MPL-2.0", mozilla]] : []);
  const users = new Map();
  for (const found of packages) {
    for (const text of textsFor(found, shared)) {
      users.set(text, [...(users.get(text) ?? []), `${found.name} ${found.version}`]);
    }
  }
  const shipped = (file) => read(join(root, file));
  const phosphor = json(join(root, "packages/ui/package.json")).devDependencies["@phosphor-icons/core"];
  const line = "-".repeat(72);
  const list = (kind) =>
    packages
      .filter((found) => found.kind === kind)
      .map(({ name, version, license }) => `  ${name} ${version} (${license})`)
      .join("\n");
  const sources = packages
    .filter(({ license }) => license.includes("MPL-2.0"))
    .map(({ name, version }) => `  https://crates.io/crates/${name}/${version}`)
    .join("\n");

  return `islnd is MIT-licensed. The texts of all these licenses follow the list.

islnd and the apps it makes include:

  Phosphor Icons ${phosphor} (MIT)
  Google Sans Flex (OFL-1.1)
${glass.map(([name]) => `  ${name}`).join("\n")}

npm packages:

${list("npm")}

Rust crates:

${list("Rust")}

The source code of the parts under the Mozilla Public License 2.0:

${sources}

${line}

islnd (MIT)

${shipped("LICENSE")}

${line}

Phosphor Icons ${phosphor} (MIT)

${shipped("packages/ui/licenses/phosphor.txt")}

${line}

Google Sans Flex (OFL-1.1)

${shipped("packages/ui/licenses/google-sans-flex.txt")}

${glass.map(([name, file]) => `${line}\n\n${name}\n\n${shipped(file)}`).join("\n\n")}

${[...users].map(([text, by]) => `${line}\n\nUsed by ${by.join(", ")}:\n\n${text}`).join("\n\n")}
`;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const out = process.argv[2];
  if (!out) {
    console.error("Usage: node licenses.mjs <out>");
    process.exit(1);
  }
  const root = fileURLToPath(new URL("..", import.meta.url));
  mkdirSync(dirname(resolve(out)), { recursive: true });
  writeFileSync(out, document(root));
}

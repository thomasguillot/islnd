import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const TARGET = "aarch64-apple-darwin";
const SHIPPED = ["islnd-app", "islnd-runtime"];
const LICENSE_FILE = /^(licen[cs]e|copying|copyright|notice|unlicense)/i;
const CODE = /\.(rs|[cm]?[jt]sx?|json|toml|c|h|py|sh|ya?ml|html|css|svg|png)$/i;
// For packages that are published without the license file their project has.
const NOTICES = {
  "https://github.com/madsmtm/objc2": "objc2.txt",
  "https://github.com/dropbox/rust-alloc-no-stdlib": "rust-alloc-no-stdlib.txt",
  "https://gitlab.redox-os.org/redox-os/seahash": "seahash.txt",
};
// Crates of the standard library that only its tests, its build or other systems use.
const ELSEWHERE = /^(cc$|find-msvc-tools|shlex|dlmalloc|fortanix|hermit|moto|r-efi|rand|unwinding|vex|wasip|wit-bindgen|windows|rustc-std-workspace)/;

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
    .map(({ name, version, license, repository, manifest_path }) => ({
      kind: "Rust",
      name,
      version,
      license: license ?? "",
      repository,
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
      const { version, license, private: own } = json(join(at, "package.json"));
      found.set(at, own ? null : { kind: "npm", name, version, license: license ?? "", dir: at });
      walk(at);
    }
  };
  // The apps islnd makes hold what is in packages/cookies.
  for (const shipped of ["app", "packages/cookies"]) walk(realpathSync(join(root, shipped)));
  return [...found.values()].filter(Boolean);
}

export function gather(root) {
  const by = (a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version);
  return [...npmPackages(root).sort(by), ...crates(root).sort(by)];
}

const licenseFiles = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return ["node_modules", "target"].includes(entry.name) ? [] : licenseFiles(path);
    return entry.isFile() && LICENSE_FILE.test(entry.name) && !CODE.test(entry.name) ? [path] : [];
  });

const ownFiles = ({ dir }) => licenseFiles(dir).sort().map(read);

const offered = ({ license }) => license.split(/\s+OR\s+|\s*\/\s*/);

const SAME_FOR_ALL = {
  "MPL-2.0": /^Mozilla Public License,? [Vv]ersion 2\.0/,
  "Apache-2.0": /^Apache License\s+Version 2\.0, January 2004[^]*END OF TERMS AND CONDITIONS/,
};

/** The texts that are the same for every package, for those that come without one. */
export function sharedTexts(packages) {
  const texts = packages.flatMap(ownFiles);
  const found = Object.entries(SAME_FOR_ALL).map(([id, start]) => [id, texts.find((text) => start.test(text))]);
  return new Map(found.filter(([, text]) => text));
}

export function textsFor(found, shared) {
  const own = ownFiles(found);
  if (own.length > 0) return own;
  const notice = NOTICES[found.repository];
  if (notice) return [read(fileURLToPath(new URL(`notices/${notice}`, import.meta.url)))];
  const same = offered(found)
    .map((id) => shared.get(id))
    .find(Boolean);
  if (same) return [same];
  throw new Error(`${found.name} ${found.version}: no license text for ${found.license || "(no license)"}`);
}

const entities = { "&lt;": "<", "&gt;": ">", "&quot;": '"', "&#39;": "'", "&amp;": "&" };

const plain = (html) =>
  html
    .replace(/<head>[^]*?<\/head>/, "")
    .replace(/<\/(p|h\d|li|div|ul)>|<br\s*\/?>/g, "\n")
    .replace(/<[^>]+>/g, "")
    .replace(/&(lt|gt|quot|#39|amp);/g, (entity) => entities[entity])
    .split("\n")
    .map((line) => line.trim())
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();

// Parts of the library with license files of their own, and where the manifest of each is.
const OWN_TEXTS = {
  backtrace: "backtrace",
  "compiler-builtins": "compiler-builtins/compiler-builtins",
  "compiler-builtins/libm": "compiler-builtins/libm",
  "portable-simd": "portable-simd/crates/core_simd",
  stdarch: "stdarch/crates/core_arch",
};
const RUST_LICENSE = /^license = ["']MIT OR Apache-2\.0["']$/m;

function described(dir, manifest) {
  if (!existsSync(manifest)) throw new Error(`The Rust standard library has no ${manifest}. Install the rust-src component again.`);
  const text = read(manifest);
  const field = (name) => new RegExp(`^${name} = ["'](.+)["']$`, "m").exec(text)?.[1];
  return { kind: "std", name: field("name"), version: field("version"), license: field("license") ?? "", repository: field("repository"), dir };
}

function ownTexts(library) {
  const known = Object.keys(OWN_TEXTS);
  const inside = readdirSync(library, { withFileTypes: true }).filter((entry) => entry.isDirectory() && entry.name !== "vendor");
  const file = inside.flatMap(({ name }) => licenseFiles(join(library, name))).find(
    (path) => !known.some((folder) => path.startsWith(join(library, folder, "/"))),
  );
  if (file) throw new Error(`${file} isn't known. Say in licenses.mjs which part of the standard library it is for.`);
  return known.map((folder) => {
    const dir = join(library, folder);
    const found = described(dir, join(library, OWN_TEXTS[folder], "Cargo.toml"));
    if (licenseFiles(dir).length === 0) throw new Error(`The license of ${found.name} isn't in ${dir}.`);
    return found;
  });
}

// What the standard library is built from.
function builtFrom(sysroot) {
  const library = join(sysroot, "lib/rustlib/src/rust/library");
  if (!existsSync(join(library, "vendor"))) {
    throw new Error("The crates of the Rust standard library aren't known. Install the rust-src component.");
  }
  const locked = new Map();
  for (const block of read(join(library, "Cargo.lock")).split("[[package]]").slice(1)) {
    const name = /^name = "(.+)"$/m.exec(block)[1];
    const version = /^version = "(.+)"$/m.exec(block)[1];
    const listed = /^dependencies = \[([^\]]*)\]/m.exec(block)?.[1] ?? "";
    const needs = [...listed.matchAll(/"([^" \n]+)[^"\n]*"/g)].map(([, dependency]) => dependency);
    locked.set(name, { version, needs, isOutside: /^source = /m.test(block) });
  }
  const reached = new Set();
  const waiting = ["std"];
  while (waiting.length > 0) {
    const name = waiting.pop();
    if (reached.has(name) || ELSEWHERE.test(name)) continue;
    reached.add(name);
    const found = locked.get(name);
    if (!found) throw new Error(`Cargo.lock of the standard library has no ${name}.`);
    waiting.push(...found.needs);
  }
  const own = ownTexts(library);
  const outside = [...reached].flatMap((name) => {
    const { version, isOutside } = locked.get(name);
    if (isOutside) {
      const dir = join(library, "vendor", `${name}-${version}`);
      return [{ ...described(dir, join(dir, "Cargo.toml")), name, version }];
    }
    // The notice covers the parts under Rust's own license.
    const manifest = join(library, name, "Cargo.toml");
    const isCovered = own.some((found) => found.name === name) || (existsSync(manifest) && RUST_LICENSE.test(read(manifest)));
    if (!isCovered) throw new Error(`The license of ${name}, a part of the Rust standard library, isn't known.`);
    return [];
  });
  return [...own, ...outside].sort((a, b) => a.name.localeCompare(b.name));
}

export function rustLibrary(sysroot) {
  // rustup puts it in the first folder, Homebrew in the second.
  const doc = ["share/doc/rust", "share/doc/rustc"]
    .map((folder) => join(sysroot, folder))
    .find((folder) => existsSync(join(folder, "COPYRIGHT-library.html")));
  if (!doc) throw new Error(`The notice of the Rust standard library isn't in ${sysroot}.`);
  // rustup's notice goes on with every crate the library's tests and tools use, Homebrew's stops here.
  const [html] = readFileSync(join(doc, "COPYRIGHT-library.html"), "utf8").split('<h2 id="out-of-tree-dependencies"');
  const notice = plain(html);
  const named = [...notice.matchAll(/^License: (.+)$/gm)].flatMap(([, expression]) =>
    expression.split(/[\s()]+|AND|OR|WITH/).filter(Boolean),
  );
  const licenses = [...new Set(["Apache-2.0", "MIT", ...named])].sort().map((id) => {
    const file = join(doc, "licenses", `${id}.txt`);
    if (!existsSync(file)) throw new Error(`The Rust standard library's ${id} text isn't in ${doc}.`);
    return [id, read(file)];
  });
  return { notice, licenses, crates: builtFrom(sysroot) };
}

const toolchain = (root) => execFileSync("rustc", ["--print", "sysroot"], { cwd: root, encoding: "utf8" }).trim();

const phosphorVersion = (root) => json(join(root, "packages/ui/package.json")).devDependencies["@phosphor-icons/core"];

export function about(root) {
  const packages = gather(root);
  const count = (kind) => packages.filter((found) => found.kind === kind).length;
  return `islnd is MIT-licensed.

${read(join(root, "LICENSE"))}

islnd and the apps it makes include:

  Phosphor Icons (MIT)
  Google Sans Flex (OFL-1.1)
  Liquid Glass UI (MIT)
  DuckDuckGo's Autoconsent (MPL-2.0)
  the Rust standard library (MIT or Apache-2.0)
  ${count("Rust")} Rust crates and ${count("npm")} npm packages, under their own licenses

It downloads EasyList and EasyPrivacy, by the EasyList authors,
https://easylist.to (GPL-3.0 or CC BY-SA 3.0).

Help > Licenses opens all their notices.
`;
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
  const std = rustLibrary(toolchain(root));
  const everything = [...packages, ...std.crates];
  const shared = sharedTexts(everything);
  const users = new Map();
  for (const found of everything) {
    for (const text of textsFor(found, shared)) {
      users.set(text, [...(users.get(text) ?? []), `${found.name} ${found.version}`]);
    }
  }
  const shipped = (file) => read(join(root, file));
  const phosphor = phosphorVersion(root);
  const line = "-".repeat(72);
  const list = (found) => found.map(({ name, version, license }) => `  ${name} ${version} (${license})`).join("\n");
  const of = (kind) => list(packages.filter((found) => found.kind === kind));
  const sources = everything
    .filter(({ license }) => license.includes("MPL-2.0"))
    .map(({ kind, name, version }) =>
      kind === "npm"
        ? `  https://www.npmjs.com/package/${name}/v/${version}, and what islnd picks from it at\n    https://github.com/thomasguillot/islnd/tree/main/packages/cookies`
        : `  https://crates.io/crates/${name}/${version}`,
    )
    .join("\n");

  return `islnd is MIT-licensed. The texts of all these licenses follow the list.

islnd and the apps it makes include:

  Phosphor Icons ${phosphor} (MIT)
  Google Sans Flex (OFL-1.1)
${glass.map(([name]) => `  ${name}`).join("\n")}
  the Rust standard library (MIT or Apache-2.0)

  EasyList and EasyPrivacy, by the EasyList authors, https://easylist.to (GPL-3.0 or CC BY-SA 3.0).
  islnd downloads them from there once a week and converts them for WebKit. It sends nothing about
  you or the sites you visit.

npm packages:

${of("npm")}

Rust crates:

${of("Rust")}

Rust crates in the standard library:

${list(std.crates)}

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

${line}

${std.notice}

${std.licenses.map(([id, text]) => `${line}\n\nThe Rust standard library, ${id}:\n\n${text}`).join("\n\n")}

${[...users].map(([text, by]) => `${line}\n\nUsed by ${by.join(", ")}:\n\n${text}`).join("\n\n")}
`;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [first, second] = process.argv.slice(2);
  const root = fileURLToPath(new URL("..", import.meta.url));
  if (first === "--check-rust") {
    try {
      rustLibrary(toolchain(root));
    } catch (e) {
      console.error(e.message);
      process.exit(1);
    }
    process.exit(0);
  }
  const [out, text] = first === "--about" ? [second, about] : [first, document];
  if (!out) {
    console.error("Usage: node licenses.mjs [--about] <out>, or --check-rust");
    process.exit(1);
  }
  mkdirSync(dirname(resolve(out)), { recursive: true });
  writeFileSync(out, text(root));
}

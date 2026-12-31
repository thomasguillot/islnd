import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { about, document, gather, rustLibrary, sharedTexts, textsFor } from "./licenses.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));

function folder(files) {
  const dir = mkdtempSync(join(tmpdir(), "licenses-"));
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
  return dir;
}

test("a package's own license files are what it is shipped with", () => {
  const dir = folder({ "LICENSE-MIT": "mine", "COPYING": "also mine", "README.md": "no" });
  mkdirSync(join(dir, "licenses"));
  const texts = textsFor({ name: "a", version: "1.0.0", license: "MIT", dir }, new Map());
  assert.deepEqual(texts.sort(), ["also mine", "mine"]);
});

test("license files further down count too, and code that only sounds like one doesn't", () => {
  const dir = folder({ LICENSE: "top", "copyright.js": "no" });
  mkdirSync(join(dir, "tables"));
  writeFileSync(join(dir, "tables", "LICENSE-UNICODE"), "tables");
  writeFileSync(join(dir, "tables", "copying.rs"), "no");
  mkdirSync(join(dir, "node_modules"));
  writeFileSync(join(dir, "node_modules", "LICENSE"), "someone else's");
  const texts = textsFor({ name: "a", version: "1.0.0", license: "MIT", dir }, new Map());
  assert.deepEqual(texts.sort(), ["tables", "top"]);
});

test("a package without a license file gets its project's notice, never a made-up one", () => {
  const found = { name: "a", version: "1.0.0", license: "Zlib OR Apache-2.0 OR MIT", dir: folder({}) };
  const [text] = textsFor({ ...found, repository: "https://github.com/madsmtm/objc2" }, new Map());
  assert.match(text, /madsmtm|objc2/);
  assert.doesNotMatch(text, /Copyright \(c\) the/);
  assert.throws(() => textsFor(found, new Map()), /a 1\.0\.0: no license text/);
});

test("a package that names a license but holds no text gets one from another package", () => {
  const shared = sharedTexts(gather(root));
  const dir = folder({});
  const [mozilla] = textsFor({ name: "a", version: "1.0.0", license: "MPL-2.0", dir }, shared);
  assert.match(mozilla, /^Mozilla Public License,? version 2\.0/i);
  const [apache] = textsFor({ name: "a", version: "1.0.0", license: "Apache-2.0", dir }, shared);
  assert.match(apache, /^Apache License\s+Version 2\.0, January 2004/);
  assert.match(apache, /END OF TERMS AND CONDITIONS/);
});

test("a license there is no text for stops the build", () => {
  const dir = folder({});
  assert.throws(
    () => textsFor({ name: "a", version: "1.0.0", license: "GPL-3.0-only", dir }, new Map()),
    /a 1\.0\.0: no license text for GPL-3\.0-only/,
  );
  assert.throws(() => textsFor({ name: "a", version: "1.0.0", license: "", dir }, new Map()), /no license/);
});

test("the Rust standard library's notice comes from the toolchain, or the build stops", () => {
  assert.throws(() => rustLibrary(folder({})), /standard library/);
});

test("a notice that lists every crate of the Rust project is cut to what the library holds", () => {
  const sysroot = folder({});
  const doc = join(sysroot, "share/doc/rust");
  const vendored = join(sysroot, "lib/rustlib/src/rust/library/vendor/used-1.0.0");
  for (const dir of [join(doc, "licenses"), vendored]) mkdirSync(dir, { recursive: true });
  for (const id of ["MIT", "Apache-2.0"]) writeFileSync(join(doc, "licenses", `${id}.txt`), id);
  writeFileSync(
    join(doc, "COPYRIGHT-library.html"),
    '<p>In-tree</p><h2 id="out-of-tree-dependencies">Crates</h2><h3>unused-1.0.0</h3><p><b>License:</b> BSL-1.0</p>',
  );
  writeFileSync(
    join(vendored, "../../Cargo.lock"),
    '[[package]]\nname = "std"\nversion = "0.0.0"\ndependencies = [\n "used",\n]\n\n[[package]]\nname = "used"\nversion = "1.0.0"\n',
  );
  writeFileSync(join(vendored, "Cargo.toml"), 'license = "MIT"\n');
  const { notice, crates } = rustLibrary(sysroot);
  assert.equal(notice, "In-tree");
  assert.deepEqual(crates.map(({ name }) => name), ["used"]);
});

test("what ships in the apps is gathered, and nothing that is only used to build them", () => {
  const found = gather(root);
  const names = found.map(({ name }) => name);
  for (const name of ["react", "react-dom", "scheduler", "i18next", "react-i18next", "@tauri-apps/api", "@phosphor-icons/react", "@ui-sdk/core", "@ui-sdk/react", "@duckduckgo/autoconsent"]) {
    assert.ok(names.includes(name), name);
  }
  for (const name of ["tauri", "wry", "plist", "quick-xml", "objc2", "adblock"]) assert.ok(names.includes(name), name);
  for (const name of ["typescript", "vite", "vitest", "@types/react", "tauri-build", "serde_derive", "tauri-codegen", "ico", "tailwindcss", "esbuild", "@islnd/glass", "@islnd/cookies"]) {
    assert.ok(!names.includes(name), name);
  }
});

test("the document names islnd, the icons, the font and the block lists, and holds every text", () => {
  const text = document(root);
  assert.match(text, /^islnd is MIT-licensed\./);
  assert.ok(text.indexOf("Rust crates:") < text.indexOf("Permission is hereby granted"), "the list comes first");
  assert.match(text, /Copyright \(c\) 2026 Thomas Guillot/);
  assert.match(text, /Phosphor Icons .*MIT/);
  assert.match(text, /Google Sans Flex .*OFL-1\.1/);
  const credit =
    "EasyList and EasyPrivacy, by the EasyList authors, https://easylist.to (GPL-3.0 or CC BY-SA 3.0). islnd downloads them from there once a week and converts them for WebKit. It sends nothing about you or the sites you visit.";
  const include = text.slice(text.indexOf("include:"), text.indexOf("npm packages:"));
  assert.ok(include.replace(/\s+/g, " ").includes(credit), "the block lists");
  assert.match(text, /SIL OPEN FONT LICENSE Version 1\.1/);
  assert.match(text, /Copyright \(c\) 2023 Phosphor Icons/);
  for (const holder of ["2026 Bilal Abdullah Gürşen", "2026 unzoid", "2026 Kelvin Zhang", "2024 Charles Yin"]) {
    assert.ok(text.includes(`Copyright (c) ${holder}`), holder);
  }
  for (const { name, version } of gather(root)) assert.ok(text.includes(`${name} ${version}`), name);
  const sources = text.slice(text.indexOf("The source code of the parts under the Mozilla Public License 2.0:"));
  assert.match(sources, /^[^-]*https:\/\/www\.npmjs\.com\/package\/@duckduckgo\/autoconsent\/v\/\d/);
  assert.match(text, /Used by [^:]*@duckduckgo\/autoconsent \d[^:]*:\s+Mozilla Public License/);
  assert.match(text, /The Rust Standard Library is dual-licensed/);
  for (const name of ["gimli", "addr2line", "rustc-demangle"]) assert.match(text, new RegExp(`${name} \\d`), name);
  assert.match(text, /Apache License\s+Version 2\.0/);
  assert.doesNotMatch(text, /Copyright \(c\) the /);
  assert.doesNotMatch(text, /^  (cc|shlex) \d/m);
  assert.ok(!text.includes(root), "a path of this Mac");
});

test("About has islnd's own license and a short list", () => {
  const text = about(root);
  assert.match(text, /^islnd is MIT-licensed\./);
  assert.match(text, /Copyright \(c\) 2026 Thomas Guillot/);
  for (const part of ["Phosphor Icons", "Google Sans Flex", "Liquid Glass UI", "Autoconsent (MPL-2.0)", "Rust standard library", "https://easylist.to", "Help > Licenses"]) {
    assert.ok(text.includes(part), part);
  }
  assert.ok(text.length < 2500, `${text.length}`);
});

import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { document, gather, textsFor } from "./licenses.mjs";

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

test("a package without a license file gets the text its license names", () => {
  const dir = folder({});
  const [text] = textsFor({ name: "a", version: "1.0.0", license: "Zlib OR Apache-2.0 OR MIT", dir, authors: ["Ann"] }, new Map());
  assert.match(text, /^MIT License/);
  assert.match(text, /Copyright \(c\) Ann/);
});

test("a license there is no text for stops the build", () => {
  const dir = folder({});
  assert.throws(
    () => textsFor({ name: "a", version: "1.0.0", license: "GPL-3.0-only", dir }, new Map()),
    /a 1\.0\.0: no license text for GPL-3\.0-only/,
  );
  assert.throws(() => textsFor({ name: "a", version: "1.0.0", license: "", dir }, new Map()), /no license/);
});

test("what ships in the apps is gathered, and nothing that is only used to build them", () => {
  const found = gather(root);
  const names = found.map(({ name }) => name);
  for (const name of ["react", "react-dom", "scheduler", "i18next", "react-i18next", "@tauri-apps/api", "@phosphor-icons/react", "@ui-sdk/core", "@ui-sdk/react"]) {
    assert.ok(names.includes(name), name);
  }
  for (const name of ["tauri", "wry", "plist", "quick-xml", "objc2"]) assert.ok(names.includes(name), name);
  for (const name of ["typescript", "vite", "vitest", "@types/react", "tauri-build", "serde_derive", "tauri-codegen", "ico", "tailwindcss", "@islnd/glass"]) {
    assert.ok(!names.includes(name), name);
  }
});

test("the document names islnd, the icons and the font, and holds every text", () => {
  const text = document(root);
  assert.match(text, /^islnd is MIT-licensed\./);
  assert.ok(text.indexOf("Rust crates:") < text.indexOf("Permission is hereby granted"), "the list comes first");
  assert.match(text, /Copyright \(c\) 2026 Thomas Guillot/);
  assert.match(text, /Phosphor Icons .*MIT/);
  assert.match(text, /Google Sans Flex .*OFL-1\.1/);
  assert.match(text, /SIL OPEN FONT LICENSE Version 1\.1/);
  assert.match(text, /Copyright \(c\) 2023 Phosphor Icons/);
  for (const holder of ["2026 Bilal Abdullah Gürşen", "2026 unzoid", "2026 Kelvin Zhang", "2024 Charles Yin"]) {
    assert.ok(text.includes(`Copyright (c) ${holder}`), holder);
  }
  assert.match(text, /Apache License\s+Version 2\.0/);
  for (const { name, version } of gather(root)) assert.ok(text.includes(`${name} ${version}`), name);
  assert.ok(!text.includes(root), "a path of this Mac");
});

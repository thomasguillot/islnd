import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("build-app.sh", import.meta.url));

function emptyRepo() {
  const root = mkdtempSync(join(tmpdir(), "build-app-"));
  mkdirSync(join(root, "scripts"));
  cpSync(script, join(root, "scripts", "build-app.sh"));
  return root;
}

const run = (root, ...args) => spawnSync("bash", [join(root, "scripts", "build-app.sh"), ...args], { encoding: "utf8" });

test("what is missing is named before anything is built", () => {
  const root = emptyRepo();
  const { status, stderr } = run(root);
  assert.equal(status, 1);
  assert.match(stderr, /build-app: .*assets\/islnd\.icns is missing/);
});

test("a folder that isn't islnd is left alone", () => {
  const root = emptyRepo();
  const out = join(root, "islnd.app");
  mkdirSync(out);
  writeFileSync(join(out, "mine"), "kept");
  const { status, stderr } = run(root, out);
  assert.equal(status, 1);
  assert.match(stderr, /isn't an islnd app/);
  assert.equal(execFileSync("cat", [join(out, "mine")], { encoding: "utf8" }), "kept");
});

test("an unknown option is refused with the usage", () => {
  const { status, stderr } = run(emptyRepo(), "--install");
  assert.equal(status, 1);
  assert.match(stderr, /Usage: build-app\.sh/);
});

test("a toolchain without the crates of the standard library stops it before anything is built", () => {
  const dir = mkdtempSync(join(tmpdir(), "build-app-"));
  const doc = join(dir, "share", "doc", "rustc");
  mkdirSync(join(doc, "licenses"), { recursive: true });
  writeFileSync(join(doc, "COPYRIGHT-library.html"), '<p>Notice</p><h2 id="out-of-tree-dependencies">Crates</h2>');
  for (const id of ["MIT", "Apache-2.0"]) writeFileSync(join(doc, "licenses", `${id}.txt`), id);
  const stand = (name, body) => {
    writeFileSync(join(dir, name), `#!/bin/sh\n${body}\n`);
    chmodSync(join(dir, name), 0o755);
  };
  stand("rustc", `echo "${dir}"`);
  stand("pnpm", `touch "${dir}/built"; exit 1`);
  const env = { ...process.env, PATH: `${dir}:${process.env.PATH}` };
  const { status, stderr } = spawnSync("bash", [script, join(dir, "islnd.app")], { encoding: "utf8", env });
  assert.equal(status, 1);
  assert.match(stderr, /Install the rust-src component/);
  assert.ok(!existsSync(join(dir, "built")));
});

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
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

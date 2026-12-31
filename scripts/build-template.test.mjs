import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("build-template.sh", import.meta.url));

function hashOf(runtime) {
  const dir = mkdtempSync(join(tmpdir(), "build-template-"));
  const out = join(dir, "template");
  const { status, stderr } = spawnSync("bash", [script, out, "--runtime", runtime], { encoding: "utf8" });
  assert.equal(status, 0, stderr);
  const hash = readFileSync(join(out, "runtime-hash"), "utf8");
  rmSync(dir, { recursive: true });
  return hash;
}

test("a template says which program it holds", () => {
  const hash = hashOf("/usr/bin/true");
  assert.match(hash, /^[0-9a-f]{64}\n$/);
  assert.equal(hashOf("/usr/bin/true"), hash);
  assert.notEqual(hashOf("/usr/bin/false"), hash);
});

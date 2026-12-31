import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("check-app.sh", import.meta.url));
const run = (...args) => spawnSync("bash", [script, ...args], { encoding: "utf8" });

test("the script runs every part the runtime has", () => {
  const source = readFileSync(new URL("../runtime/src/check/mod.rs", import.meta.url), "utf8");
  const arms = source.slice(source.indexOf("match part {"), source.indexOf("_ => panic!"));
  const known = [...arms.matchAll(/^\s*("[a-z_"| ]+") =>/gm)].flatMap(([, names]) => names.match(/[a-z_]+/g));
  const { status, stdout } = run("--help");
  assert.equal(status, 0);
  const listed = stdout.split("Parts: ")[1].trim().split(" ");
  assert.ok(known.length > 20);
  assert.deepEqual(listed.sort(), known.sort());
});

test("an unknown part is refused before anything is built", () => {
  for (const part of ["nothing", "", "page dialogs", "*"]) {
    const { status, stderr } = run(part);
    assert.equal(status, 1, part);
    assert.match(stderr, /Usage: check-app\.sh/);
  }
});

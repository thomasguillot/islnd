import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { holding } from "./check-registry.mjs";
import { personal } from "./check-paths.mjs";

test("a path with the account name is found in a program, and a bundle ID is not", () => {
  const dir = mkdtempSync(join(tmpdir(), "paths-"));
  writeFileSync(join(dir, "built-here"), "\0/Users/ann/.cargo/registry/a.rs\0");
  writeFileSync(join(dir, "moved-home"), "\0/Volumes/Home/ann/islnd/a.rs\0");
  writeFileSync(join(dir, "clean"), "com.ann.islnd /cargo/registry/a.rs github.com/ann/islnd");

  const wanted = personal("ann", "/Volumes/Home/ann");
  assert.deepEqual(holding([dir], wanted).sort(), [join(dir, "built-here"), join(dir, "moved-home")]);
});

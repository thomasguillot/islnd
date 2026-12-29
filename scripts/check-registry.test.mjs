import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { addresses, holding } from "./check-registry.mjs";

const registry = "https://npm.example.test:2443/secret-path/";

test("only a registry that isn't the public one is private", () => {
  const config = {
    registry: "https://registry.npmjs.org/",
    "@work:registry": registry,
    "replace-registry-host": "npmjs",
  };
  assert.deepEqual(addresses(config), ["npm.example.test"]);
  assert.deepEqual(addresses({ registry: "http://127.0.0.1:4873/" }), ["127.0.0.1:4873"]);
  assert.deepEqual(addresses({ registry: "https://registry.npmjs.org/" }), []);
});

test("every file that holds the address is found, a program as much as a text", () => {
  const dir = mkdtempSync(join(tmpdir(), "registry-"));
  mkdirSync(join(dir, "inner"));
  writeFileSync(join(dir, "lock.yaml"), `resolved: ${registry}a.tgz\n`);
  writeFileSync(join(dir, "inner", "program"), Buffer.concat([Buffer.alloc(9), Buffer.from("npm.example.test"), Buffer.alloc(9)]));
  writeFileSync(join(dir, "clean"), "https://registry.npmjs.org/ and 127.0.0.1\n");

  assert.deepEqual(holding([dir], ["npm.example.test"]).sort(), [join(dir, "inner", "program"), join(dir, "lock.yaml")]);
  assert.deepEqual(holding([join(dir, "clean")], ["npm.example.test"]), []);
});

import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, symlinkSync, writeFileSync } from "node:fs";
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

test("a link is judged by where it points, not by what is there", () => {
  const dir = mkdtempSync(join(tmpdir(), "registry-"));
  symlinkSync("/nowhere/npm.example.test", join(dir, "link"));
  writeFileSync(join(dir, "file"), "npm.example.test");
  symlinkSync("file", join(dir, "beside"));
  assert.deepEqual(holding([dir], ["npm.example.test"]).sort(), [join(dir, "file"), join(dir, "link")]);
});

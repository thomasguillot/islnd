import assert from "node:assert/strict";
import { test } from "node:test";
import { cssComments, misplaced, personalPaths, privateHosts } from "./check-repo.mjs";

test("notes, dot folders and keys are out of place", () => {
  for (const name of ["docs/plan.md", ".notes/a.md", "app/.cache/a", "updater.key", "site/cert.PEM", ".env", "site/.env.local", "id_ed25519"]) {
    assert.equal(misplaced(name).length, 1, name);
  }
  for (const name of [".gitignore", ".github/workflows/ci.yml", "site/public/.well-known/a.txt", "packages/ui/icons/docs/default.svg", "src/key.ts"]) {
    assert.deepEqual(misplaced(name), [], name);
  }
});

test("a lockfile only takes packages from the public registries", () => {
  const lock = (host) => `resolution: {tarball: https://${host}/a/-/a-1.0.0.tgz}`;
  assert.deepEqual(privateHosts("pnpm-lock.yaml", lock("npm.example.com")), ["the host npm.example.com"]);
  assert.deepEqual(privateHosts("pnpm-lock.yaml", lock("registry.npmjs.org")), []);
  assert.deepEqual(privateHosts("Cargo.lock", 'source = "registry+https://crates.example.test/index"'), ["the host crates.example.test"]);
  assert.deepEqual(privateHosts("Cargo.lock", 'source = "registry+https://github.com/rust-lang/crates.io-index"'), []);
});

test("another registry and a host inside a network are found in any file", () => {
  const setting = "registry=";
  const inside = "wiki.corp";
  assert.deepEqual(privateHosts(".npmrc", `${setting}https://user:secret@npm.example.com/`), ["the host npm.example.com"]);
  assert.deepEqual(privateHosts("README.md", `See https://${inside}/page`), ["the host wiki.corp"]);
  assert.deepEqual(privateHosts("README.md", "https://example.com and http://192.168.1.10 and http://localhost:4873/a.tgz and https://npm.test/a.tgz"), []);
});

test("a home folder is found, unless it is a stand-in", () => {
  const home = "/Users/";
  assert.deepEqual(personalPaths(`${home}jane.doe/islnd and ${home}jane.doe/other`), [`the path ${home}jane.doe`]);
  assert.deepEqual(personalPaths(`${home}me/islnd ${home}ann/islnd ${home}<name>`), []);
});

test("a comment in CSS is found, and what only looks like one isn't", () => {
  assert.equal(cssComments("a.css", "a { color: red; } /* why */").length, 1);
  assert.equal(cssComments("a.astro", "<style is:global>\na {} /* why */\n</style>").length, 1);
  assert.deepEqual(cssComments("a.css", `a::before { content: "/* text */"; background: url(data:a/*b); }`), []);
  assert.deepEqual(cssComments("a.astro", "/* code */ <style>a {}</style>"), []);
  assert.deepEqual(cssComments("packages/glass/kit-runtime.css", "/* theirs */"), []);
  assert.deepEqual(cssComments("a.ts", "/* code */"), []);
});

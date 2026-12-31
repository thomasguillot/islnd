import assert from "node:assert/strict";
import { test } from "node:test";
import { cssComments, misplaced, personalPaths, privateHosts, secrets } from "./check-repo.mjs";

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
  assert.deepEqual(privateHosts("pnpm-lock.yaml", "resolution: {repo: git@git.example.com:a/b.git, type: git}"), ["the host git.example.com"]);
  assert.deepEqual(privateHosts("package-lock.json", '"resolved": "https://npm.example.com/a"'), ["the host npm.example.com"]);
  assert.deepEqual(privateHosts("pnpm-lock.yaml", "deprecated: Read https://example.com/why before you update"), []);
});

test("another registry and a host inside a network are found in any file", () => {
  const setting = "registry=";
  const inside = "wiki.corp";
  assert.deepEqual(privateHosts(".npmrc", `${setting}https://user:secret@npm.example.com/`), ["the host npm.example.com"]);
  assert.deepEqual(privateHosts("README.md", `See https://${inside}/page`), ["the host wiki.corp"]);
  assert.deepEqual(privateHosts("README.md", "https://example.com and http://192.168.1.10 and http://localhost:4873/a.tgz and https://npm.test/a.tgz"), []);
});

test("keys and tokens are found inside a file", () => {
  const letters = "a1B2".repeat(20);
  const updates = (tool) => `untrusted comment: ${tool} encrypted secret key`;
  const found = [
    ["a private key", `-----BEGIN ${"OPENSSH"} PRIVATE KEY-----`],
    ["a private key", `-----BEGIN ${"PRIVATE"} KEY-----`],
    ["a private key", updates("rsign")],
    ["a private key", Buffer.from(`${updates("rsign")}\nabc`).toString("base64")],
    ["a GitHub token", `ghp_${letters.slice(0, 36)}`],
    ["a GitHub token", `github_pat_${letters}`],
    ["an npm token", `//registry.npmjs.org/:_authToken${"="}abc`],
  ];
  for (const [what, text] of found) assert.deepEqual(secrets(`x = "${text}"`), [what], text);
  for (const text of [`_authToken${"="}\${NPM_TOKEN}`, "ghp_short", "-----BEGIN PUBLIC KEY-----", updates("rsign").replace("secret", "public")]) {
    assert.deepEqual(secrets(text), [], text);
  }
});

test("a home folder is found, unless it is a stand-in", () => {
  const linux = "/home/";
  assert.deepEqual(personalPaths(`cd ${linux}jane/islnd`), [`the path ${linux}jane`]);
  assert.deepEqual(personalPaths("HOME=/home https://example.com/home/page fixtures/home/a"), []);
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

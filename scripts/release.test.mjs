import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("release.sh", import.meta.url));
const git = (root, ...args) =>
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", ...args], { cwd: root });

function repo({ pubkey = "a key", changelog = "## 1.2.0 (2027-01-02)\n\n- New.\n" } = {}) {
  const root = mkdtempSync(join(tmpdir(), "release-"));
  mkdirSync(join(root, "scripts"));
  mkdirSync(join(root, "app/src-tauri"), { recursive: true });
  cpSync(script, join(root, "scripts/release.sh"));
  writeFileSync(join(root, "app/src-tauri/tauri.conf.json"), JSON.stringify({ plugins: { updater: { pubkey } } }));
  writeFileSync(join(root, "CHANGELOG.md"), changelog);
  git(root, "init", "--quiet");
  git(root, "add", ".");
  git(root, "commit", "--quiet", "-m", "all");
  return root;
}

const signing = { TAURI_SIGNING_PRIVATE_KEY: "key", TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" };

function refused(root, version, env = signing) {
  const { TAURI_SIGNING_PRIVATE_KEY: _, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: __, ...rest } = process.env;
  const { status, stderr } = spawnSync("bash", [join(root, "scripts/release.sh"), ...(version ? [version] : [])], { encoding: "utf8", env: { ...rest, ...env } });
  assert.equal(status, 1);
  return stderr;
}

test("a version is three numbers", () => {
  for (const version of [undefined, "1.2", "v1.2.0", "1.2.0-beta"]) assert.match(refused(repo(), version), /Usage/);
});

test("changes that aren't committed stop it", () => {
  const root = repo();
  writeFileSync(join(root, "new"), "");
  assert.match(refused(root, "1.2.0"), /aren't committed/);
});

test("the placeholder for the public key stops it", () => {
  const config = JSON.parse(readFileSync(new URL("../app/src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  const { pubkey } = config.plugins.updater;
  const placeholder = "PLACEHOLDER-FOR-THE-PUBLIC-KEY-OF-ISLND-UPDATES";
  assert.ok(pubkey === placeholder || !pubkey.startsWith("PLACEHOLDER"));
  assert.match(refused(repo({ pubkey: placeholder }), "1.2.0"), /has no public key yet/);
});

test("without the key to sign with it doesn't start", () => {
  assert.match(refused(repo(), "1.2.0", {}), /key to sign with/);
  assert.match(refused(repo(), "1.2.0", { TAURI_SIGNING_PRIVATE_KEY: "key" }), /key to sign with/);
});

test("the version needs a section with a date and words in the changelog", () => {
  assert.match(refused(repo(), "1.3.0"), /no section for 1\.3\.0/);
  assert.match(refused(repo({ changelog: "## 1.2.0 (unreleased)\n\n- New.\n" }), "1.2.0"), /no date/);
  assert.match(refused(repo({ changelog: "## 1.2.0 (2027-01-02)\n\n## 1.1.0 (2027-01-01)\n\n- Old.\n" }), "1.2.0"), /says nothing/);
});

test("it only prints how to publish", () => {
  const text = readFileSync(script, "utf8");
  const [code, printed] = text.split(/^cat <<EOF$/m);
  assert.match(printed, /^gh release create/m);
  assert.doesNotMatch(code, /\bgh \w|git (push|tag|commit|add)/);
});

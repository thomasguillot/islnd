import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("release.sh", import.meta.url));
const git = (root, ...args) =>
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", ...args], { cwd: root });

function repo({ macos = "26.0", pubkey = "a key", changelog = "## 1.2.0 (2027-01-02)\n\n- New.\n" } = {}) {
  const root = mkdtempSync(join(tmpdir(), "release-"));
  mkdirSync(join(root, "scripts"));
  mkdirSync(join(root, "app/src-tauri"), { recursive: true });
  cpSync(script, join(root, "scripts/release.sh"));
  writeFileSync(
    join(root, "scripts/build-app.sh"),
    `#!/bin/bash\n# <key>LSMinimumSystemVersion</key><string>${macos}</string>\ntouch "$STARTED"\nsleep 1\n`,
    { mode: 0o755 },
  );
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

test("a macOS that the app doesn't require stops it before anything runs", () => {
  const says = (macos) => `## 1.2.0 (2027-01-02)\n\n- Requires macOS ${macos} (Tahoe) or later.\n`;
  for (const [macos, said] of [["13.0", "26"], ["26.2", "26"], ["26.0", "26.2"]]) {
    assert.match(refused(repo({ macos, changelog: says(said) }), "1.2.0"), new RegExp(`requires macOS ${said}, but the app requires ${macos}`));
  }
});

for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
  test(`${signal} puts the version back`, async () => {
    const root = repo({ changelog: "## 1.2.0 (2027-01-02)\n\n- Requires macOS 26 (Tahoe) or later.\n" });
    const outside = mkdtempSync(join(tmpdir(), "release-tools-"));
    for (const tool of ["cargo", "pnpm"]) writeFileSync(join(outside, tool), "#!/bin/sh\nexit 0\n", { mode: 0o755 });
    writeFileSync(join(root, "scripts/check-update.sh"), "#!/bin/sh\nexit 0\n", { mode: 0o755 });
    writeFileSync(join(root, "app/src-tauri/tauri.conf.json"), JSON.stringify({ version: "1.0.0", plugins: { updater: { pubkey: "a key" } } }, null, 2));
    writeFileSync(join(root, "app/package.json"), JSON.stringify({ name: "app", version: "1.0.0" }, null, 2));
    writeFileSync(join(root, "Cargo.toml"), '[workspace.package]\nversion = "1.0.0"\n');
    writeFileSync(join(root, "Cargo.lock"), "");
    git(root, "add", ".");
    git(root, "commit", "--quiet", "-m", "more");
    const started = join(outside, "started");
    const env = { ...process.env, ...signing, STARTED: started, PATH: `${outside}:${process.env.PATH}` };
    const release = spawn("bash", [join(root, "scripts/release.sh"), "1.2.0"], { env, stdio: "ignore" });
    const ended = once(release, "exit");
    for (let tries = 0; !existsSync(started); tries += 1) {
      assert.ok(tries < 200, "the build never started");
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    assert.match(readFileSync(join(root, "Cargo.toml"), "utf8"), /1\.2\.0/);
    release.kill(signal);
    assert.deepEqual(await ended, [130, null]);
    assert.equal(String(git(root, "status", "--porcelain")), "");
    assert.match(readFileSync(join(root, "Cargo.toml"), "utf8"), /1\.0\.0/);
  });
}

test("it only prints how to publish", () => {
  const text = readFileSync(script, "utf8");
  const [code, printed] = text.split(/^cat <<EOF$/m);
  assert.match(printed, /^gh release create/m);
  assert.doesNotMatch(code, /\bgh \w|git (push|tag|commit|add)/);
});

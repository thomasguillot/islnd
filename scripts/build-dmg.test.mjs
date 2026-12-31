import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { appendFileSync, copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, readlinkSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir, userInfo } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import * as layout from "./disk-layout.mjs";

const script = fileURLToPath(new URL("build-dmg.sh", import.meta.url));
const run = (...args) => spawnSync("bash", [script, ...args], { encoding: "utf8" });

function bundle(id = "com.thomasguillot.islnd") {
  const app = join(mkdtempSync(join(tmpdir(), "build-dmg-")), "islnd.app");
  mkdirSync(join(app, "Contents/MacOS"), { recursive: true });
  copyFileSync("/usr/bin/true", join(app, "Contents/MacOS/islnd"));
  writeFileSync(
    join(app, "Contents/Info.plist"),
    `<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>${id}</string><key>CFBundleExecutable</key><string>islnd</string></dict></plist>`,
  );
  execFileSync("codesign", ["--force", "--sign", "-", app], { stdio: "ignore" });
  return app;
}

const work = realpathSync(mkdtempSync(join(tmpdir(), "build-dmg-")));
const disk = join(work, "islnd.dmg");
const at = join(work, "at");

before(() => {
  const { status, stderr } = run(bundle(), disk);
  assert.equal(status, 0, stderr);
  execFileSync("hdiutil", ["attach", "-quiet", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint", at, disk]);
});

after(() => {
  if (existsSync(join(at, ".DS_Store"))) execFileSync("hdiutil", ["detach", "-quiet", "-force", at]);
  rmSync(work, { recursive: true });
});

/** The data of a record, which is behind the file's name, the record's code and "blob". */
function record(file, code) {
  const bytes = readFileSync(join(at, ".DS_Store"));
  const length = Buffer.alloc(4);
  length.writeUInt32BE(file.length);
  const start = Buffer.concat([length, Buffer.from(file, "utf16le").swap16(), Buffer.from(`${code}blob`)]);
  const from = bytes.indexOf(start) + start.length;
  assert.ok(from >= start.length, `${file} has no ${code}`);
  return bytes.subarray(from + 4, from + 4 + bytes.readUInt32BE(from));
}

const settings = (code) => {
  const file = join(work, `${code}.plist`);
  writeFileSync(file, record(".", code));
  return { file, value: (key) => execFileSync("plutil", ["-extract", key, "raw", "-o", "-", file], { encoding: "utf8" }).trim() };
};

test("the disk image holds the app, a link to Applications and what the window needs, and nothing else", () => {
  assert.deepEqual(readdirSync(at).sort(), [".DS_Store", ".VolumeIcon.icns", ".background.tiff", "Applications", "islnd.app"]);
  assert.ok(lstatSync(join(at, "Applications")).isSymbolicLink());
  assert.equal(readlinkSync(join(at, "Applications")), "/Applications");
  assert.deepEqual(readFileSync(join(at, ".background.tiff")), readFileSync(new URL("../assets/disk.tiff", import.meta.url)));
  execFileSync("codesign", ["--verify", "--deep", "--strict", join(at, "islnd.app")]);
});

test("the disk image is compressed and can't be written to", () => {
  assert.match(execFileSync("hdiutil", ["imageinfo", disk], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }), /^Format: UDZO$/m);
  assert.throws(() => writeFileSync(join(at, "new"), ""), { code: "EROFS" });
});

test("the icons are where the picture has their islands", () => {
  const place = (file) => [0, 4].map((offset) => record(file, "Iloc").readUInt32BE(offset));
  assert.deepEqual(place("islnd.app"), layout.app);
  assert.deepEqual(place("Applications"), layout.applications);
  for (const hidden of [".background.tiff", ".VolumeIcon.icns"]) assert.ok(place(hidden)[1] > layout.picture.height + layout.icon / 2);
});

test("the window is as big as the picture, with nothing around it", () => {
  const { value } = settings("bwsp");
  assert.match(value("WindowBounds"), new RegExp(`\\{${layout.picture.width}, ${layout.picture.height}\\}\\}$`));
  for (const part of ["ShowToolbar", "ShowSidebar", "ShowStatusBar", "ShowPathbar", "ShowTabView"]) assert.equal(value(part), "false");
});

test("macOS finds the picture through the alias in the window's settings", () => {
  const { file, value } = settings("icvp");
  assert.equal(Number(value("iconSize")), layout.icon);
  assert.equal(Number(value("textSize")), layout.text);
  assert.equal(value("backgroundType"), "2");
  const found = execFileSync(
    "osascript",
    [
      "-l",
      "JavaScript",
      "-e",
      `ObjC.import("Foundation");
      ObjC.bindFunction("CFURLCreateBookmarkDataFromAliasRecord", ["id", ["id", "id"]]);
      function run([file]) {
        const alias = $.NSDictionary.dictionaryWithContentsOfFile(file).objectForKey("backgroundImageAlias");
        const bookmark = $.CFURLCreateBookmarkDataFromAliasRecord($(), alias);
        const withoutMounting = 1 << 9;
        return $.NSURL.URLByResolvingBookmarkDataOptionsRelativeToURLBookmarkDataIsStaleError(bookmark, withoutMounting, $(), Ref(), Ref()).path.js;
      }`,
      file,
    ],
    { encoding: "utf8" },
  );
  assert.equal(realpathSync(found.trim()), join(at, ".background.tiff"));
});

test("the window's settings don't say who built it, or where", () => {
  const bytes = readFileSync(join(at, ".DS_Store"));
  for (const word of [userInfo().username, "/private", "/var/folders", "/Users/", "build-dmg"]) assert.ok(!bytes.includes(word), word);
});

test("only islnd goes in, and a file that is there stays", () => {
  const out = join(work, "other.dmg");
  assert.match(run(bundle("com.example.other"), out).stderr, /isn't islnd/);
  assert.match(run(bundle()).stderr, /Usage/);
  writeFileSync(out, "mine");
  assert.match(run(bundle(), out).stderr, /exists/);
  assert.equal(readFileSync(out, "utf8"), "mine");
});

test("an app whose signature doesn't hold leaves no disk image", () => {
  const app = bundle();
  appendFileSync(join(app, "Contents/Info.plist"), "<!-- changed -->");
  const out = join(work, "broken.dmg");
  assert.notEqual(run(app, out).status, 0);
  assert.ok(!existsSync(out));
});

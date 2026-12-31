import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

const root = fileURLToPath(new URL("..", import.meta.url));
const files = (folder: string) =>
  readdirSync(folder, { recursive: true, encoding: "utf8" }).filter((name) => /\.tsx?$/.test(name)).sort();
const patch = (folder: string, ...how: string[]) =>
  execFileSync("patch", ["--strip=1", "--silent", ...how, "--input", join(root, "kit.patch")], { cwd: folder });

test("kit.patch is all that was changed: without it the files are the author's, and it applies to those", () => {
  const folder = mkdtempSync(join(tmpdir(), "kit-"));
  try {
    cpSync(join(root, "kit"), folder, { recursive: true });
    patch(folder, "--reverse");
    const sums = files(folder).map((name) => `${createHash("sha256").update(readFileSync(join(folder, name))).digest("hex")}  ${name}`);
    expect(sums).toEqual(readFileSync(join(root, "kit.sha256"), "utf8").trim().split("\n"));
    patch(folder);
    for (const name of files(folder)) {
      expect(readFileSync(join(folder, name), "utf8") === readFileSync(join(root, "kit", name), "utf8"), name).toBe(true);
    }
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});

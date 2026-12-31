import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { topics } from "@islnd/help";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { links, site } from "../site";

const root = join(import.meta.dirname, "../..");
const out = mkdtempSync(join(root, "node_modules/.llms-"));
const built = (path: string) => readFileSync(join(out, path), "utf8");

beforeAll(() => {
  execFileSync("pnpm", ["exec", "astro", "build", "--outDir", out], {
    cwd: root,
    env: { ...process.env, NODE_ENV: "production" },
    stdio: "pipe",
  });
}, 120_000);

afterAll(() => rmSync(out, { recursive: true, force: true }));

describe.each(["llms.txt", "llms-full.txt"])("%s", (name) => {
  const addresses = () => [...built(name).matchAll(/\]\(([^)]+)\)/g)].map(([, address]) => address!);

  it("starts with the name and the summary, without em dashes", () => {
    expect(built(name).startsWith(`# ${site.title}\n\n> ${site.description}\n\n`)).toBe(true);
    expect(built(name)).not.toContain("\u2014");
  });

  it("links only to pages of the site and to the repository", () => {
    expect(addresses().length).toBeGreaterThan(0);
    for (const address of addresses()) {
      if (!address.startsWith(site.url)) {
        expect(Object.values(links)).toContain(address);
        continue;
      }
      const [path, id] = address.slice(site.url.length).split("#");
      const file = path!.endsWith("/") ? `${path}index.html` : path!;
      expect(existsSync(join(out, file)), address).toBe(true);
      if (id) expect(built(file), address).toContain(`id="${id}"`);
    }
  });
});

it("has every answer of the help in llms-full.txt", () => {
  const answers = built("llms-full.txt").replaceAll("*", "");
  for (const { answer } of topics.flatMap((topic) => topic.questions)) {
    expect(answers).toContain(answer.replaceAll("*", "").replaceAll("\u00a0", " "));
  }
});

it("keeps the names of buttons in bold", () => {
  expect(built("llms-full.txt")).toContain("**New app**");
});

it("links to files that the repository has", () => {
  expect(existsSync(join(root, "../LICENSE"))).toBe(true);
  expect(readFileSync(join(root, "../README.md"), "utf8")).toMatch(/^### Build$/m);
});

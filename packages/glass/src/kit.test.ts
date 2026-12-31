import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";
import { GLASS_CSS, POPUP_CSS } from "./kit.js";

const read = (name: string) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");

test.each([
  ["kit.css", "tailwind.css"],
  ["kit-page.css", "tailwind-page.css"],
])("%s is what Tailwind makes of the kit", (output, input) => {
  const folder = fileURLToPath(new URL("..", import.meta.url));
  const args = ["--input", input, "--output", "-"];
  const built = execFileSync("node_modules/.bin/tailwindcss", args, { cwd: folder, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  expect(read(output).trim()).toBe(built.trim());
}, 20_000);

test("the rules the kit would add while it runs are in the stylesheets, as islnd's policy refuses added ones", async () => {
  await expect(`${GLASS_CSS.trim()}\n`).toMatchFileSnapshot("../kit-runtime.css");
  await expect(`${POPUP_CSS.trim()}\n`).toMatchFileSnapshot("../kit-popup.css");
  expect(read("glass.css")).toMatch(/^@import "\.\/kit\.css";\n@import "\.\/kit-runtime\.css";\n@import "\.\/kit-popup\.css";/);
  expect(read("page.css")).toMatch(/^@import "\.\/kit-page\.css";\n@import "\.\/kit-runtime\.css";/);
});

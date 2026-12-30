import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";
import { GLASS_CSS, POPUP_CSS } from "./kit.js";

const read = (name: string) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");

test("the stylesheet is what Tailwind makes of the kit", () => {
  const folder = fileURLToPath(new URL("..", import.meta.url));
  const args = ["--input", "tailwind.css", "--output", "-"];
  const built = execFileSync("node_modules/.bin/tailwindcss", args, { cwd: folder, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  expect(read("kit.css").trim()).toBe(built.trim());
}, 20_000);

test("the rules the kit would add while it runs are in the stylesheet, as islnd's policy refuses added ones", async () => {
  await expect([GLASS_CSS, POPUP_CSS].map((css) => css.trim()).join("\n") + "\n").toMatchFileSnapshot("../kit-runtime.css");
  expect(read("glass.css")).toMatch(/^@import "\.\/kit\.css";\n@import "\.\/kit-runtime\.css";/);
});

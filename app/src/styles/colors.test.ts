import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "vitest";

const files = readdirSync(import.meta.dirname).filter((name) => name.endsWith(".css"));
const sheets = files.map((name) => [name, readFileSync(join(import.meta.dirname, name), "utf8")] as const);

// The contrast of these is checked for text. The rest are for shapes, which need less.
const forText = ["ink", "sub", "glass-bad", "on-ink", "on-accent"];
const allowed = new RegExp(`^(?:inherit|currentColor|var\\(--(?:${forText.join("|")})\\))$`);

test.each(sheets)("%s sets text only in colors made for it", (_, css) => {
  for (const [, color] of css.matchAll(/(?<![\w-])color:\s*([^;]+);/g)) expect(color).toMatch(allowed);
});

test.each(sheets)("%s takes grounds and lines from the tokens", (_, css) => {
  for (const [, value] of css.matchAll(/(?<![\w-])(?:background|border|outline|fill)(?:-color)?:\s*([^;]+);/g)) {
    expect(value).not.toMatch(/#[\da-f]{3}|rgb|hsl|oklch|\b(?:white|black)\b/i);
  }
});

test.each(sheets)("%s dims what is disabled by the checked amount", (_, css) => {
  for (const [, body] of css.matchAll(/disabled[^{]*\{([^}]*)\}/g)) {
    for (const [, opacity] of body!.matchAll(/opacity:\s*([^;]+);/g)) expect(opacity).toBe("var(--faded)");
  }
});

import { alternatives, compounds, without } from "./words.mjs";

/**
 * A text that every address a pattern fits contains, one for each of the pattern's alternatives.
 * Looking for these first spares a page from hundreds of patterns that can't fit.
 */
export function hints(pattern) {
  const runs = [[""]];
  let depth = 0;
  const end = () => runs.at(-1).push("");
  for (let at = 0; at < pattern.length; at++) {
    const letter = pattern[at];
    if (letter === "\\") {
      at++;
      if (/[a-z0-9]/i.test(pattern[at])) end();
      else if (depth === 0) add(pattern[at], pattern[at + 1]);
    } else if (letter === "[") {
      while (pattern[++at] !== "]") if (pattern[at] === "\\") at++;
      end();
    } else if (letter === "(" || letter === ")") {
      depth += letter === "(" ? 1 : -1;
      end();
    } else if (depth > 0) continue;
    else if (letter === "|") runs.push([""]);
    else if (/[.^$*+?{]/.test(letter)) {
      end();
      if (letter === "{") while (pattern[at] !== "}") at++;
    } else add(letter, pattern[at + 1]);
  }
  function add(letter, next) {
    if (/[?*{]/.test(next ?? "")) return end();
    runs.at(-1)[runs.at(-1).length - 1] += letter;
  }
  // Every address has the start in it.
  const worth = (part) => part.replace(/^https?(:\/\/)?/, "").length;
  return runs.map((run) => run.reduce((best, one) => (worth(one) > worth(best) ? one : best), run[0]));
}

/** An ID or class without which this selector fits nothing, or null. IDs are the quicker to look for. */
function mark(selector) {
  if (selector.startsWith("xpath/")) return null;
  const parts = compounds(without(selector, ["not", "has", "is", "where"]))
    .map((part) => part.replace(/\[[^\]]*\]?/g, ""))
    .flatMap((part) => part.match(/[#.](?:[\w-]|[^\x00-\x7f])+(?![\\\w-])/g) ?? []);
  return parts.find((part) => part.startsWith("#")) ?? parts.at(-1) ?? null;
}

/** The IDs and classes one of which a page has to hold for these steps to succeed, or null. */
export function marks(steps) {
  const all = steps.map((step) => {
    if (step.negated || step.optional) return null;
    if (step.any) {
      const each = step.any.map((one) => marks([one]));
      return each.includes(null) ? null : each.flat();
    }
    const selector = step.exists ?? step.waitFor ?? (step.check === "none" ? null : (step.visible ?? step.waitForVisible));
    if (!selector) return null;
    const each = alternatives(Array.isArray(selector) ? selector[0] : selector).map(mark);
    return each.includes(null) ? null : [...new Set(each)];
  });
  const count = (names) => names.filter((name) => name.startsWith(".")).length;
  return all.filter(Boolean).sort((a, b) => count(a) - count(b))[0] ?? null;
}

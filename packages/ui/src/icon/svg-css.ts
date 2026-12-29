import { PictureError } from "./picture-error";

export type Declaration = { property: string; value: string };

const mostRules = 20;

const unsupported = () => new PictureError("unsupported");

function skipString(css: string, start: number): number {
  const end = css.indexOf(css[start]!, start + 1);
  if (end === -1 || css.slice(start, end).includes("\n")) throw unsupported();
  return end;
}

function skipAddress(css: string, start: number): number {
  const end = css.indexOf(")", start);
  if (end === -1 || /["'(){}\s]|\/\*/.test(css.slice(start, end))) throw unsupported();
  return end;
}

// Reads strings, addresses, brackets and comments as CSS does, so none of them can hide a rule.
function tokens(css: string): string[] {
  if (css.includes("\\")) throw unsupported();
  const found: string[] = [];
  let text = "";
  const closers: string[] = [];
  for (let at = 0; at < css.length; at += 1) {
    const letter = css[at]!;
    if (css.startsWith("/*", at)) {
      const end = css.indexOf("*/", at + 2);
      if (end === -1) break;
      at = end + 1;
    } else if (letter === '"' || letter === "'") {
      const end = skipString(css, at);
      text += css.slice(at, end + 1);
      at = end;
    } else if (letter === "(" && css.slice(at - 3, at).toLowerCase() === "url" && !/^\(\s*["']/.test(css.slice(at, at + 64))) {
      const inside = at + 1 + css.slice(at + 1).search(/\S/);
      const end = skipAddress(css, inside);
      text += css.slice(at, end + 1);
      at = end;
    } else if ("{};".includes(letter)) {
      if (closers.length > 0) throw unsupported();
      found.push(check(text), letter);
      text = "";
    } else {
      if (letter === "(") closers.push(")");
      if (letter === "[") closers.push("]");
      if (")]".includes(letter) && closers.pop() !== letter) throw unsupported();
      text += letter;
    }
  }
  if (closers.length > 0) throw unsupported();
  found.push(check(text), "");
  return found;
}

function check(text: string): string {
  if (/@import|-shadow|(?<![-\w])(?:path|polygon|shape)\(/i.test(text)) throw unsupported();
  return text;
}

function declaration(text: string): Declaration | undefined {
  const colon = text.indexOf(":");
  if (colon === -1) return undefined;
  const property = text.slice(0, colon).trim().toLowerCase().replace(/^-webkit-/, "");
  const value = text.slice(colon + 1).trim();
  if (property.startsWith("--") && /url\(/i.test(value)) throw unsupported();
  return { property, value };
}

export function readStyle(style: string): Declaration[] {
  const parts = tokens(style);
  if (parts.includes("{") || parts.includes("}")) throw unsupported();
  return parts.flatMap((part) => declaration(part) ?? []);
}

const setsMuch = (property: string) => /^(?:mask|clip-path|fill$|stroke$|stroke-dasharray$)/.test(property);

// Rules that can matter for the cost must name plain classes, so it is known which elements they reach.
export function readSheet(css: string): Map<string, Declaration[]> {
  const classes = new Map<string, Declaration[]>();
  const parts = tokens(css);
  let selector = "";
  for (let at = 0; at < parts.length; at += 2) {
    const text = parts[at]!;
    const mark = parts[at + 1]!;
    if (mark === "{") {
      selector = text.trim();
      continue;
    }
    const found = declaration(text);
    if (found) {
      if (found.property.endsWith("filter")) throw unsupported();
      const isPlainPaint = /^(?:fill|stroke)$/.test(found.property) && !/url\(/i.test(found.value);
      if (setsMuch(found.property) && !isPlainPaint && !/^(?:none|0)$/.test(found.value)) {
        for (const name of selector.split(",")) {
          if (!/^\.[\w-]+$/.test(name.trim())) throw unsupported();
          const known = classes.get(name.trim().slice(1));
          if (known && known.length === mostRules) throw unsupported();
          if (known) known.push(found);
          else classes.set(name.trim().slice(1), [found]);
        }
      }
    }
    if (mark === "}") selector = "";
  }
  return classes;
}

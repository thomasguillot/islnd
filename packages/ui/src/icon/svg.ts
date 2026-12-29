import { PictureError } from "./picture-error";

export type Size = { width: number; height: number };

type Tag = { name: string; attributes: Map<string, string>; isClosed: boolean; end: number };
type Open = { name: string; ids: string[]; elements: number; uses: number };
type Target = { elements: number; uses: number };

const mostElements = 20_000;
const longestDoctype = 4096;
const readableEncodings = ["utf-8", "us-ascii", "ascii", "iso-8859-1", "windows-1252"];

const unreadable = () => new PictureError("unreadable");
const unsupported = () => new PictureError("unsupported");

function after(markup: string, text: string, from: number): number {
  const found = markup.indexOf(text, from);
  if (found === -1) throw unreadable();
  return found + text.length;
}

function skipDoctype(markup: string, start: number): number {
  const text = markup.slice(start, start + longestDoctype);
  let isInside = false;
  for (let at = 2; at < text.length; at += 1) {
    const letter = text[at]!;
    if (letter === '"' || letter === "'") {
      const end = after(text, letter, at + 1);
      // An entity could bring in elements or references that the count never sees.
      if (isInside && /[<&%]/.test(text.slice(at, end))) throw unsupported();
      at = end - 1;
    } else if (letter === "%" || text.startsWith("<!--", at) || text.startsWith("<?", at)) {
      throw unsupported();
    } else if (letter === "[") {
      isInside = true;
    } else if (letter === "]") {
      isInside = false;
    } else if (letter === ">" && !isInside) {
      return start + at + 1;
    }
  }
  throw unreadable();
}

const word = /[^\s=/><"']+/y;
const space = /\s*/y;

function match(pattern: RegExp, markup: string, at: number): string {
  pattern.lastIndex = at;
  return pattern.exec(markup)?.[0] ?? "";
}

function readTag(markup: string, start: number): Tag {
  const name = match(word, markup, start + 1);
  if (name === "") throw unreadable();
  const attributes = new Map<string, string>();
  let at = start + 1 + name.length;
  while (true) {
    at += match(space, markup, at).length;
    if (markup[at] === ">") return { name, attributes, isClosed: false, end: at + 1 };
    if (markup.startsWith("/>", at)) return { name, attributes, isClosed: true, end: at + 2 };
    const key = match(word, markup, at);
    at += key.length;
    at += match(space, markup, at).length;
    if (key === "" || markup[at] !== "=") throw unreadable();
    at += 1;
    at += match(space, markup, at).length;
    const quote = markup[at];
    if (quote !== '"' && quote !== "'") throw unreadable();
    const end = after(markup, quote, at + 1);
    attributes.set(key, markup.slice(at + 1, end - 1));
    at = end;
  }
}

const localName = (name: string) => name.slice(name.lastIndexOf(":") + 1);

function valuesOf(tag: Tag, wanted: string): string[] {
  return [...tag.attributes].filter(([name]) => localName(name) === wanted).map(([, value]) => value.trim());
}

function sizeOf({ attributes }: Tag): Size {
  const box = attributes.get("viewBox");
  const sides = box?.trim().split(/[\s,]+/).map(Number);
  if (sides && !(sides.length === 4 && sides.every(Number.isFinite) && sides[2]! > 0 && sides[3]! > 0)) {
    throw unreadable();
  }
  const length = (name: string) => {
    const text = attributes.get(name)?.trim().replace(/px$/, "") ?? "";
    return text.length < 20 && /^[\d.]+$/.test(text) ? Number(text) : NaN;
  };
  const size = { width: length("width"), height: length("height") };
  if (size.width > 0 && size.height > 0) return size;
  if (!sides) throw unsupported();
  return { width: sides[2]!, height: sides[3]! };
}

function checkEncoding(declaration: string) {
  const encoding = /\sencoding\s*=\s*["']([^"']*)/.exec(declaration.slice(0, 200))?.[1];
  if (encoding !== undefined && !readableEncodings.includes(encoding.toLowerCase())) throw unreadable();
}

export function inspectSvg(markup: string): Size {
  if (markup.toLowerCase().includes("data:image/svg")) throw unsupported();
  const open: Open[] = [];
  const targets = new Map<string, Target>();
  const references: string[] = [];
  let size: Size | undefined;
  let elements = 0;
  let uses = 0;

  const close = ({ ids, elements: before, uses: usesBefore }: Open) => {
    for (const id of ids) {
      const known = targets.get(id) ?? { elements: 0, uses: 0 };
      targets.set(id, {
        elements: Math.max(known.elements, elements - before),
        uses: Math.max(known.uses, uses - usesBefore),
      });
    }
  };

  let at = markup.indexOf("<");
  while (at !== -1) {
    if (markup.startsWith("<!--", at)) {
      at = after(markup, "-->", at + 4);
    } else if (markup.startsWith("<![CDATA[", at)) {
      at = after(markup, "]]>", at);
    } else if (markup.startsWith("<!", at)) {
      if (size) throw unreadable();
      at = skipDoctype(markup, at);
    } else if (markup.startsWith("<?", at)) {
      const end = after(markup, "?>", at);
      checkEncoding(markup.slice(at, end));
      at = end;
    } else if (markup.startsWith("</", at)) {
      const end = after(markup, ">", at);
      const closed = open.pop();
      if (closed?.name !== markup.slice(at + 2, end - 1).trimEnd()) throw unreadable();
      close(closed);
      at = end;
    } else {
      const tag = readTag(markup, at);
      const kind = localName(tag.name);
      const ids = valuesOf(tag, "id");
      if (!size) {
        if (kind !== "svg") throw unreadable();
        size = sizeOf(tag);
      } else if (open.length === 0) {
        throw unreadable();
      }
      if (ids.some((id) => id.includes("&"))) throw unsupported();
      const links = valuesOf(tag, "href");
      if (links.some((link) => link.slice(0, 64).includes("&"))) throw unsupported();
      const element = { name: tag.name, ids, elements, uses };
      elements += 1;
      if (elements > mostElements) throw new PictureError("too-large");
      if (kind === "marker") throw unsupported();
      if (kind === "use") {
        uses += 1;
        if (links.some((link) => /[&%]/.test(link))) throw unsupported();
        references.push(...links.filter((link) => link.startsWith("#")).map((link) => link.slice(1)));
      }
      if (tag.isClosed) close(element);
      else open.push(element);
      at = tag.end;
    }
    at = markup.indexOf("<", at);
  }
  if (!size || open.length > 0) throw unreadable();

  for (const id of references) {
    const target = targets.get(id);
    if (!target) continue;
    if (target.uses > 0) throw unsupported();
    elements += target.elements;
  }
  if (elements > mostElements) throw new PictureError("too-large");
  return size;
}

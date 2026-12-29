import { PictureError } from "./picture-error";

export type Tally = { characters: number; elements: number; measured: number };
export type SvgElement = {
  name: string;
  kind: string;
  attributes: [name: string, value: string][];
  parent: number;
  end: number;
  letters: number;
};
export type SvgTree = { elements: SvgElement[]; css: string };

const mostElements = 20_000;
const longestDoctype = 4096;
const readableEncodings = ["utf-8", "us-ascii", "ascii", "iso-8859-1", "windows-1252"];
const entities: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };

const unreadable = () => new PictureError("unreadable");
const unsupported = () => new PictureError("unsupported");

export function decode(text: string): string {
  if (!text.includes("&")) return text;
  return text.replace(/&(?:(amp|lt|gt|quot|apos);)?/g, (_, name?: string) => {
    if (name === undefined) throw unsupported();
    return entities[name]!;
  });
}

const localName = (name: string) => name.slice(name.lastIndexOf(":") + 1);

function plainName(key: string): string {
  if (key.startsWith("xmlns:")) return "xmlns";
  return key.endsWith(":href") ? "href" : key;
}

function skipDoctype(markup: string, start: number): number {
  const text = markup.slice(start, start + longestDoctype);
  let isInside = false;
  for (let at = 2; at < text.length; at += 1) {
    const letter = text[at]!;
    if (letter === '"' || letter === "'") {
      const end = text.indexOf(letter, at + 1) + 1;
      if (end === 0) throw unreadable();
      // An entity could bring in elements or references that the count never sees.
      if (isInside && /[<&%]/.test(text.slice(at, end))) throw unsupported();
      at = end - 1;
    } else if (isInside && letter === "<" && !text.startsWith("<!ENTITY", at)) {
      throw unsupported();
    } else if (letter === "%") {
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

function checkEncoding(declaration: string) {
  const encoding = /\sencoding\s*=\s*["']([^"']*)/.exec(declaration.slice(0, 200))?.[1];
  if (encoding !== undefined && !readableEncodings.includes(encoding.toLowerCase())) throw unreadable();
}

export function parseSvg(markup: string, tally: Tally): SvgTree {
  const elements: SvgElement[] = [];
  const open: number[] = [];
  const styles: string[] = [];
  let at = 0;

  const goTo = (next: number) => {
    tally.characters += next - at;
    at = next;
  };
  const after = (text: string, from: number): number => {
    const found = markup.indexOf(text, from);
    if (found === -1) {
      tally.characters += markup.length - at;
      throw unreadable();
    }
    return found + text.length;
  };
  const skipSpace = () => goTo(at + match(space, markup, at).length);

  const readTag = () => {
    const name = match(word, markup, at + 1);
    if (name === "") throw unreadable();
    tally.elements += 1;
    if (elements.length === mostElements) throw new PictureError("too-large");
    goTo(at + 1 + name.length);
    const attributes: SvgElement["attributes"] = [];
    const keys = new Set<string>();
    while (true) {
      skipSpace();
      const isClosed = markup.startsWith("/>", at);
      if (isClosed || markup[at] === ">") {
        goTo(at + (isClosed ? 2 : 1));
        const index = elements.length;
        elements.push({ name, kind: localName(name), attributes, parent: open.at(-1) ?? -1, end: index + 1, letters: 0 });
        if (!isClosed) open.push(index);
        return;
      }
      const key = match(word, markup, at);
      goTo(at + key.length);
      skipSpace();
      if (key === "" || markup[at] !== "=") throw unreadable();
      goTo(at + 1);
      skipSpace();
      const quote = markup[at];
      if (quote !== '"' && quote !== "'") throw unreadable();
      const end = after(quote, at + 1);
      if (keys.has(key)) throw unreadable();
      keys.add(key);
      attributes.push([plainName(key), markup.slice(at + 1, end - 1).trim()]);
      goTo(end);
    }
  };

  const readText = (text: string, isRaw: boolean) => {
    const parent = elements[open.at(-1) ?? -1];
    if (parent?.kind === "style") styles.push(isRaw ? text : decode(text));
    else if (parent) parent.letters += text.length;
  };

  while (true) {
    const next = markup.indexOf("<", at);
    const start = next === -1 ? markup.length : next;
    if (start > at) readText(markup.slice(at, start), false);
    goTo(start);
    if (next === -1) break;
    if (markup.startsWith("<!--", at)) {
      goTo(after("-->", at + 4));
    } else if (markup.startsWith("<![CDATA[", at)) {
      const end = after("]]>", at);
      readText(markup.slice(at + 9, end - 3), true);
      goTo(end);
    } else if (markup.startsWith("<!", at)) {
      if (elements.length > 0) throw unreadable();
      goTo(skipDoctype(markup, at));
    } else if (markup.startsWith("<?", at)) {
      const end = after("?>", at);
      if (markup.startsWith("<?xml-stylesheet", at)) throw unsupported();
      checkEncoding(markup.slice(at, end));
      goTo(end);
    } else if (markup.startsWith("</", at)) {
      const end = after(">", at);
      const closed = elements[open.pop() ?? -1];
      if (closed?.name !== markup.slice(at + 2, end - 1).trimEnd()) throw unreadable();
      closed.end = elements.length;
      goTo(end);
    } else {
      if (elements.length > 0 && open.length === 0) throw unreadable();
      readTag();
    }
  }
  if (elements.length === 0 || open.length > 0) throw unreadable();
  return { elements, css: styles.join("") };
}

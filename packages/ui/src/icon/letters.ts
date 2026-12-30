import data from "../../data/letters.json";
import { readableHost } from "../address";

const outlines: Record<string, string> = data.outlines;

export const capHeight = data.capHeight;

export function findLetter(text: string): string | undefined {
  const [first = ""] = text.trim().normalize("NFC").toUpperCase();
  return Object.hasOwn(outlines, first) ? outlines[first] : undefined;
}

/** The first letter of a text that can be drawn, in upper case. */
export function letterIn(text: string): string | null {
  return [...text.normalize("NFC").toUpperCase()].find((letter) => findLetter(letter)) ?? null;
}

// The last part of a host says nothing about the app, and punycode would only give an X.
function hostLetter(host: string): string | null {
  const parts = readableHost(host).replace(/\.$/, "").split(".");
  const named = parts.length > 1 ? parts.slice(0, -1) : parts;
  return letterIn(named.filter((part) => !part.startsWith("xn--")).join("."));
}

/** The letter for an app that none was picked for: from its name, else its host, else A. */
export const letterOf = (name: string, host: string) => letterIn(name) ?? hostLetter(host) ?? "A";

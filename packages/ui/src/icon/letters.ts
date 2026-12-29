import data from "../../data/letters.json";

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

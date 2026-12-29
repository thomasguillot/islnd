import data from "../../data/letters.json";

const outlines: Record<string, string> = data.outlines;

export const capHeight = data.capHeight;

export function findLetter(text: string): string | undefined {
  const [first = ""] = text.trim().normalize("NFC").toUpperCase();
  return Object.hasOwn(outlines, first) ? outlines[first] : undefined;
}

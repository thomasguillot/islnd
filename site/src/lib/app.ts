import type { TileColor } from "@islnd/ui/palette";

export type App = { host: string; symbol: string; color: TileColor };
export type Chosen = { name: boolean; symbol: boolean; color: boolean };

export const demo = { host: "postcard.example", name: "Postcard", symbol: "envelope", color: "red" } as const;

const suggestedColors: TileColor[] = ["red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "graphite"];
const plainLetters: Record<string, string> = { ø: "O", œ: "O", æ: "A", ł: "L", đ: "D", þ: "T", ß: "S" };

export function readHost(text: string): string {
  const host = text.trim().toLowerCase().replace(/^[a-z]+:\/\//, "").split(/[/?#\s]/)[0] ?? "";
  return /^([a-z0-9-]+\.)+[a-z]{2,}$/.test(host) ? host : "";
}

export function suggestName(host: string): string {
  if (host === demo.host) return demo.name;
  const parts = host.split(".").filter((part) => part !== "www");
  const word = (parts.length > 1 ? parts.at(-2) : parts[0]) ?? "";
  return word.charAt(0).toUpperCase() + word.slice(1);
}

export function suggestColor(host: string): TileColor {
  const hash = [...host].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) >>> 0, 7);
  return suggestedColors[hash % suggestedColors.length]!;
}

export function firstLetter(text: string): string {
  const plain = text
    .normalize("NFD")
    .replace(/[øœæłđþß]/gi, (letter) => plainLetters[letter.toLowerCase()] ?? letter)
    .toUpperCase();
  return [...plain].find((letter) => /[A-Z0-9]/.test(letter)) ?? "";
}

export const appLetter = (name: string, host: string) => firstLetter(name) || firstLetter(host) || "A";

export function moveTo(app: App, chosen: Chosen, host: string): App {
  const isDemo = host === demo.host;
  return {
    host,
    symbol: chosen.symbol ? app.symbol : isDemo ? demo.symbol : "letter",
    color: chosen.color ? app.color : isDemo ? demo.color : suggestColor(host),
  };
}

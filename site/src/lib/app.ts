import { hostOf, readAddress } from "@islnd/ui/address";
import { letterIn } from "@islnd/ui/letters";
import type { TileColor } from "@islnd/ui/palette";
import { toUnicode } from "punycode/punycode.es6.js";

export type App = { host: string; symbol: string; color: TileColor };
export type Chosen = { name: boolean; symbol: boolean; color: boolean };

export const demo = { host: "postcard.example", name: "Postcard", symbol: "envelope", color: "red" } as const;

const suggestedColors: TileColor[] = ["red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "graphite"];
const longestName = 24;

function readable(host: string): string {
  try {
    return toUnicode(host);
  } catch {
    return host;
  }
}

export const readHost = (text: string) => (readAddress(text) ? readable(hostOf(text)) : "");

export function suggestName(host: string): string {
  if (host === demo.host) return demo.name;
  const parts = host.split(".").filter((part) => part !== "" && part !== "www");
  const isNumber = /^[\d.]+$/.test(host);
  const word = (isNumber ? host : parts.length > 1 ? parts.at(-2) : parts[0]) ?? "";
  const [first = "", ...rest] = [...word].slice(0, longestName);
  return first.toUpperCase() + rest.join("");
}

export function suggestColor(host: string): TileColor {
  const hash = [...host].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) >>> 0, 7);
  return suggestedColors[hash % suggestedColors.length]!;
}

export const appLetter = (name: string, host: string) => letterIn(name) ?? letterIn(host) ?? "A";

export function moveTo(app: App, chosen: Chosen, host: string): App {
  const isDemo = host === demo.host;
  return {
    host,
    symbol: chosen.symbol ? app.symbol : isDemo ? demo.symbol : "letter",
    color: chosen.color ? app.color : isDemo ? demo.color : suggestColor(host),
  };
}

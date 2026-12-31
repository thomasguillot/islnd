import { isCustomColor, letterIn, tileColors, type Color, type PreparedPicture, type TileColor } from "@islnd/ui";
import type { IconSet } from "../bindings";

/** How an icon was made, as far as it can be written down. Pictures are too large to keep. */
export type Design =
  | { kind: "symbol"; name: string; color: Color }
  /** `picked` is false for a letter that follows the name of the app. */
  | { kind: "letter"; letter: string; color: Color; picked: boolean }
  | ({ kind: "site" | "picture" } & Pick<PreparedPicture, "fit" | "tile">);

/** Reads back what was stored with an app of that name, without trusting it. */
export function readDesign(stored: unknown, appName: string): Design | null {
  if (typeof stored !== "object" || !stored) return null;
  const { kind, name, letter, color, picked, fit, tile } = stored as Record<string, unknown>;
  const isColor = tileColors.includes(color as TileColor) || isCustomColor(color);
  if (kind === "symbol" && typeof name === "string" && isColor) return { kind, name, color: color as Color };
  if (kind === "letter" && typeof letter === "string" && isColor) {
    // The first designs didn't say whether the letter was picked.
    const wasPicked = typeof picked === "boolean" ? picked : letter !== letterIn(appName);
    return { kind, letter, color: color as Color, picked: wasPicked };
  }
  if (kind === "site" || kind === "picture") {
    return { kind, fit: fit === "inset" ? "inset" : "fill", tile: tile === "graphite" ? "graphite" : "white" };
  }
  return null;
}

/** The set is kept along, to know when an icon has to be drawn again. */
export const storeDesign = (design: Design, set: IconSet) => ({ ...design, set });

export const drawnFor = (stored: Record<string, unknown> | null) => stored?.set;

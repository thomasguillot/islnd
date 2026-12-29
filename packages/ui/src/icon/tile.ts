import presetSymbols from "../../data/preset-symbols.json";
import { drawGlass } from "./glass";
import type { IconSet } from "./grid";
import { findLetter } from "./letters";
import type { TileColor } from "./palette";
import { readPicture } from "./picture";
import { drawPicture, type PictureLook } from "./picture-tile";
import { placeLetter, placeSymbol } from "./placement";
import { measure } from "./shape";

export type IconSpec =
  | { kind: "symbol"; path: string; color: TileColor }
  | { kind: "letter"; letter: string; color: TileColor }
  | ({ kind: "picture"; dataUrl: string } & PictureLook);

const isOutline = /^M[\d\s.,a-zA-Z-]+$/;

export function tileSvg(spec: IconSpec, set: IconSet, pixels: number): string {
  if (spec.kind === "picture") {
    return drawPicture(readPicture(spec.dataUrl), spec, set, pixels);
  }
  const letter = spec.kind === "letter" ? findLetter(spec.letter) : undefined;
  if (letter) {
    return drawGlass({ path: letter, at: placeLetter(measure(letter), pixels) }, spec.color, set, pixels);
  }
  const path = spec.kind === "symbol" && isOutline.test(spec.path) ? spec.path : presetSymbols.globe;
  return drawGlass({ path, at: placeSymbol(measure(path), pixels) }, spec.color, set, pixels);
}

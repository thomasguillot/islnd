import { PictureError } from "./picture-error";
import type { Size } from "./raster";
import { checkCost } from "./svg-cost";
import { attribute, number, readItems } from "./svg-items";
import { parseSvg, type SvgElement, type Tally } from "./svg-parse";

const unreadable = () => new PictureError("unreadable");
const unsupported = () => new PictureError("unsupported");

function sizeOf(root: SvgElement): { size: Size; box: Size } {
  const viewBox = attribute(root, "viewBox");
  const sides = viewBox?.split(/[\s,]+/).map(number);
  if (sides && !(sides.length === 4 && !sides.some(Number.isNaN) && sides[2]! > 0 && sides[3]! > 0)) {
    throw unreadable();
  }
  const own = {
    width: number(attribute(root, "width")?.replace(/px$/, "")),
    height: number(attribute(root, "height")?.replace(/px$/, "")),
  };
  const box = sides && { width: sides[2]!, height: sides[3]! };
  if (own.width > 0 && own.height > 0) return { size: own, box: box ?? own };
  if (!box) throw unsupported();
  return { size: box, box };
}

export function inspectSvg(markup: string, tally: Tally = { characters: 0, elements: 0, measured: 0 }): Size {
  if (markup.toLowerCase().includes("data:image/svg")) throw unsupported();
  const tree = parseSvg(markup, tally);
  const root = tree.elements[0]!;
  if (root.kind !== "svg") throw unreadable();
  const { size, box } = sizeOf(root);
  checkCost(readItems(tree), box, tally);
  return size;
}

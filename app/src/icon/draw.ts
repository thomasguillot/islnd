import { presetPicture, renderIcon, svgDataUrl, tileSvg, type IconSpec } from "@islnd/ui";
import type { Draft, IconSet } from "../bindings";
import type { Icon } from "./choice";
import { storeDesign, type Design } from "./design";

const previewPixels = 512;
const chunk = 0x8000;

function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let at = 0; at < bytes.length; at += chunk) text += String.fromCharCode(...bytes.subarray(at, at + chunk));
  return btoa(text);
}

/** What to show in islnd's window. */
export function preview(icon: Icon, set: IconSet): { picture: string | null; set: IconSet } {
  if (icon.from === "kept") return { picture: icon.picture, set };
  if (icon.from === "preset") return { picture: presetPicture(icon.preset), set: "classic" };
  return { picture: svgDataUrl(tileSvg(icon.spec, set, previewPixels)), set };
}

export async function drawnIcon(spec: IconSpec, design: Design, set: IconSet): Promise<Pick<Draft, "icon" | "iconDesign">> {
  const sizes = await renderIcon(spec, set);
  return { icon: { set, png: sizes.map(({ png }) => toBase64(png)) }, iconDesign: storeDesign(design, set) };
}

/** What to send to the maker. */
export async function toDraft(icon: Icon, set: IconSet): Promise<Pick<Draft, "icon" | "iconDesign">> {
  if (icon.from === "kept") return { icon: "keep", iconDesign: null };
  if (icon.from === "preset") return { icon: { preset: icon.preset.slug }, iconDesign: null };
  return drawnIcon(icon.spec, icon.design, set);
}

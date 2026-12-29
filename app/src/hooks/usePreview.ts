import { useMemo } from "react";
import type { IconSet } from "../bindings";
import type { Icon } from "../icon/choice";
import { preview } from "../icon/draw";

/** Draws an icon for the page again only when something about it changed. */
export function usePreview(icon: Icon, set: IconSet) {
  const design = "design" in icon ? JSON.stringify(icon.design) : icon.from;
  const picture = "spec" in icon && icon.spec.kind === "picture" ? icon.spec.dataUrl : null;
  const outline = "spec" in icon && icon.spec.kind === "symbol" ? icon.spec.path : null;
  const other = icon.from === "kept" ? icon.picture : icon.from === "preset" ? icon.preset.slug : null;
  return useMemo(() => preview(icon, set), [design, picture, outline, other, set]);
}

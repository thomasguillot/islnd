import { useSyncExternalStore } from "react";
import { announceGlass, CARD, glassTokens, PANEL_DARK } from "./kit.js";
import { looks } from "./looks";

const dark = "(prefers-color-scheme: dark)";
const contrast = "(prefers-contrast: more)";
const transparency = "(prefers-reduced-transparency: reduce)";

const listeners = new Set<() => void>();
let isToldToBeSolid = false;
let isSolid = false;

function read() {
  const page = document.documentElement;
  const isNowSolid = isToldToBeSolid || matchMedia(contrast).matches || matchMedia(transparency).matches;
  page.dataset.theme = matchMedia(dark).matches ? "dark" : "light";
  page.toggleAttribute("data-solid", isNowSolid);
  // The kit reads these on every frame.
  Object.assign(CARD, { tint: isNowSolid ? 1 : looks.light.cover, blur: looks.blur, frostMix: 1 });
  Object.assign(PANEL_DARK.controls, { color: looks.dark.pane, rgb: looks.dark.rgb, tint: isNowSolid ? 1 : looks.dark.cover });
  isSolid = isNowSolid;
  for (const listener of listeners) listener();
}

/** Follows light and dark, and the settings that ask for glass nothing shines through. */
export function followMac() {
  for (const theme of ["light", "dark"] as const) Object.assign(glassTokens[theme], looks[theme].controls);
  read();
  announceGlass("frame", "bend", "pass");
  announceGlass("face");
  for (const query of [dark, contrast, transparency]) matchMedia(query).addEventListener("change", read);
}

/** WebKit doesn't tell a page about Reduce transparency, so whoever knows says so here. */
export function setReduceTransparency(isOn: boolean) {
  isToldToBeSolid = isOn;
  read();
}

/** Calls `listener` when any of this changes. */
export function onMac(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

const stillness = "(prefers-reduced-motion: reduce)";

function watchStillness(listener: () => void) {
  const query = matchMedia(stillness);
  query.addEventListener("change", listener);
  return () => query.removeEventListener("change", listener);
}

export const useStillness = () => useSyncExternalStore(watchStillness, () => matchMedia(stillness).matches);

export const useSolid = () => useSyncExternalStore(onMac, () => isSolid);

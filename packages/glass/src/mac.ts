import { useSyncExternalStore } from "react";
import { announceGlass, CARD, drawDom, glassTokens, PANEL_DARK } from "./kit.js";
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

/** On a display with other pixels everything has to be drawn again, which setting the theme brings about. */
function watchPixels() {
  const redraw = () => {
    read();
    watchPixels();
  };
  matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener("change", redraw, { once: true });
}

const restingTime = 2500;

/** The kit checks each icon the first time it draws it. Done once while nothing happens, the first sheet needn't wait. */
function checkIcons() {
  const context = document.createElement("canvas").getContext("2d");
  const region = { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
  if (context) drawDom(context, document.body, { origin: region, region });
}

/** Follows the display, light and dark, and the settings that ask for glass nothing shines through. */
export function followMac() {
  for (const theme of ["light", "dark"] as const) Object.assign(glassTokens[theme], looks[theme].controls);
  read();
  watchPixels();
  announceGlass("frame", "bend", "pass");
  announceGlass("face");
  setTimeout(checkIcons, restingTime);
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

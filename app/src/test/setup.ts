import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { letGo } from "./hang";

vi.mock("../bindings", async (original) => {
  const real = await original<typeof import("../bindings")>();
  const names = Object.keys(real).filter((name) => typeof real[name as keyof typeof real] === "function");
  return { ...real, ...Object.fromEntries(names.map((name) => [name, vi.fn()])) };
});

// Drawing needs a real browser.
vi.mock("@islnd/ui", async (original) => ({
  ...(await original<typeof import("@islnd/ui")>()),
  renderIcon: async () => [{ pixels: 32, png: new TextEncoder().encode("icon") }],
  preparePicture: async (dataUrl: string) => ({ dataUrl, ownTile: null, fit: "fill", tile: "white", canFill: true }),
}));

beforeEach(() => localStorage.setItem("icons-drawn-for", "default"));
afterEach(async () => {
  vi.useRealTimers();
  cleanup();
  await letGo();
});

window.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
Element.prototype.scrollIntoView ??= () => undefined;

Element.prototype.getAnimations ??= () => [];
// Nothing has a size here either.
Element.prototype.checkVisibility = () => true;
// Without a picture to draw on, the glass is left to the stylesheet.
HTMLCanvasElement.prototype.getContext = () => null;
// jsdom hides every popover and has no way to show one.
HTMLElement.prototype.showPopover ??= function showPopover() {
  this.removeAttribute("popover");
};
// Nothing can move here, as nothing is drawn.
window.matchMedia = (media) =>
  Object.assign(new EventTarget(), { media, matches: media.includes("reduced-motion: reduce"), onchange: null, addListener() {}, removeListener() {} });

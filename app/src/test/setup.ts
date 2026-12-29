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
  preparePicture: async (dataUrl: string) => ({ dataUrl, fit: "fill", tile: "white", canFill: true }),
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

if (!HTMLDialogElement.prototype.showModal) {
  const before = new WeakMap<HTMLDialogElement, Element | null>();
  HTMLDialogElement.prototype.showModal = function showModal() {
    before.set(this, document.activeElement);
    this.setAttribute("open", "");
  };
  HTMLDialogElement.prototype.close = function close() {
    this.removeAttribute("open");
    (before.get(this) as HTMLElement | null)?.focus();
  };
}

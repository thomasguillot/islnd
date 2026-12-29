import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

vi.mock("../bindings", async (original) => {
  const real = await original<typeof import("../bindings")>();
  const names = Object.keys(real).filter((name) => typeof real[name as keyof typeof real] === "function");
  return { ...real, ...Object.fromEntries(names.map((name) => [name, vi.fn()])) };
});

afterEach(cleanup);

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

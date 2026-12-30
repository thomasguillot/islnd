// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { leaveBehind } from "./leaving";

const allow = (motion: boolean) => vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("no-preference") === motion }));

function aPane() {
  document.body.innerHTML = '<div role="dialog"><canvas width="20" height="10"></canvas></div>';
  return document.querySelector<HTMLElement>("[role=dialog]")!;
}

beforeEach(() => {
  vi.useFakeTimers();
  HTMLCanvasElement.prototype.getContext = () => null;
});
afterEach(() => vi.unstubAllGlobals());

test("a picture of the pane sinks away, and no pixels are kept", async () => {
  allow(true);
  const pane = aPane();
  leaveBehind(pane);
  pane.remove();
  await Promise.resolve();
  const picture = document.querySelector<HTMLElement>(".is-leaving")!;
  expect(picture.hasAttribute("role")).toBe(false);
  expect(picture.inert).toBe(true);
  const canvas = picture.querySelector("canvas")!;
  picture.dispatchEvent(new Event("animationend"));
  expect(document.querySelector(".is-leaving")).toBeNull();
  vi.advanceTimersByTime(1000);
  expect([canvas.width, pane.querySelector("canvas")!.width]).toEqual([0, 0]);
});

test("nothing sinks away with Reduce motion", async () => {
  allow(false);
  const pane = aPane();
  leaveBehind(pane);
  pane.remove();
  await Promise.resolve();
  expect(document.body.childElementCount).toBe(0);
});

test("a pane that stays is left as it is", async () => {
  allow(true);
  const pane = aPane();
  leaveBehind(pane);
  await Promise.resolve();
  vi.advanceTimersByTime(1000);
  expect(document.querySelector(".is-leaving")).toBeNull();
  expect(pane.querySelector("canvas")!.width).toBe(20);
});

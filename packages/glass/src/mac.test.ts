// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { looks } from "./looks";

const queries = new Map<string, EventTarget & { matches: boolean }>();

function query(media: string) {
  if (!queries.has(media)) queries.set(media, Object.assign(new EventTarget(), { matches: false }));
  return queries.get(media)!;
}

function set(media: string, matches: boolean) {
  query(media).matches = matches;
  query(media).dispatchEvent(new Event("change"));
}

beforeEach(() => {
  queries.clear();
  vi.resetModules();
  vi.stubGlobal("matchMedia", query);
  vi.stubGlobal("devicePixelRatio", 1);
});
afterEach(() => vi.unstubAllGlobals());

async function start() {
  const mac = await import("./mac");
  const { CARD, PANEL_DARK } = await import("./kit.js");
  mac.followMac();
  return { ...mac, covers: () => [CARD.tint, PANEL_DARK.controls.tint] };
}

const page = document.documentElement;
const glass = [looks.light.cover, looks.dark.cover];

test("Reduce transparency makes the glass solid and back, also while islnd is open", async () => {
  const { setReduceTransparency, covers } = await start();
  expect([page.hasAttribute("data-solid"), covers()]).toEqual([false, glass]);
  setReduceTransparency(true);
  expect([page.hasAttribute("data-solid"), covers()]).toEqual([true, [1, 1]]);
  setReduceTransparency(false);
  expect([page.hasAttribute("data-solid"), covers()]).toEqual([false, glass]);
});

test("Increase contrast makes it solid too, whatever the other setting says", async () => {
  const { setReduceTransparency, covers } = await start();
  set("(prefers-contrast: more)", true);
  setReduceTransparency(false);
  expect(covers()).toEqual([1, 1]);
});

test("whoever draws glass hears of every change, and of a display with other pixels each time", async () => {
  const { onMac } = await start();
  const heard = vi.fn();
  const stop = onMac(heard);
  set("(prefers-color-scheme: dark)", true);
  expect(page.dataset.theme).toBe("dark");
  for (const pixels of [2, 1]) {
    const before = devicePixelRatio;
    vi.stubGlobal("devicePixelRatio", pixels);
    query(`(resolution: ${before}dppx)`).dispatchEvent(new Event("change"));
  }
  expect(heard).toHaveBeenCalledTimes(3);
  stop();
  set("(prefers-color-scheme: dark)", false);
  expect(heard).toHaveBeenCalledTimes(3);
});

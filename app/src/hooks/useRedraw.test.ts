import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { App } from "../bindings";
import { anApp } from "../test/apps";
import { backend, library, resetBackend } from "../test/page";
import { useRedraw } from "./useRedraw";

const refresh = vi.fn(async () => undefined);
const designs: Record<string, Record<string, unknown> | null> = {};

function start(...apps: App[]) {
  resetBackend(...apps);
  backend.appDetails.mockImplementation(async (id) => ({
    app: apps.find((app) => app.id === id)!,
    dataSize: 0,
    preset: null,
    iconDesign: designs[id] ?? null,
  }));
  return renderHook(({ library }) => useRedraw(library, refresh), {
    initialProps: { library: { iconSet: "default" as const, apps, blockLists: library.blockLists } },
  });
}

beforeEach(() => {
  localStorage.clear();
  refresh.mockClear();
  designs.old = { kind: "symbol", name: "bell", color: "teal", set: "classic" };
  designs.letter = { kind: "letter", letter: "L", color: "red", set: "classic" };
  designs.new = { kind: "symbol", name: "bell", color: "teal", set: "default" };
  designs.photo = { kind: "picture", fit: "fill", tile: "white", set: "classic" };
});

test("draws icons made for another macOS again, one after the other, and keeps the rest of the app", async () => {
  start(anApp("Old", { tabs: false, blocking: false, rejectCookies: false }), anApp("New"), anApp("Photo"), anApp("Plain"), anApp("Letter"));
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalledTimes(2));
  const [id, draft] = backend.changeApp.mock.calls[0]!;
  expect(id).toBe("old");
  expect(draft).toMatchObject({
    name: "Old",
    url: "https://example.com/",
    tabs: false,
    blocking: null,
    rejectCookies: false,
    icon: { set: "default" },
    iconDesign: { kind: "symbol", name: "bell", color: "teal", set: "default" },
  });
  expect(backend.changeApp.mock.calls[1]![0]).toBe("letter");
  await waitFor(() => expect(refresh).toHaveBeenCalledOnce());
});

test("looks only once for each kind of icon", async () => {
  const { unmount } = start(anApp("Old"));
  await waitFor(() => expect(refresh).toHaveBeenCalled());
  unmount();
  start(anApp("Old"));
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(backend.appDetails).not.toHaveBeenCalled();
});

test("leaves open apps alone and tries them again next time", async () => {
  const { unmount } = start(anApp("Old", { open: true }));
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(backend.changeApp).not.toHaveBeenCalled();
  unmount();
  start(anApp("Old"));
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalledOnce());
});

test.each(["missing", "broken"] as const)("draws a %s app again once it is repaired", async (status) => {
  const { unmount } = start(anApp("Old", { status }));
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(backend.changeApp).not.toHaveBeenCalled();
  unmount();
  start(anApp("Old"));
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalledOnce());
});

test("keeps the letter as it is, picked or not", async () => {
  designs.letter = { kind: "letter", letter: "X", color: "red", set: "classic" };
  start(anApp("Letter"));
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalledOnce());
  expect(backend.changeApp.mock.calls[0]![1].iconDesign).toMatchObject({ letter: "X", picked: true });
});

test("a failure is quiet and doesn't stop the others", async () => {
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  start(anApp("Old"), anApp("Letter"));
  backend.changeApp.mockRejectedValueOnce({ code: "app_open", detail: null });
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalledTimes(2));
  expect(console.error).not.toHaveBeenCalled();
});

test("draws a custom color again as it was", async () => {
  designs.old = { kind: "symbol", name: "bell", color: "#7a1fa2", set: "classic" };
  start(anApp("Old"));
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalled());
  expect(backend.changeApp.mock.calls[0]![1].iconDesign).toEqual({ kind: "symbol", name: "bell", color: "#7a1fa2", set: "default" });
});

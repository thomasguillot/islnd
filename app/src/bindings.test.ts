import { beforeEach, expect, test, vi } from "vitest";
import { deleteApp, listApps, toFailure } from "./bindings";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.unmock("./bindings");

beforeEach(() => {
  invoke.mockReset();
});

test("arguments reach the command under the names it expects", async () => {
  invoke.mockResolvedValue({ leftovers: [] });
  await deleteApp("abc", true);
  expect(invoke).toHaveBeenCalledWith("delete_app", { id: "abc", removeDataAnyway: true });
});

test("a failed command keeps its code and detail", async () => {
  invoke.mockRejectedValue({ code: "name_taken", detail: "Mail" });
  await expect(listApps()).rejects.toMatchObject({ code: "name_taken", detail: "Mail" });
});

test("anything else that goes wrong is unexpected", () => {
  for (const error of ["not allowed", { code: "made_up" }, null]) {
    expect(toFailure(error)).toEqual({ code: "unexpected", detail: String(error) });
  }
});

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { anApp } from "../test/apps";
import { backend, library, renderPage, resetBackend } from "../test/page";

beforeEach(() => resetBackend(anApp("Gmail"), anApp("Work Docs")));

const icon = (name: string) => screen.findByRole("button", { name });
const options = (name: string) => screen.findByRole("button", { name: `Options for ${name}` });

describe("apps with a problem", () => {
  test.each([
    ["missing", "Mail", "Not found"],
    ["broken", "Mail", "Needs repair"],
    ["damaged", null, "Damaged"],
    ["unknown", "Mail", "Damaged"],
  ] as const)("%s says so under its name and isn't opened", async (status, name, line) => {
    library.apps = [anApp(name, { status })];
    const { user } = renderPage();
    await user.click(await icon(`${name ?? "Unknown app"} ${line}`));
    expect(backend.openApp).not.toHaveBeenCalled();
    const sheet = within(screen.getByRole("dialog"));
    const repairs = status === "missing" || status === "broken";
    expect(Boolean(sheet.queryByRole("button", { name: "Repair" }))).toBe(repairs);
    expect(sheet.getByRole("button", { name: /^Delete/ })).toBeTruthy();
  });

  test("a repaired app is just back, with focus on it", async () => {
    library.apps = [anApp("Mail", { status: "missing" })];
    const { user } = renderPage();
    await user.click(await icon("Mail Not found"));
    await user.click(screen.getByRole("button", { name: "Repair" }));
    expect(backend.repairApp).toHaveBeenCalledExactlyOnceWith("mail");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.activeElement).toBe(await icon("Mail"));
  });

  test("a failed repair is explained in the sheet, which stays", async () => {
    library.apps = [anApp("Mail", { status: "broken" })];
    backend.repairApp.mockRejectedValueOnce({ code: "name_taken", detail: "Mail" });
    const { user } = renderPage();
    await user.click(await icon("Mail Needs repair"));
    await user.click(screen.getByRole("button", { name: "Repair" }));
    const sheet = within(screen.getByRole("dialog"));
    expect((await sheet.findByRole("alert")).textContent).toContain("already an app with this name");
  });

  test("an open app that needs repair is quit first when asked", async () => {
    library.apps = [anApp("Mail", { status: "broken", open: true })];
    const { user } = renderPage();
    await user.click(await icon("Mail Needs repair"));
    await user.click(screen.getByRole("button", { name: "Quit and repair" }));
    expect(backend.quitApp).toHaveBeenCalledExactlyOnceWith("mail");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});

describe("deleting an app", () => {
  const ask = async (name: string) => {
    const { user } = renderPage();
    await user.click(await options(name));
    await user.click(screen.getByRole("menuitem", { name: "Delete…" }));
    return { user, sheet: within(screen.getByRole("dialog", { name: `Delete ${name}?` })) };
  };

  test("asks first, and Cancel changes nothing", async () => {
    const { user, sheet } = await ask("Gmail");
    expect(
      sheet.getByText("This moves the app to the Trash and removes its data. You'll be signed out."),
    ).toBeTruthy();
    expect(document.activeElement).toBe(sheet.getByRole("button", { name: "Cancel" }));
    await user.click(sheet.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(backend.deleteApp).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(await options("Gmail"));
  });

  test("removes the app and moves focus to its neighbor", async () => {
    const { user, sheet } = await ask("Gmail");
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    expect(backend.deleteApp).toHaveBeenCalledExactlyOnceWith("gmail", false);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Gmail" })).toBeNull());
    expect(document.activeElement).toBe(await icon("Work Docs"));
  });

  test("removes the data of an app that is already gone", async () => {
    library.apps = [anApp("Mail", { status: "missing" })];
    const { user, sheet } = await ask("Mail");
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    expect(backend.deleteApp).toHaveBeenCalledExactlyOnceWith("mail", true);
  });

  test.each(["damaged", "unknown"] as const)("removes the data of a %s app too", async (status) => {
    library.apps = [anApp("Mail", { status })];
    const { user, sheet } = await ask("Mail");
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    expect(backend.deleteApp).toHaveBeenCalledExactlyOnceWith("mail", true);
  });

  test("says from the start that an open app is quit first", async () => {
    library.apps = [anApp("Gmail", { open: true })];
    const { user, sheet } = await ask("Gmail");
    expect(sheet.queryByRole("button", { name: "Delete" })).toBeNull();
    await user.click(sheet.getByRole("button", { name: "Quit and delete" }));
    expect(backend.quitApp).toHaveBeenCalledExactlyOnceWith("gmail");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  test("a double-click never quits an app that turns out to be open", async () => {
    backend.deleteApp.mockRejectedValue({ code: "app_open", detail: null });
    const { user, sheet } = await ask("Gmail");
    const button = sheet.getByRole("button", { name: "Delete" });
    await user.dblClick(button);
    await sheet.findByRole("button", { name: "Quit and delete" });
    await user.click(button);
    fireEvent.click(button, { detail: 2 });
    expect(backend.quitApp).not.toHaveBeenCalled();
    expect(backend.deleteApp).toHaveBeenCalledOnce();

    vi.spyOn(performance, "now").mockReturnValue(performance.now() + 600);
    fireEvent.click(button, { detail: 2 });
    expect(backend.quitApp).not.toHaveBeenCalled();
    fireEvent.click(button, { detail: 1 });
    expect(backend.quitApp).toHaveBeenCalledExactlyOnceWith("gmail");
    vi.restoreAllMocks();
  });

  test("can't be closed or repeated while it works", async () => {
    backend.deleteApp.mockReturnValue(new Promise(() => undefined));
    const { user, sheet } = await ask("Gmail");
    await user.dblClick(sheet.getByRole("button", { name: "Delete" }));
    fireEvent(screen.getByRole("dialog"), new Event("cancel", { cancelable: true }));
    await user.keyboard("{Escape}");
    await user.click(sheet.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(backend.deleteApp).toHaveBeenCalledOnce();
  });

  test("says what it is doing after a second", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    backend.deleteApp.mockReturnValue(new Promise(() => undefined));
    const { user, sheet } = await ask("Gmail");
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    expect(sheet.queryByText("Deleting…")).toBeNull();
    await act(() => vi.advanceTimersByTimeAsync(1100));
    expect(sheet.getByRole("button", { name: "Deleting…" })).toBeTruthy();
    vi.useRealTimers();
  });

  test("looks again at the apps when it fails", async () => {
    backend.deleteApp.mockRejectedValueOnce({ code: "files_left", detail: null });
    const { user, sheet } = await ask("Gmail");
    const before = backend.listApps.mock.calls.length;
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    expect((await sheet.findByRole("alert")).textContent).toContain("couldn't be removed");
    expect(backend.listApps.mock.calls.length).toBe(before + 1);
  });

  test("the app is gone even when the apps can't be read afterwards", async () => {
    const { user, sheet } = await ask("Gmail");
    backend.listApps.mockRejectedValue({ code: "file_error", detail: null });
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Gmail" })).toBeNull());
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(await icon("Work Docs")).toBeTruthy();
  });

  test("names what was left behind", async () => {
    const { user, sheet } = await ask("Gmail");
    backend.deleteApp.mockImplementation(async () => {
      library.apps = [anApp("Work Docs")];
      return { leftovers: ["/Applications/Gmail.app"] };
    });
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    const note = within(await screen.findByRole("dialog", { name: "Gmail is deleted" }));
    expect(note.getByText(/\/Applications\/Gmail\.app/)).toBeTruthy();
    await user.click(note.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(await icon("Work Docs"));
  });

  test("the sheet closes when the app vanishes from the list", async () => {
    await ask("Gmail");
    library.apps = [anApp("Work Docs")];
    fireEvent.focus(window);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});

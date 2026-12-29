import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test } from "vitest";
import type { App, Details } from "../bindings";
import { anApp } from "../test/apps";
import { backend, library, renderPage, resetBackend } from "../test/page";

beforeEach(() => resetBackend(anApp("Gmail", { url: "https://mail.google.com/" }), anApp("Work Docs")));

const sheet = () => within(screen.getByRole("dialog", { name: "Settings for Gmail" }));
const field = (name: string) => sheet().getByRole<HTMLInputElement>("textbox", { name });
const button = (name: string) => sheet().getByRole("button", { name });
const later = () => act(() => new Promise((resolve) => setTimeout(resolve, 510)));

async function start(app: Partial<App> = {}, details: Partial<Details> = {}) {
  library.apps = [anApp("Gmail", { url: "https://mail.google.com/", ...app }), anApp("Work Docs")];
  backend.appDetails.mockImplementation(async (id) => ({
    app: library.apps.find((one) => one.id === id)!,
    dataSize: 12_400_000,
    preset: "gmail",
    iconDesign: null,
    ...details,
  }));
  const { user } = renderPage();
  await user.click(await screen.findByRole("button", { name: "Options for Gmail" }));
  await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
  await act(async () => undefined);
  return { user };
}

test("shows the app as it is", async () => {
  await start({ lastOpened: 1_767_225_600, tabs: false });
  expect(document.activeElement).toBe(field("Name"));
  expect(field("Name").value).toBe("Gmail");
  expect(field("Address").value).toBe("mail.google.com");
  const isOn = (name: string) => sheet().getByRole<HTMLInputElement>("switch", { name }).checked;
  expect([isOn("Toolbar"), isOn("Tabs")]).toEqual([true, false]);
  expect(sheet().getByText(/2026/)).toBeTruthy();
  expect(sheet().getByText("12.4 MB")).toBeTruthy();
  expect(backend.lookUpSite).not.toHaveBeenCalled();
});

test("Save without a change only closes", async () => {
  const { user } = await start();
  await user.click(button("Save"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(backend.changeApp).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Options for Gmail" }));
});

test("saves all changes together and keeps the icon", async () => {
  const { user } = await start();
  await user.type(field("Name"), " two");
  await user.click(sheet().getByRole("switch", { name: "Toolbar" }));
  await user.click(button("Save"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(backend.changeApp).toHaveBeenCalledOnce();
  const [id, draft] = backend.changeApp.mock.calls[0]!;
  expect(id).toBe("gmail");
  expect(draft).toMatchObject({ name: "Gmail two", url: "mail.google.com", icon: "keep", toolbar: false, tabs: true });
});

test("a change that was taken back isn't a change", async () => {
  const { user } = await start();
  await user.type(field("Name"), "x{Backspace}");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
});

describe("an open app", () => {
  test("saves its switches without quitting", async () => {
    const { user } = await start({ open: true });
    await user.click(sheet().getByRole("switch", { name: "Tabs" }));
    await user.click(button("Save"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.quitApp).not.toHaveBeenCalled();
  });

  test("is quit first for a new name, and the sheet says so before", async () => {
    const { user } = await start({ open: true });
    expect(sheet().queryByText(/Gmail is open/)).toBeNull();
    await user.type(field("Name"), "!");
    expect(sheet().getByText(/Gmail is open/)).toBeTruthy();
    await later();
    await user.click(button("Quit and save"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.quitApp).toHaveBeenCalledExactlyOnceWith("gmail");
    expect(backend.quitApp.mock.invocationCallOrder[0]).toBeLessThan(backend.changeApp.mock.invocationCallOrder[0]!);
  });

  test("that doesn't quit keeps the sheet and says why", async () => {
    backend.quitApp.mockRejectedValueOnce({ code: "still_open", detail: null });
    const { user } = await start({ open: true });
    await user.type(field("Name"), "!");
    await later();
    await user.click(button("Quit and save"));
    expect((await sheet().findByRole("alert")).textContent).toContain("asking you to confirm");
    expect(field("Name").value).toBe("Gmail!");
    expect(backend.changeApp).not.toHaveBeenCalled();
  });

  test("a press meant for Save never quits an app that turns out to be open", async () => {
    backend.changeApp.mockRejectedValue({ code: "app_open", detail: null });
    const { user } = await start();
    await user.type(field("Name"), "!");
    const save = button("Save");
    await user.dblClick(save);
    await waitFor(() => expect(save.textContent).toBe("Quit and save"));
    fireEvent.click(save, { detail: 1 });
    expect(backend.quitApp).not.toHaveBeenCalled();
    await later();
    fireEvent.click(save, { detail: 1 });
    expect(backend.quitApp).toHaveBeenCalledOnce();
  });
});

describe("the data of the app", () => {
  test("is cleared after asking, and its size is read again", async () => {
    const { user } = await start();
    await user.click(button("Clear data…"));
    const question = within(screen.getByRole("dialog", { name: "Clear the data of Gmail?" }));
    expect(question.getByText(/signed out/)).toBeTruthy();
    backend.appDetails.mockResolvedValue({ app: library.apps[0]!, dataSize: 0, preset: "gmail", iconDesign: null });
    await user.click(question.getByRole("button", { name: "Clear data" }));
    expect(backend.clearAppData).toHaveBeenCalledExactlyOnceWith("gmail");
    await waitFor(() => expect(sheet().getByText("Nothing stored")).toBeTruthy());
    expect(document.activeElement).toBe(button("Clear data…"));
  });

  test("of an open app needs it to quit", async () => {
    const { user } = await start({ open: true });
    await user.click(button("Clear data…"));
    await user.click(screen.getByRole("button", { name: "Quit and clear" }));
    expect(backend.quitApp).toHaveBeenCalledOnce();
    await waitFor(() => expect(backend.clearAppData).toHaveBeenCalledOnce());
  });

  test("a size that can't be read is said, without holding up the rest", async () => {
    const { user } = await start({}, {});
    backend.appDetails.mockRejectedValue({ code: "file_error", detail: "no" });
    await user.click(button("Clear data…"));
    await user.click(screen.getByRole("button", { name: "Clear data" }));
    expect((await sheet().findByRole("alert")).textContent).toContain("couldn't read or write a file");
    expect(button("Save")).toBeTruthy();
  });
});

describe("Delete app", () => {
  test("asks, and Cancel leaves what was typed", async () => {
    const { user } = await start();
    await user.type(field("Name"), "!");
    await user.click(button("Delete app…"));
    const question = within(screen.getByRole("dialog", { name: "Delete Gmail?" }));
    await user.click(question.getByRole("button", { name: "Cancel" }));
    expect(field("Name").value).toBe("Gmail!");
    expect(document.activeElement).toBe(button("Delete app…"));
  });

  test("closes everything once the app is gone", async () => {
    const { user } = await start();
    await user.click(button("Delete app…"));
    await user.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Work Docs" }));
  });
});

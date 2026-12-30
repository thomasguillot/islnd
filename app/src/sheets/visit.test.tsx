import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { anApp } from "../test/apps";
import { appsRefreshed, backend, helpWanted, library, renderPage, resetBackend, settingsWanted } from "../test/page";

beforeEach(() => resetBackend(anApp("Gmail", { open: true }), anApp("Work Docs")));

const settingsOf = (name: string) => screen.queryByRole("dialog", { name: `Settings for ${name}` });
const ask = (id: string) => act(async () => settingsWanted(id));
const settled = () => act(() => new Promise((resolve) => setTimeout(resolve, 510)));

async function start() {
  const { user } = renderPage();
  await screen.findByRole("button", { name: "Options for Gmail" });
  return user;
}

const nameIn = (name: string) => within(settingsOf(name)!).getByRole<HTMLInputElement>("textbox", { name: "Name" });

async function rename(user: Awaited<ReturnType<typeof start>>, name: string, to: string) {
  await user.clear(nameIn(name));
  await user.type(nameIn(name), to);
  await settled();
}

test("an app that starts islnd gets its settings", async () => {
  backend.takeWantedSettings.mockResolvedValueOnce("gmail");
  renderPage();
  await waitFor(() => expect(settingsOf("Gmail")).toBeTruthy());
});

test("an app gets its settings from an islnd that is open, in place of a menu or the help", async () => {
  const user = await start();
  await user.click(screen.getByRole("button", { name: "Options for Work Docs" }));
  await ask("gmail");
  expect(settingsOf("Gmail")).toBeTruthy();
  expect(screen.queryByRole("menu")).toBeNull();
  await user.keyboard("{Escape}");
  await act(async () => helpWanted());
  await ask("work-docs");
  expect(settingsOf("Work Docs")).toBeTruthy();
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
});

test("another app's sheet makes way, unless something in it would be lost", async () => {
  const user = await start();
  await ask("work-docs");
  await ask("gmail");
  expect(settingsOf("Work Docs")).toBeNull();
  await rename(user, "Gmail", "Mail");
  await ask("work-docs");
  expect(settingsOf("Work Docs")).toBeNull();
  expect(nameIn("Gmail").value).toBe("Mail");
});

test("an app that had to quit opens again, but only after a visit from its own menu", async () => {
  const user = await start();
  await ask("gmail");
  await rename(user, "Gmail", "Mail");
  await user.click(screen.getByRole("button", { name: "Quit and save" }));
  await waitFor(() => expect(backend.openApp).toHaveBeenCalledExactlyOnceWith("gmail"));
  expect(backend.changeApp.mock.invocationCallOrder[0]).toBeLessThan(backend.openApp.mock.invocationCallOrder[0]!);

  backend.openApp.mockClear();
  await user.click(await screen.findByRole("button", { name: "Options for Mail" }));
  await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
  await rename(user, "Mail", "Post");
  await user.click(screen.getByRole("button", { name: "Quit and save" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(backend.openApp).not.toHaveBeenCalled();
});

test("it still opens again when saving only worked the second time", async () => {
  const user = await start();
  backend.changeApp.mockRejectedValueOnce({ code: "unexpected", detail: null });
  await ask("gmail");
  await rename(user, "Gmail", "Mail");
  library.apps = [anApp("Gmail"), anApp("Work Docs")];
  await user.click(screen.getByRole("button", { name: "Quit and save" }));
  await screen.findByRole("alert");
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(backend.openApp).toHaveBeenCalledExactlyOnceWith("gmail"));
});

test("it opens again when it only quit after a question of its own", async () => {
  const user = await start();
  backend.quitApp.mockRejectedValueOnce({ code: "still_open", detail: null });
  await ask("gmail");
  await rename(user, "Gmail", "Mail");
  await user.click(screen.getByRole("button", { name: "Quit and save" }));
  await screen.findByRole("alert");
  library.apps = [anApp("Gmail"), anApp("Work Docs")];
  await act(async () => appsRefreshed());
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(backend.openApp).toHaveBeenCalledExactlyOnceWith("gmail"));
});

test("it opens again when what couldn't be saved is discarded", async () => {
  const user = await start();
  backend.changeApp.mockRejectedValueOnce({ code: "unexpected", detail: null });
  await ask("gmail");
  await rename(user, "Gmail", "Mail");
  await user.click(screen.getByRole("button", { name: "Quit and save" }));
  await screen.findByRole("alert");
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Cancel" }));
  await user.click(await screen.findByRole("button", { name: "Discard" }));
  await waitFor(() => expect(backend.openApp).toHaveBeenCalledExactlyOnceWith("gmail"));
});

test("it stays closed when the person opened and quit it again meanwhile", async () => {
  const user = await start();
  const seenAs = async (open: boolean) => {
    library.apps = [anApp("Gmail", { open }), anApp("Work Docs")];
    await act(async () => appsRefreshed());
  };
  backend.changeApp.mockRejectedValueOnce({ code: "unexpected", detail: null });
  await ask("gmail");
  await rename(user, "Gmail", "Mail");
  library.apps = [anApp("Gmail"), anApp("Work Docs")];
  await user.click(screen.getByRole("button", { name: "Quit and save" }));
  await screen.findByRole("alert");
  await seenAs(true);
  await seenAs(false);
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Cancel" }));
  await user.click(await screen.findByRole("button", { name: "Discard" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(backend.openApp).not.toHaveBeenCalled();
});

test("it opens again when it quit late, after more was changed", async () => {
  const user = await start();
  backend.quitApp.mockRejectedValueOnce({ code: "still_open", detail: null });
  await ask("gmail");
  await rename(user, "Gmail", "Mail");
  await user.click(screen.getByRole("button", { name: "Quit and save" }));
  await screen.findByRole("alert");
  await user.type(nameIn("Gmail"), "s");
  library.apps = [anApp("Gmail"), anApp("Work Docs")];
  await act(async () => appsRefreshed());
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(backend.openApp).toHaveBeenCalledExactlyOnceWith("gmail"));
});

test("deleting the app gives focus to the one that took its place", async () => {
  const user = await start();
  await ask("gmail");
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Delete app…" }));
  await settled();
  await user.click(within(screen.getAllByRole("dialog").at(-1)!).getByRole("button", { name: /^(Quit and delete|Delete)/ }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(document.activeElement?.textContent).toContain("Work Docs"));
});

test("leaving the settings of an app that never quit opens nothing", async () => {
  const user = await start();
  await ask("gmail");
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Cancel" }));
  expect(settingsOf("Gmail")).toBeNull();
  expect(backend.openApp).not.toHaveBeenCalled();
});

test("a new app that was begun and an open icon sheet stay", async () => {
  const user = await start();
  await user.click(screen.getByRole("button", { name: "New app" }));
  await ask("gmail");
  expect(settingsOf("Gmail")).toBeTruthy();
  await settled();
  await user.click(within(settingsOf("Gmail")!).getByRole("button", { name: "Change icon" }));
  await screen.findByRole("dialog", { name: "Change icon" });
  await ask("work-docs");
  expect(settingsOf("Work Docs")).toBeNull();
  await user.keyboard("{Escape}{Escape}");
  await user.click(screen.getByRole("button", { name: "New app" }));
  await user.keyboard("exa");
  await ask("gmail");
  expect(settingsOf("Gmail")).toBeNull();
  expect(screen.getByRole("dialog", { name: "New app" })).toBeTruthy();
});

test("a switch is saved without opening the app again", async () => {
  const user = await start();
  await ask("gmail");
  await user.click(screen.getByRole("switch", { name: "Tabs" }));
  await user.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(settingsOf("Gmail")).toBeNull());
  expect(backend.quitApp).not.toHaveBeenCalled();
  expect(backend.openApp).not.toHaveBeenCalled();
});

test("an app that is damaged says so, and one that is gone changes nothing", async () => {
  library.apps = [anApp("Gmail", { status: "damaged" })];
  await start();
  await ask("nobody");
  expect(screen.queryByRole("dialog")).toBeNull();
  await ask("gmail");
  expect(settingsOf("Gmail")).toBeNull();
  expect(screen.getByRole("dialog")).toBeTruthy();
});

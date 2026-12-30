import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { App, Details } from "../bindings";
import { anApp } from "../test/apps";
import { appsRefreshed, at, backend, isOn, library, renderPage, resetBackend } from "../test/page";

beforeEach(() => void vi.setSystemTime(at(2026, 12, 30) * 1000));
afterEach(() => void vi.useRealTimers());
beforeEach(() => resetBackend(anApp("Gmail", { url: "https://mail.google.com/" }), anApp("Work Docs")));

const sheet = () => within(screen.getByRole("dialog", { name: "Settings for Gmail" }));
const field = (name: string) => sheet().getByRole<HTMLInputElement>("textbox", { name });
const button = (name: string) => sheet().getByRole("button", { name });
const later = () => act(() => new Promise((resolve) => setTimeout(resolve, 510)));

async function start(app: Partial<App> = {}, details: Partial<Details> = {}, locale?: string) {
  library.apps = [anApp("Gmail", { url: "https://mail.google.com/", ...app }), anApp("Work Docs")];
  backend.appDetails.mockImplementation(async (id) => ({
    app: library.apps.find((one) => one.id === id)!,
    dataSize: 12_400_000,
    preset: "gmail",
    iconDesign: null,
    ...details,
  }));
  const { user } = renderPage(undefined, locale);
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
  expect([isOn(toggle("Toolbar")), isOn(toggle("Tabs"))]).toEqual([true, false]);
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

  test("that quits after all, once confirmed in its page, stops being said not to", async () => {
    backend.quitApp.mockRejectedValueOnce({ code: "still_open", detail: null });
    const { user } = await start({ open: true });
    await user.type(field("Name"), "!");
    await later();
    await user.click(button("Quit and save"));
    await sheet().findByRole("alert");
    await act(async () => appsRefreshed());
    expect(sheet().getByRole("alert").textContent).toContain("didn't quit");

    library.apps = [{ ...library.apps[0]!, open: false }];
    await act(async () => appsRefreshed());
    expect(sheet().queryByRole("alert")).toBeNull();
    expect(field("Name").value).toBe("Gmail!");
    await later();
    await user.click(button("Save"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.quitApp).toHaveBeenCalledOnce();
  });

  test("that quits after all is no longer said not to in the question either", async () => {
    backend.quitApp.mockRejectedValueOnce({ code: "still_open", detail: null });
    const { user } = await start({ open: true });
    await user.click(button("Delete app…"));
    const question = within(screen.getByRole("dialog", { name: "Delete Gmail?" }));
    await user.click(question.getByRole("button", { name: "Quit and delete" }));
    await question.findByRole("alert");
    library.apps = [{ ...library.apps[0]!, open: false }];
    await act(async () => appsRefreshed());
    expect(question.queryByRole("alert")).toBeNull();
    expect(question.getByRole("button", { name: "Delete" })).toBeTruthy();
  });

  test("a press meant for Save never quits an app that turns out to be open", async () => {
    backend.changeApp.mockRejectedValue({ code: "app_open", detail: null });
    const { user } = await start();
    await user.type(field("Name"), "!");
    const save = button("Save");
    await user.dblClick(save);
    await waitFor(() => expect(button("Quit and save")).toBe(save));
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

const toggle = (name: string) => sheet().getByRole<HTMLButtonElement>("switch", { name });
const described = (name: string) =>
  document.getElementById(toggle(name).getAttribute("aria-describedby")!)!.textContent;
const state = (name: string) => [toggle(name).disabled, isOn(toggle(name))];
const save = async (user: Awaited<ReturnType<typeof start>>["user"]) => {
  await user.click(button("Save"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  return backend.changeApp.mock.calls[0]![1];
};

const unseen = "Not detected yet. Use the app for a bit first.";
const plain = "https://example.com/";

describe("blocking, notifications and the unread count", () => {
  test("come after Tabs, each saying what it does", async () => {
    await start();
    const names = sheet()
      .getAllByRole("switch")
      .map((one) => (one as HTMLButtonElement).labels[0]!.textContent);
    expect(names).toEqual(["Toolbar", "Tabs", "Block ads and trackers", "Reject cookie banners", "Notifications", "Unread count"]);
    expect(described("Block ads and trackers")).toBe("Updated Dec 30 from easylist.to");
    expect(described("Reject cookie banners")).toBe("Where islnd recognizes them");
    expect(described("Notifications")).toBe("Only while the app is open");
    expect(described("Unread count")).toBe("On the icon in the Dock");
    expect(sheet().queryByText(/Coming soon/)).toBeNull();
  });

  test("blocking is turned off and saved", async () => {
    const { user } = await start();
    expect(state("Block ads and trackers")).toEqual([false, true]);
    await user.click(toggle("Block ads and trackers"));
    expect(await save(user)).toMatchObject({ blocking: false, notifications: false, unreadCount: false });
  });

  test("rejecting cookie banners is as the app has it, and saved apart from blocking", async () => {
    const { user } = await start({ rejectCookies: false });
    expect(isOn(toggle("Reject cookie banners"))).toBe(false);
    await user.click(toggle("Reject cookie banners"));
    expect(await save(user)).toMatchObject({ rejectCookies: true, blocking: null });
  });

  const readAgain = () => act(async () => void window.dispatchEvent(new Event("focus")));
  const changed = (app: Partial<App>) => (library.apps = [{ ...library.apps[0]!, ...app }]);

  test("blocking that was turned off in the app can be turned on again", async () => {
    const { user } = await start({ blocking: false });
    await user.click(toggle("Block ads and trackers"));
    expect(await save(user)).toMatchObject({ blocking: true });
  });

  test("blocking that was taken back isn't sent, and follows the app", async () => {
    const { user } = await start();
    await user.click(toggle("Block ads and trackers"));
    await user.click(toggle("Block ads and trackers"));
    changed({ blocking: false });
    await readAgain();
    await waitFor(() => expect(isOn(toggle("Block ads and trackers"))).toBe(false));
    await user.click(toggle("Tabs"));
    expect((await save(user)).blocking).toBeNull();
  });

  test("blocking nobody touched isn't sent while the list is still being read", async () => {
    const { user } = await start();
    backend.listApps.mockReturnValueOnce(new Promise(() => undefined));
    await readAgain();
    await user.click(toggle("Tabs"));
    await user.click(button("Save"));
    await waitFor(() => expect(backend.changeApp).toHaveBeenCalledOnce());
    expect(backend.changeApp.mock.calls[0]![1].blocking).toBeNull();
  });

  test("can't be turned on before the app was seen to have the feature", async () => {
    await start({ url: plain });
    for (const name of ["Notifications", "Unread count"]) {
      expect(state(name)).toEqual([true, false]);
      expect(described(name)).toBe(unseen);
    }
  });

  test("can be turned on once it was seen", async () => {
    const { user } = await start({ url: plain, detected: { notifications: true, unreadCount: false } });
    expect(state("Unread count")).toEqual([true, false]);
    await user.click(toggle("Notifications"));
    expect(await save(user)).toMatchObject({ notifications: true, unreadCount: false });
  });

  test("counts what was detected only for the site it was detected on", async () => {
    const { user } = await start({ url: plain, detected: { notifications: true, unreadCount: true } });
    const both = () => [toggle("Notifications").disabled, toggle("Unread count").disabled];
    await user.type(field("Address"), "/inbox");
    expect(both()).toEqual([false, false]);
    await user.clear(field("Address"));
    await user.type(field("Address"), "example.org");
    expect(both()).toEqual([true, true]);
    await user.clear(field("Address"));
    await user.type(field("Address"), "example.com");
    expect(both()).toEqual([false, false]);
  });

  test("keep the switch beside its words, apart from what stands below them", async () => {
    await start({ notifications: true, notificationsRefused: true });
    const line = toggle("Notifications").closest(".switch-line")!;
    expect(line.querySelector("label")).toBeTruthy();
    expect(line.querySelector("p")).toBeTruthy();
    expect(line.querySelector("button:not([role=switch])")).toBeNull();
    expect(line.parentElement!.querySelector("button")).toBeTruthy();
  });

  test("can always be turned off, and on again", async () => {
    const { user } = await start({ url: plain, notifications: true, unreadCount: true });
    await user.click(toggle("Unread count"));
    expect(state("Unread count")).toEqual([false, false]);
    expect(described("Unread count")).toBe("On the icon in the Dock");
    await user.click(toggle("Notifications"));
    await user.click(toggle("Notifications"));
    expect(await save(user)).toMatchObject({ notifications: true, unreadCount: false });
  });

  describe("when macOS refuses", () => {
    const refused = { notifications: true, notificationsRefused: true };
    const settingsButton = () => sheet().queryByRole("button", { name: "Open System Settings for notifications" });

    test("says so and leads to System Settings", async () => {
      const { user } = await start(refused);
      expect(described("Notifications")).toBe("macOS is blocking these.");
      expect(settingsButton()!.textContent).toBe("Open System Settings…");
      toggle("Notifications").focus();
      await user.tab();
      expect(document.activeElement).toBe(settingsButton());
      await user.keyboard("{Enter}");
      expect(backend.openNotificationSettings).toHaveBeenCalledExactlyOnceWith("gmail");
      expect(screen.getByRole("dialog", { name: "Settings for Gmail" })).toBeTruthy();
    });

    test("says why System Settings didn't open", async () => {
      backend.openNotificationSettings.mockRejectedValue({ code: "unexpected", detail: "no" });
      const { user } = await start(refused);
      await user.click(settingsButton()!);
      expect((await sheet().findByRole("alert")).textContent).toContain("Something went wrong.");
    });

    test("is announced when it turns out, also by turning notifications on", async () => {
      const { user } = await start({ notifications: true });
      const announced = () => sheet().getByRole("status").textContent;
      expect(announced()).toBe("");
      library.apps = [{ ...library.apps[0]!, notificationsRefused: true }];
      await act(async () => void window.dispatchEvent(new Event("focus")));
      await waitFor(() => expect(announced()).toBe("macOS is blocking these."));
      await user.click(toggle("Notifications"));
      expect(announced()).toBe("");
      await user.click(toggle("Notifications"));
      expect(announced()).toBe("macOS is blocking these.");
    });

    test("leaves focus on the switch when the button goes from under it", async () => {
      await start(refused);
      settingsButton()!.focus();
      library.apps = [{ ...library.apps[0]!, notificationsRefused: false }];
      await act(async () => void window.dispatchEvent(new Event("focus")));
      await waitFor(() => expect(settingsButton()).toBeNull());
      expect(document.activeElement).toBe(toggle("Notifications"));
    });

    test("says nothing while notifications are off", async () => {
      const { user } = await start(refused);
      await user.click(toggle("Notifications"));
      expect(described("Notifications")).toBe("Only while the app is open");
      expect(settingsButton()).toBeNull();
    });

    test("follows what changed outside without losing what was typed", async () => {
      const { user } = await start(refused);
      await user.type(field("Name"), " two");
      library.apps = [{ ...library.apps[0]!, notificationsRefused: false, blocking: false }];
      await act(async () => void window.dispatchEvent(new Event("focus")));
      await waitFor(() => expect(settingsButton()).toBeNull());
      expect(described("Notifications")).toBe("Only while the app is open");
      expect(isOn(toggle("Block ads and trackers"))).toBe(false);
      expect(field("Name").value).toBe("Gmail two");
    });
  });
});

describe("when the block lists were last updated", () => {
  const hint = () => described("Block ads and trackers");

  test("is said in the person's way of writing a date", async () => {
    await start({}, {}, "en-GB");
    expect(hint()).toBe("Updated 30 Dec from easylist.to");
  });

  test("has the year once that isn't this one", async () => {
    library.blockLists = { updated: at(2025, 12, 30), failing: false };
    await start();
    expect(hint()).toBe("Updated Dec 30, 2025 from easylist.to");
  });

  test("isn't said before there are any", async () => {
    library.blockLists = { updated: null, failing: false };
    await start();
    expect(hint()).toBe("The lists are downloaded soon.");
    library.blockLists = { updated: at(2026, 12, 30), failing: false };
    await act(async () => appsRefreshed());
    expect(hint()).toBe("Updated Dec 30 from easylist.to");
  });

  test("comes with what has gone wrong since, after a long while", async () => {
    library.blockLists = { updated: at(2026, 11, 3), failing: true };
    await start();
    expect(hint()).toBe("Updates have been failing. Last updated Nov 3.");
  });
});

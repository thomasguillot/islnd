import { act, fireEvent, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, test } from "vitest";
import { anApp } from "../test/apps";
import { backend, library, renderPage, resetBackend } from "../test/page";

beforeEach(() => resetBackend(anApp("Gmail"), anApp("Work Docs")));

const icon = (name: string) => screen.findByRole("button", { name });
const options = (name: string) => screen.findByRole("button", { name: `Options for ${name}` });
const menuItems = () => screen.getAllByRole("menuitem").map((item) => item.textContent);

describe("the menu", () => {
  test("opens from the three dots, with a right-click and with the menu key", async () => {
    const { user } = renderPage();
    const wanted = ["Open", "Settings…", "Delete…"];

    await user.click(await options("Gmail"));
    expect(menuItems()).toEqual(wanted);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();

    await user.pointer({ keys: "[MouseRight]", target: await icon("Gmail") });
    expect(menuItems()).toEqual(wanted);
    await user.keyboard("{Escape}");

    (await icon("Work Docs")).focus();
    await user.keyboard("{ContextMenu}");
    expect(menuItems()).toEqual(wanted);
    expect(screen.getByRole("menu", { name: "Options for Work Docs" })).toBeTruthy();
  });

  test("works with the keyboard and gives focus back", async () => {
    const { user } = renderPage();
    const dots = await options("Gmail");
    dots.focus();
    await user.keyboard("{Enter}");
    const focused = () => document.activeElement?.textContent;
    expect(focused()).toBe("Open");
    await user.keyboard("{ArrowDown}");
    expect(focused()).toBe("Settings…");
    await user.keyboard("{End}");
    expect(focused()).toBe("Delete…");
    await user.keyboard("{ArrowDown}");
    expect(focused()).toBe("Open");
    await user.keyboard("d");
    expect(focused()).toBe("Delete…");
    await user.keyboard("{Escape}");
    expect(document.activeElement).toBe(dots);
  });

  test("closes with a click elsewhere, which does nothing else", async () => {
    const { user } = renderPage();
    await user.click(await options("Gmail"));
    await user.click(await icon("Work Docs"));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(backend.openApp).not.toHaveBeenCalled();
  });

  test("Open opens the app", async () => {
    const { user } = renderPage();
    await user.click(await options("Gmail"));
    await user.click(screen.getByRole("menuitem", { name: "Open" }));
    expect(backend.openApp).toHaveBeenCalledExactlyOnceWith("gmail");
  });

  test("offers only what a broken app allows", async () => {
    library.apps = [anApp("Mail", { status: "broken" }), anApp(null, { status: "damaged" })];
    const { user } = renderPage();
    await user.click(await options("Mail"));
    expect(menuItems()).toEqual(["Repair…", "Settings…", "Delete…"]);
    await user.keyboard("{Escape}");
    await user.click(await options("Unknown app"));
    expect(menuItems()).toEqual(["Delete…"]);
  });

  test("opens with Shift+F10 on the icon", async () => {
    const { user } = renderPage();
    (await icon("Gmail")).focus();
    await user.keyboard("{Shift>}{F10}{/Shift}");
    expect(screen.getByRole("menu", { name: "Options for Gmail" })).toBeTruthy();
    await user.keyboard("{Escape}");
    await user.keyboard("{F10}");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  test.each(["blur", "resize"])("closes on %s", async (event) => {
    const { user } = renderPage();
    await user.click(await options("Gmail"));
    act(() => void window.dispatchEvent(new Event(event)));
    expect(screen.queryByRole("menu")).toBeNull();
  });

  test("keeps focus when the entry that had it is gone after a refresh", async () => {
    const { user } = renderPage();
    (await options("Gmail")).focus();
    await user.keyboard("{Enter}");
    expect(document.activeElement?.textContent).toBe("Open");
    library.apps = [anApp("Gmail", { status: "missing" })];
    fireEvent.focus(window);
    await screen.findByRole("menuitem", { name: "Repair…" });
    expect(document.activeElement).toBe(screen.getByRole("menu"));
  });
});

describe("an app from a newer islnd", () => {
  const text = "This app was made with a newer islnd. Update islnd to change it.";
  const newer = () => icon("Mail From a newer islnd");

  beforeEach(() => void (library.apps = [anApp("Mail", { status: "newer", url: null })]));

  test("opens like any other", async () => {
    const { user } = renderPage();
    await user.click(await newer());
    expect(backend.openApp).toHaveBeenCalledExactlyOnceWith("mail");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect((await newer()).closest("li")!.classList).not.toContain("has-problem");
  });

  test("offers neither to change it nor to delete it", async () => {
    const { user } = renderPage();
    await user.click(await options("Mail"));
    expect(menuItems()).toEqual(["Open", "Settings…"]);
    await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
    const sheet = within(screen.getByRole("dialog", { name: "Mail needs a newer islnd" }));
    expect(sheet.getByText(text)).toBeTruthy();
    expect(sheet.getAllByRole("button").map((button) => button.textContent)).toEqual(["Close"]);
    expect(document.activeElement).toBe(sheet.getByRole("button", { name: "Close" }));
    await user.click(sheet.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(backend.appDetails).not.toHaveBeenCalled();
  });

  test("says why it didn't open", async () => {
    backend.openApp.mockRejectedValueOnce({ code: "open_failed", detail: null });
    const { user } = renderPage();
    await user.click(await newer());
    expect((await screen.findByRole("alert", undefined, { timeout: 2000 })).textContent).toContain("couldn't be opened");
  });
});

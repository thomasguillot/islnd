import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { anApp } from "./test/apps";
import { setReducedMotion } from "./test/motion";
import { appsRefreshed, backend, library, renderPage, resetBackend } from "./test/page";

vi.mock("./bindings", async (original) => {
  const real = await original<typeof import("./bindings")>();
  const names = Object.keys(real).filter((name) => typeof real[name as keyof typeof real] === "function");
  return { ...real, ...Object.fromEntries(names.map((name) => [name, vi.fn()])) };
});

beforeEach(() => resetBackend(anApp("Gmail"), anApp("Work Docs")));

const icon = (name: string) => screen.findByRole("button", { name });
const options = (name: string) => screen.findByRole("button", { name: `Options for ${name}` });
const menuItems = () => screen.getAllByRole("menuitem").map((item) => item.textContent);

describe("the grid", () => {
  test("shows every app, then the next empty spot", async () => {
    renderPage();
    await icon("Gmail");
    const items = within(screen.getByRole("list", { name: "My apps" })).getAllByRole("listitem");
    expect(items.map((item) => within(item).getAllByRole("button")[0]!.textContent)).toEqual([
      "Gmail",
      "Work Docs",
      "New app",
    ]);
  });

  test("gives the full name as a tooltip", async () => {
    renderPage();
    await icon("Work Docs");
    expect(screen.getByTitle("Work Docs")).toBeTruthy();
  });

  test("shows nothing until the apps are known", async () => {
    backend.listApps.mockReturnValue(new Promise(() => undefined));
    renderPage();
    await act(async () => undefined);
    expect(screen.queryByRole("list")).toBeNull();
    expect(screen.queryByRole("heading", { name: "Add your first app" })).toBeNull();
  });

  test("listens for updates before it asks for the apps", async () => {
    const order: string[] = [];
    backend.onAppsRefreshed.mockImplementation(async () => {
      order.push("listen");
      return () => undefined;
    });
    backend.listApps.mockImplementation(async () => {
      order.push("list");
      return { iconSet: "default", apps: [] };
    });
    renderPage();
    await waitFor(() => expect(order).toEqual(["listen", "list"]));
  });

  test("offers to try again when the apps can't be read", async () => {
    backend.listApps.mockRejectedValueOnce({ code: "file_error", detail: "no access" });
    const { user } = renderPage();
    expect((await screen.findByRole("alert")).textContent).toContain("couldn't read or write a file");
    await user.click(screen.getByRole("button", { name: "Try again" }));
    await icon("Gmail");
  });
});

describe("refreshing", () => {
  test("happens when the window gets focus and after an update", async () => {
    renderPage();
    await icon("Gmail");
    library.apps = [anApp("Gmail"), anApp("Figma")];
    fireEvent.focus(window);
    await icon("Figma");
    library.apps = [anApp("Notion")];
    act(() => appsRefreshed());
    await icon("Notion");
  });

  test("ignores an answer that arrives after a newer one", async () => {
    renderPage();
    await icon("Gmail");
    let answerLate = (_: Awaited<ReturnType<typeof backend.listApps>>) => undefined as void;
    backend.listApps.mockReturnValueOnce(new Promise((resolve) => (answerLate = resolve)));
    fireEvent.focus(window);
    library.apps = [anApp("New")];
    fireEvent.focus(window);
    await icon("New");
    await act(async () => answerLate({ iconSet: "default", apps: [anApp("Old")] }));
    expect(screen.queryByRole("button", { name: "Old" })).toBeNull();
  });

  test("keeps what is shown when it fails", async () => {
    renderPage();
    await icon("Gmail");
    backend.listApps.mockRejectedValueOnce({ code: "file_error", detail: null });
    await act(async () => void fireEvent.focus(window));
    expect(screen.queryByRole("alert")).toBeNull();
    await icon("Gmail");
  });
});

describe("apps waiting for an update", () => {
  test.each([
    [0, null],
    [1, "1 app will be updated when you quit it."],
    [2, "2 apps will be updated when you quit them."],
  ])("%i waiting", async (waiting, line) => {
    library.apps = ["A", "B"].map((name, at) => anApp(name, { open: true, waitingForUpdate: at < waiting }));
    renderPage();
    await icon("A");
    if (line) expect(screen.getByText(line)).toBeTruthy();
    else expect(screen.queryByText(/will be updated/)).toBeNull();
  });
});

describe("moving with the keyboard", () => {
  beforeEach(() => {
    library.apps = Array.from({ length: 9 }, (_, at) => anApp(`App ${at + 1}`));
    vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function top(this: HTMLElement) {
      const list = this.parentElement;
      return list ? Math.floor([...list.children].indexOf(this) / 4) * 184 : 0;
    });
  });
  afterEach(() => vi.restoreAllMocks());

  test("the arrow keys go from icon to icon", async () => {
    const { user } = renderPage();
    (await icon("App 1")).focus();
    const steps = [
      ["{ArrowRight}", "App 2"],
      ["{ArrowDown}", "App 6"],
      ["{ArrowLeft}", "App 5"],
      ["{ArrowDown}", "App 9"],
      ["{ArrowDown}", "App 9"],
      ["{ArrowUp}", "App 5"],
      ["{End}", "New app"],
      ["{ArrowRight}", "New app"],
      ["{Home}", "App 1"],
      ["{ArrowUp}", "App 1"],
      ["{ArrowLeft}", "App 1"],
    ] as const;
    for (const [key, name] of steps) {
      await user.keyboard(key);
      expect(document.activeElement?.textContent, key).toBe(name);
    }
  });

  test("down from a column the last row doesn't have goes to the last icon", async () => {
    const { user } = renderPage();
    (await icon("App 8")).focus();
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement?.textContent).toBe("New app");
  });

  test("Tab stops once at the icons, then at that app's options", async () => {
    const { user } = renderPage();
    await icon("App 1");
    await user.tab();
    await user.keyboard("{ArrowRight}");
    await user.tab();
    expect(document.activeElement).toBe(await options("App 2"));
    await user.tab();
    expect(document.activeElement).toBe(document.body);
  });
});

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
    await user.click(screen.getByTestId("menu-backdrop"));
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
});

describe("opening an app", () => {
  beforeEach(() => void vi.useFakeTimers({ shouldAdvanceTime: true }));
  afterEach(() => void vi.useRealTimers());
  const wait = (by: number) => act(() => vi.advanceTimersByTimeAsync(by));

  test("shows at once that something is happening, and says so after a second", async () => {
    let opened = () => undefined as void;
    backend.openApp.mockReturnValue(new Promise((resolve) => (opened = () => resolve(null))));
    const { user } = renderPage(vi.advanceTimersByTime);
    const gmail = await icon("Gmail");
    await user.click(gmail);
    expect(gmail.getAttribute("aria-busy")).toBe("true");
    expect(screen.queryByText("Opening…")).toBeNull();
    await wait(1100);
    expect(screen.getByText("Opening…")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe("Opening Gmail…");
    opened();
    await wait(300);
    expect(gmail.getAttribute("aria-busy")).toBeNull();
    expect(screen.queryByText("Opening…")).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("");
  });

  test("ignores a second click while it opens", async () => {
    backend.openApp.mockReturnValue(new Promise(() => undefined));
    const { user } = renderPage(vi.advanceTimersByTime);
    await user.dblClick(await icon("Gmail"));
    expect(backend.openApp).toHaveBeenCalledOnce();
  });

  test("says what went wrong next to the app", async () => {
    backend.openApp.mockRejectedValueOnce({ code: "open_failed", detail: "/Applications/Gmail.app" });
    const { user } = renderPage(vi.advanceTimersByTime);
    const gmail = await icon("Gmail");
    await user.click(gmail);
    await wait(300);
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("The app couldn't be opened.");
    expect(gmail.closest("li")!.contains(alert)).toBe(true);
    await user.click(within(gmail.closest("li")!).getByRole("button", { name: "Try again" }));
    await wait(300);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(backend.openApp).toHaveBeenCalledTimes(2);
  });

  test("shows that an app is gone when that is why it didn't open", async () => {
    backend.openApp.mockImplementation(async () => {
      library.apps = [anApp("Gmail", { status: "missing" })];
      throw { code: "app_not_found", detail: null };
    });
    const { user } = renderPage(vi.advanceTimersByTime);
    await user.click(await icon("Gmail"));
    await wait(300);
    expect(screen.getByText("Not found")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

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
    backend.repairApp.mockRejectedValueOnce({ code: "app_open", detail: null });
    const { user } = renderPage();
    await user.click(await icon("Mail Needs repair"));
    await user.click(screen.getByRole("button", { name: "Repair" }));
    await user.click(await screen.findByRole("button", { name: "Quit and repair" }));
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

  test("offers to quit an app that is open", async () => {
    backend.deleteApp.mockRejectedValueOnce({ code: "app_open", detail: null });
    const { user, sheet } = await ask("Gmail");
    await user.click(sheet.getByRole("button", { name: "Delete" }));
    expect((await sheet.findByRole("alert")).textContent).toContain("Quit it first.");
    await user.click(sheet.getByRole("button", { name: "Quit and delete" }));
    expect(backend.quitApp).toHaveBeenCalledExactlyOnceWith("gmail");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  test("can't be closed or repeated while it works", async () => {
    backend.deleteApp.mockReturnValue(new Promise(() => undefined));
    const { user, sheet } = await ask("Gmail");
    await user.dblClick(sheet.getByRole("button", { name: "Delete" }));
    fireEvent(screen.getByRole("dialog"), new Event("cancel", { cancelable: true }));
    await user.click(sheet.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(backend.deleteApp).toHaveBeenCalledOnce();
  });
});

describe("the first launch", () => {
  beforeEach(() => {
    library.apps = [];
  });
  const ball = () => document.querySelector(".ball");

  test("suggests four sites and any other", async () => {
    renderPage();
    await screen.findByRole("heading", { name: "Add your first app" });
    const names = screen.getAllByRole("listitem").map((item) => item.textContent);
    expect(names).toEqual(["Gmail", "Docs", "Calendar", "Drive", "Other website"]);
  });

  test("hides the ball from screen readers", async () => {
    renderPage();
    await screen.findByRole("heading", { name: "Add your first app" });
    expect(ball()!.closest("[aria-hidden=true]")).toBeTruthy();
    expect(ball()!.textContent).toBe("");
  });

  test("the ball rolls away once when the first app is there", async () => {
    renderPage();
    await screen.findByRole("heading", { name: "Add your first app" });
    expect(ball()!.classList).not.toContain("is-rolling");
    library.apps = [anApp("Gmail")];
    fireEvent.focus(window);
    await icon("Gmail");
    expect(ball()!.classList).toContain("is-rolling");
    fireEvent.animationEnd(ball()!);
    expect(ball()).toBeNull();
    library.apps = [anApp("Gmail"), anApp("Docs")];
    fireEvent.focus(window);
    await icon("Docs");
    expect(ball()).toBeNull();
  });

  test("the ball isn't there after the first app with reduced motion", async () => {
    setReducedMotion(true);
    renderPage();
    await screen.findByRole("heading", { name: "Add your first app" });
    expect(ball()).toBeTruthy();
    library.apps = [anApp("Gmail")];
    fireEvent.focus(window);
    await icon("Gmail");
    expect(ball()).toBeNull();
  });

  test("a ball that is rolling is gone as soon as reduced motion is turned on", async () => {
    renderPage();
    await screen.findByRole("heading", { name: "Add your first app" });
    library.apps = [anApp("Gmail")];
    fireEvent.focus(window);
    await icon("Gmail");
    expect(ball()!.classList).toContain("is-rolling");
    act(() => setReducedMotion(true));
    expect(ball()).toBeNull();
    act(() => setReducedMotion(false));
    expect(ball()).toBeNull();
  });

  test("there is no ball when there are apps from the start", async () => {
    library.apps = [anApp("Gmail")];
    renderPage();
    await icon("Gmail");
    expect(ball()).toBeNull();
  });
});

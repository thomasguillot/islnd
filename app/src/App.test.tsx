import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { anApp } from "./test/apps";
import { hang } from "./test/hang";
import { appsRefreshed, backend, library, renderPage, resetBackend } from "./test/page";

beforeEach(() => resetBackend(anApp("Gmail"), anApp("Work Docs")));

const icon = (name: string) => screen.findByRole("button", { name });
const options = (name: string) => screen.findByRole("button", { name: `Options for ${name}` });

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
    backend.listApps.mockReturnValue(hang());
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
      return { iconSet: "default", ...library, apps: [] };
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

describe("waiting for the apps", () => {
  beforeEach(() => void vi.useFakeTimers({ shouldAdvanceTime: true }));
  afterEach(() => void vi.useRealTimers());
  const wait = (by: number) => act(() => vi.advanceTimersByTimeAsync(by));

  test("says so after a second", async () => {
    backend.listApps.mockReturnValue(hang());
    renderPage(vi.advanceTimersByTime);
    await wait(500);
    expect(screen.queryByText("Looking for your apps…")).toBeNull();
    await wait(700);
    expect(screen.getByText("Looking for your apps…")).toBeTruthy();
  });

  test("Try again shows that it is trying", async () => {
    backend.listApps.mockRejectedValueOnce({ code: "file_error", detail: null });
    const { user } = renderPage(vi.advanceTimersByTime);
    const button = await screen.findByRole("button", { name: "Try again" });
    backend.listApps.mockRejectedValueOnce({ code: "file_error", detail: null });
    await user.dblClick(button);
    expect(screen.getByRole("button", { name: "Trying again…" })).toBe(button);
    expect(button.getAttribute("aria-disabled")).toBe("true");
    await wait(400);
    expect(screen.getByRole("button", { name: "Try again" })).toBe(button);
    expect(backend.listApps).toHaveBeenCalledTimes(2);
  });
});

describe("a Return that is held", () => {
  const held = (element: HTMLElement) => fireEvent.keyDown(element, { key: "Enter", repeat: true });

  test("doesn't open the app or the menu that focus has moved to", async () => {
    renderPage();
    for (const button of [await icon("Gmail"), await options("Gmail")]) {
      expect(held(button)).toBe(false);
      expect(fireEvent.keyDown(button, { key: "Enter" })).toBe(true);
    }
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
    await act(async () => answerLate({ iconSet: "default", ...library, apps: [anApp("Old")] }));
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

  test("Tab stops at the help, once at the icons, then at that app's options", async () => {
    const { user } = renderPage();
    await icon("App 1");
    await user.tab();
    expect(document.activeElement).toBe(await icon("Help"));
    await user.tab();
    await user.keyboard("{ArrowRight}");
    await user.tab();
    expect(document.activeElement).toBe(await options("App 2"));
    await user.tab();
    expect(document.activeElement).toBe(document.body);
  });
});

describe("the first launch", () => {
  beforeEach(() => {
    library.apps = [];
  });

  test("suggests four sites and any other", async () => {
    renderPage();
    await screen.findByRole("heading", { name: "Add your first app" });
    const names = screen.getAllByRole("listitem").map((item) => item.textContent);
    expect(names).toEqual(["Gmail", "Docs", "Calendar", "Drive", "Other website"]);
  });
});

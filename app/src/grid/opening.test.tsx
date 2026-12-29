import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { anApp } from "../test/apps";
import { backend, library, renderPage, resetBackend } from "../test/page";

beforeEach(() => resetBackend(anApp("Gmail"), anApp("Work Docs")));

const icon = (name: string) => screen.findByRole("button", { name });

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

  const fail = async (name = "Gmail") => {
    backend.openApp.mockRejectedValueOnce({ code: "open_failed", detail: null });
    const { user } = renderPage(vi.advanceTimersByTime);
    const app = await icon(name);
    await user.click(app);
    await wait(300);
    return { user, app, note: within(app.closest("li")!) };
  };

  test("brings the reason into view", async () => {
    const show = vi.spyOn(Element.prototype, "scrollIntoView");
    await fail();
    expect(show).toHaveBeenCalledExactlyOnceWith({ block: "nearest" });
    expect(show.mock.contexts[0]).toBe(screen.getByRole("alert").closest(".open-failure"));
    show.mockRestore();
  });

  test.each(["Close", "Try again", "Escape"])("%s takes focus back to the icon", async (how) => {
    const { user, app, note } = await fail();
    note.getByRole("button", { name: how === "Escape" ? "Close" : how }).focus();
    await user.keyboard(how === "Escape" ? "{Escape}" : "{Enter}");
    expect(document.activeElement).toBe(app);
    await wait(300);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(backend.openApp).toHaveBeenCalledTimes(how === "Try again" ? 2 : 1);
  });

  test("Escape doesn't hide that an app is still opening", async () => {
    backend.openApp.mockReturnValue(new Promise(() => undefined));
    const { user } = renderPage(vi.advanceTimersByTime);
    const gmail = await icon("Gmail");
    await user.click(gmail);
    await user.keyboard("{Escape}");
    expect(gmail.getAttribute("aria-busy")).toBe("true");
  });

  test("an old reason doesn't come back once a problem was repaired", async () => {
    const { user } = await fail();
    library.apps = [anApp("Gmail", { status: "broken" })];
    fireEvent.focus(window);
    await user.click(await icon("Gmail Needs repair"));
    await user.click(screen.getByRole("button", { name: "Repair" }));
    await icon("Gmail");
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

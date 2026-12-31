import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { Failure, NewVersion } from "../bindings";
import { anApp } from "../test/apps";
import { hang } from "../test/hang";
import { backend, helpWanted, renderPage, resetBackend, updateProgress, updateWanted } from "../test/page";
import { passTime } from "../test/time";
import { lookAfter } from "../timing";

const update: NewVersion = {
  version: "1.2.0",
  needsPassword: false,
  notes: [
    {
      version: "1.2.0",
      blocks: [
        { kind: "heading", parts: [{ text: "What's new", look: "plain" }] },
        { kind: "bullet", parts: [{ text: "Search.", look: "strong" }, { text: " Press ", look: "plain" }, { text: "Command-F", look: "code" }] },
        { kind: "bullet", parts: [{ text: '<img src=x onerror="alert(1)">', look: "plain" }] },
        { kind: "paragraph", parts: [{ text: "The end.", look: "plain" }] },
      ],
    },
    { version: "1.1.0", blocks: [{ kind: "bullet", parts: [{ text: "Older", look: "plain" }] }] },
  ],
};
const failure = (code: Failure["code"], detail: string | null = null) => ({ code, detail });

beforeEach(() => {
  resetBackend(anApp("Gmail"));
  backend.lookForUpdate.mockResolvedValue({ retryIn: null, current: "1.0.0", update });
});

const offer = () => screen.queryByRole("dialog", { name: "A new version of islnd is available" });
const button = (name: string) => screen.findByRole("button", { name });
const icon = () => screen.findByRole("button", { name: "Gmail" });
const choose = () => act(async () => updateWanted());

async function openOffer(locale?: string) {
  const page = renderPage(undefined, locale);
  await icon();
  await choose();
  await waitFor(() => expect(offer()).toBeTruthy());
  passTime(500);
  const press = async (name: string) => {
    await page.user.click(await button(name));
    passTime(500);
  };
  return { ...page, press };
}

describe("asking for updates", () => {
  test("says that it is looking, then that there is nothing newer", async () => {
    backend.lookForUpdate.mockResolvedValue({ retryIn: null, current: "1.0.0", update: null });
    const { user } = renderPage();
    (await icon()).focus();
    await choose();
    expect(screen.getByRole("dialog", { name: "Checking for updates…" })).toBeTruthy();
    expect(backend.lookForUpdate).toHaveBeenCalledWith(true);
    expect((await screen.findByRole("dialog", { name: "islnd is up to date" })).textContent).toContain("Version 1.0.0 is the latest one.");
    await user.click(await button("Close"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(await icon());
  });

  test("says why it failed, and can try again", async () => {
    backend.lookForUpdate.mockRejectedValueOnce(failure("update_check_failed", "dns error"));
    const { user } = renderPage();
    await icon();
    await choose();
    const sheet = await screen.findByRole("dialog", { name: "islnd couldn't check for updates" });
    expect(within(sheet).getByRole("alert").textContent).toContain("Check your internet connection");
    expect(sheet.textContent).toContain("dns error");
    await user.click(await button("Try again"));
    await waitFor(() => expect(offer()).toBeTruthy());
  });

  test("an answer that comes after it was closed is ignored", async () => {
    let answer = (_: Awaited<ReturnType<typeof backend.lookForUpdate>>) => undefined as void;
    backend.lookForUpdate.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const { user } = renderPage();
    await icon();
    await choose();
    await user.click(await button("Cancel"));
    await act(async () => answer({ retryIn: null, current: "1.0.0", update }));
    await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

test("an answer to an earlier request doesn't end a later one", async () => {
  let answer = (_: Awaited<ReturnType<typeof backend.lookForUpdate>>) => undefined as void;
  backend.lookForUpdate.mockReturnValueOnce(new Promise((resolve) => (answer = resolve))).mockReturnValueOnce(hang());
  const { user } = renderPage();
  await icon();
  await choose();
  await user.click(await button("Cancel"));
  await choose();
  await act(async () => answer({ retryIn: null, current: "1.0.0", update }));
  await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
  expect(screen.getByRole("dialog", { name: "Checking for updates…" })).toBeTruthy();
  expect(offer()).toBeNull();
});

describe("the offer", () => {
  test("names both versions and shows the notes of every newer one as text", async () => {
    await openOffer();
    const sheet = offer()!;
    expect(sheet.textContent).toContain("Version 1.2.0 is out. You have 1.0.0.");
    expect(within(sheet).getAllByRole("heading", { level: 3 }).map((title) => title.textContent)).toEqual(["Version 1.2.0", "Version 1.1.0"]);
    expect(within(sheet).getAllByRole("list")[0]!.children).toHaveLength(2);
    expect(within(sheet).getByText("Search.", { selector: "b" })).toBeTruthy();
    expect(within(sheet).getByText("Command-F", { selector: "code" })).toBeTruthy();
    const notes = within(sheet).getByRole("region", { name: "What's new" });
    expect(notes.textContent).toContain('<img src=x onerror="alert(1)">');
    expect(notes.querySelector("img, a")).toBeNull();
    expect(notes.tabIndex).toBe(0);
  });

  test("doesn't repeat the version when there is only one, and says when it has no notes", async () => {
    backend.lookForUpdate.mockResolvedValueOnce({ retryIn: null, current: "1.0.0", update: { ...update, notes: update.notes.slice(0, 1) } });
    const { press } = await openOffer("en-GB");
    expect(screen.queryByRole("heading", { level: 3 })).toBeNull();
    await press("Later");
    backend.lookForUpdate.mockResolvedValueOnce({ retryIn: null, current: "1.0.0", update: { ...update, notes: [] } });
    await choose();
    expect(await screen.findByText("There are no notes for this version.")).toBeTruthy();
  });

  test("Later only closes it, and Skip this version keeps the version", async () => {
    const { press } = await openOffer();
    await press("Later");
    expect(offer()).toBeNull();
    expect(backend.skipUpdate).not.toHaveBeenCalled();
    await choose();
    await waitFor(() => expect(offer()).toBeTruthy());
    passTime(500);
    await press("Skip this version");
    expect(offer()).toBeNull();
    expect(backend.skipUpdate).toHaveBeenCalledWith("1.2.0");
  });
});

describe("downloading", () => {
  test("shows how far it is and can be stopped", async () => {
    backend.downloadUpdate.mockReturnValue(hang());
    const { press } = await openOffer();
    await press("Install update");
    const bar = screen.getByRole<HTMLProgressElement>("progressbar", { name: "Downloading…" });
    act(() => updateProgress({ received: 3_700_000, total: 14_800_000 }));
    expect(bar.value / bar.max).toBe(0.25);
    expect(screen.getByText("3.7 MB of 14.8 MB")).toBeTruthy();
    act(() => updateProgress({ received: 5_000_000, total: null }));
    expect(screen.getByText("5 MB")).toBeTruthy();
    expect(document.activeElement).toBe(await button("Cancel"));
    await press("Cancel");
    expect(backend.cancelUpdate).toHaveBeenCalledOnce();
    expect(await button("Install update")).toBeTruthy();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  test("Escape stops it too, without closing the sheet", async () => {
    backend.downloadUpdate.mockReturnValue(hang());
    const { press, user } = await openOffer();
    await press("Install update");
    await user.keyboard("{Escape}");
    expect(backend.cancelUpdate).toHaveBeenCalledOnce();
    expect(offer()).toBeTruthy();
  });

  test("a second click on Install update doesn't stop it again", async () => {
    backend.downloadUpdate.mockReturnValue(hang());
    const { user } = await openOffer();
    await user.dblClick(await button("Install update"));
    await user.click(await button("Cancel"));
    expect(backend.cancelUpdate).not.toHaveBeenCalled();
  });

  test("a download that isn't the signed one says so and can be tried again", async () => {
    backend.downloadUpdate.mockRejectedValueOnce(failure("update_not_trusted", "bad signature"));
    const { press } = await openOffer();
    await press("Install update");
    expect((await screen.findByRole("alert")).textContent).toContain("isn't the one islnd's developer signed");
    expect(screen.queryByRole("button", { name: "Install and relaunch" })).toBeNull();
    await press("Try again");
    expect(await button("Install and relaunch")).toBeTruthy();
    expect(backend.downloadUpdate).toHaveBeenCalledTimes(2);
  });
});

describe("installing", () => {
  test("waits for a press, and then can't be closed", async () => {
    backend.installUpdate.mockReturnValue(hang());
    const { press, user } = await openOffer();
    await press("Install update");
    const install = await button("Install and relaunch");
    expect(document.activeElement).toBe(install);
    expect(offer()!.textContent).toContain("islnd closes to install it, then opens again.");
    expect(offer()!.textContent).not.toContain("password");
    expect(backend.installUpdate).not.toHaveBeenCalled();
    await press("Install and relaunch");
    expect((await button("Installing…")).getAttribute("aria-disabled")).toBe("true");
    await press("Later");
    await user.keyboard("{Escape}");
    await press("Installing…");
    expect(offer()).toBeTruthy();
    expect(backend.installUpdate).toHaveBeenCalledOnce();
  });

  test("says that macOS asks for a password where it will", async () => {
    backend.lookForUpdate.mockResolvedValueOnce({ retryIn: null, current: "1.0.0", update: { ...update, needsPassword: true } });
    const { press } = await openOffer();
    await press("Install update");
    await button("Install and relaunch");
    expect(offer()!.textContent).toContain("macOS asks for an administrator's password first.");
  });

  test("a failure keeps the download for another try", async () => {
    backend.installUpdate.mockRejectedValueOnce(failure("update_busy"));
    const { press } = await openOffer();
    await press("Install update");
    await press("Install and relaunch");
    expect((await screen.findByRole("alert")).textContent).toContain("still changing one of your apps");
    await press("Try again");
    expect(backend.installUpdate).toHaveBeenCalledTimes(2);
    expect(backend.downloadUpdate).toHaveBeenCalledOnce();
  });

  test("says where islnd is when it couldn't be put back, for as long as it runs", async () => {
    backend.installUpdate.mockRejectedValueOnce(failure("update_not_restored", "it was left at /Users/me/islnd.app"));
    const { press } = await openOffer();
    await press("Install update");
    await press("Install and relaunch");
    expect((await screen.findByRole("alert")).textContent).toContain("/Users/me/islnd.app");
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(document.activeElement).toBe(await button("Close"));
    await press("Close");
    await choose();
    expect((await screen.findByRole("alert")).textContent).toContain("/Users/me/islnd.app");
    expect(backend.lookForUpdate).toHaveBeenCalledOnce();
  });

  test("Later keeps the download for the next time it is asked for", async () => {
    const { press } = await openOffer();
    await press("Install update");
    await button("Install and relaunch");
    await press("Later");
    expect(offer()).toBeNull();
    await choose();
    expect(await button("Install and relaunch")).toBeTruthy();
    expect(backend.lookForUpdate).toHaveBeenCalledOnce();
  });

  test("doesn't start while a sheet below holds changes, which stay", async () => {
    const { user } = renderPage();
    await user.click(await button("Options for Gmail"));
    await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
    const name = screen.getByRole<HTMLInputElement>("textbox", { name: "Name" });
    await user.type(name, " Work");
    await choose();
    for (const next of ["Install update", "Install and relaunch"]) {
      const press = await button(next);
      passTime(500);
      await user.click(press);
    }
    expect((await screen.findByRole("alert")).textContent).toContain("changes you haven't saved");
    expect(backend.installUpdate).not.toHaveBeenCalled();
    await user.click(await button("Later"));
    expect(offer()).toBeNull();
    expect(name.value).toBe("Gmail Work");
    expect(document.activeElement).toBe(name);
  });
});

describe("looking by itself", () => {
  beforeEach(() => void vi.useFakeTimers({ shouldAdvanceTime: true }));
  afterEach(() => void vi.useRealTimers());
  const wait = (by: number) => act(() => vi.advanceTimersByTimeAsync(by));

  test("happens once, shortly after islnd opens", async () => {
    renderPage(vi.advanceTimersByTime);
    await wait(lookAfter - 500);
    expect(backend.lookForUpdate).not.toHaveBeenCalled();
    await wait(600);
    expect(backend.lookForUpdate).toHaveBeenCalledWith(false);
    expect(offer()).toBeTruthy();
    await wait(lookAfter * 3);
    expect(backend.lookForUpdate).toHaveBeenCalledOnce();
  });

  test("is quiet when there is nothing, or when it fails", async () => {
    backend.lookForUpdate.mockResolvedValueOnce({ retryIn: null, current: "1.0.0", update: null });
    const { unmount } = renderPage(vi.advanceTimersByTime);
    await wait(lookAfter + 100);
    expect(screen.queryByRole("dialog")).toBeNull();
    unmount();
    backend.lookForUpdate.mockRejectedValueOnce(failure("unexpected"));
    renderPage(vi.advanceTimersByTime);
    await wait(lookAfter + 100);
    expect(backend.lookForUpdate).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  test("is tried again later when there was no answer", async () => {
    backend.lookForUpdate.mockResolvedValueOnce({ retryIn: 3600, current: "1.0.0", update: null });
    renderPage(vi.advanceTimersByTime);
    await wait(lookAfter + 100);
    await wait(3_599_000);
    expect(backend.lookForUpdate).toHaveBeenCalledOnce();
    expect(screen.queryByRole("dialog")).toBeNull();
    await wait(lookAfter + 1000);
    expect(backend.lookForUpdate.mock.calls).toEqual([[false], [false]]);
    expect(offer()).toBeTruthy();
  });

  test("waits until every open sheet and menu is closed", async () => {
    const { user } = renderPage(vi.advanceTimersByTime);
    await user.click(await button("Options for Gmail"));
    await wait(lookAfter + 100);
    expect(backend.lookForUpdate).toHaveBeenCalledOnce();
    expect(offer()).toBeNull();
    await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
    expect(offer()).toBeNull();
    await act(async () => helpWanted());
    await user.click(await button("Close"));
    expect(offer()).toBeNull();
    await user.click(await button("Cancel"));
    await waitFor(() => expect(offer()).toBeTruthy());
    await user.click(await button("Later"));
    expect(document.activeElement).toBe(await button("Options for Gmail"));
  });

  test("gives way to someone who asks", async () => {
    renderPage(vi.advanceTimersByTime);
    await icon();
    await choose();
    await wait(400);
    expect(offer()).toBeTruthy();
    await wait(lookAfter);
    expect(backend.lookForUpdate.mock.calls).toEqual([[true]]);
  });
});

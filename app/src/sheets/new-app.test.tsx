import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test } from "vitest";
import { errorCodes, type Draft, type Site } from "../bindings";
import en from "../locales/en/common.json";
import { anApp } from "../test/apps";
import { hang } from "../test/hang";
import { backend, isOn, library, renderPage, resetBackend } from "../test/page";
import { passTime } from "../test/time";
import { aPicture } from "../test/pictures";

beforeEach(() => resetBackend(anApp("Gmail")));

const sheet = () => within(screen.getByRole("dialog", { name: "New app" }));
const field = (name: string) => sheet().getByRole<HTMLInputElement>("textbox", { name });
const button = (name: string) => sheet().getByRole("button", { name });
const newApp = () => screen.findByRole("button", { name: "New app" });

async function start() {
  const { user } = renderPage();
  await user.click(await newApp());
  return { user, address: sheet().getByRole<HTMLInputElement>("combobox", { name: "Type an address" }) };
}

async function startWith(text: string) {
  const { user, address } = await start();
  await user.type(address, `${text}{Enter}`);
  passTime(600);
  return { user };
}

/** A site that answers when the test says so. */
function lateSite() {
  let answer!: (site: Partial<Site>) => Promise<void>;
  backend.lookUpSite.mockReturnValueOnce(
    new Promise((resolve) => {
      answer = (site) => act(async () => resolve({ url: "", name: null, icon: null, answered: true, ...site }));
    }),
  );
  return (site: Partial<Site>) => answer(site);
}

const sent = (call = 0): Draft => backend.makeApp.mock.calls[call]![0];

describe("the address", () => {
  test("is the only thing asked at first", async () => {
    const { address } = await start();
    expect(document.activeElement).toBe(address);
    expect(sheet().queryByRole("textbox", { name: "Name" })).toBeNull();
    expect(sheet().queryByRole("option")).toBeNull();
  });

  test("suggests known sites by name or address, five at most", async () => {
    const { user, address } = await start();
    const names = () => sheet().queryAllByRole("option").map((option) => option.querySelector("b")!.textContent);
    await user.type(address, "cal");
    expect(names()).toEqual(["Calendar"]);
    await user.clear(address);
    await user.type(address, "google");
    expect(names()).toHaveLength(5);
    await user.clear(address);
    await user.type(address, "zzz");
    expect(names()).toEqual([]);
  });

  test("takes a suggestion with the arrow keys", async () => {
    const { user, address } = await start();
    await user.type(address, "google{ArrowDown}{ArrowDown}{ArrowUp}");
    const [first] = sheet().getAllByRole("option");
    expect(first!.getAttribute("aria-selected")).toBe("true");
    expect(address.getAttribute("aria-activedescendant")).toBe(first!.id);
    await user.keyboard("{Enter}");
    expect(field("Name").value).toBe(first!.querySelector("b")!.textContent);
  });

  test("takes a suggestion with a click, with its name and icon at once", async () => {
    const { user, address } = await start();
    await user.type(address, "figm");
    await user.click(sheet().getByRole("option", { name: /Figma/ }));
    expect(field("Name").value).toBe("Figma");
    expect(field("Address").value).toBe("www.figma.com/files");
  });

  test("Return after a known name takes that site", async () => {
    await startWith("notio");
    expect(field("Name").value).toBe("Notion");
  });

  test.each(["", "two words", "nothing"])("%j isn't an address, and stays to be corrected", async (text) => {
    const { address } = await start();
    fireEvent.input(address, { target: { value: text } });
    fireEvent.click(button("Continue"));
    expect(sheet().getByRole("alert").textContent).toContain("isn't a web address");
    expect(address.value).toBe(text);
    expect(address.getAttribute("aria-invalid")).toBe("true");
    expect(backend.lookUpSite).not.toHaveBeenCalled();
  });
});

describe("the name and icon of the site", () => {
  test("arrive late without holding anything up", async () => {
    const answer = lateSite();
    await startWith("example.com");
    expect(backend.lookUpSite).toHaveBeenCalledExactlyOnceWith("example.com");
    expect(document.activeElement).toBe(field("Name"));
    expect(field("Name").value).toBe("");
    expect(field("Name").placeholder).toBe("example.com");
    expect(button("Make app").getAttribute("aria-disabled")).not.toBe("true");
    await answer({ name: "Example", icon: { dataUrl: aPicture, kind: "png" } });
    expect(field("Name").value).toBe("Example");
    await waitFor(() => expect(sheet().getByTestId("app-icon").getAttribute("data-from")).toBe("site"));
  });

  test("never replace what was typed", async () => {
    const answer = lateSite();
    const { user } = await startWith("example.com");
    await user.type(field("Name"), "Mine");
    await answer({ name: "Example" });
    expect(field("Name").value).toBe("Mine");
  });

  test("never replace a name that was cleared", async () => {
    const answer = lateSite();
    const { user } = await startWith("example.com");
    await user.type(field("Name"), "M{Backspace}");
    await answer({ name: "Example" });
    expect(field("Name").value).toBe("");
  });

  test.each([
    ["nothing comes", () => backend.lookUpSite.mockResolvedValueOnce({ url: "", name: null, icon: null, answered: true })],
    ["the site can't be reached", () => backend.lookUpSite.mockRejectedValueOnce({ code: "unexpected", detail: null })],
  ])("are the host and its letter when %s", async (_, prepare) => {
    prepare();
    await startWith("www.example.com/inbox");
    await waitFor(() => expect(field("Name").value).toBe("example.com"));
    expect(sheet().getByTestId("app-icon").getAttribute("data-from")).toBe("letter");
    expect(sheet().queryByRole("alert")).toBeNull();
  });

  test("an address the maker refuses is explained at the address", async () => {
    backend.lookUpSite.mockRejectedValueOnce({ code: "address_invalid", detail: "http://example.com" });
    await startWith("example.com");
    const address = field("Address");
    await waitFor(() => expect(address.getAttribute("aria-invalid")).toBe("true"));
    expect(document.getElementById(address.getAttribute("aria-describedby")!)!.textContent).toContain("isn't a web");
  });

  test.each(["http://example.com", "1.1", "a..com", "example.", "user:pw@example.com", "ftp://example.com"])(
    "%s is refused at the first step, as the core would",
    async (text) => {
      const { user, address } = await start();
      await user.type(address, `${text}{Enter}`);
      expect(sheet().getByRole("alert").textContent).toContain("isn't a web");
      expect(sheet().queryByRole("textbox", { name: "Name" })).toBeNull();
      expect(backend.lookUpSite).not.toHaveBeenCalled();
    },
  );

  test("are looked up again for another address, and an old answer is ignored", async () => {
    const answerFirst = lateSite();
    const { user } = await startWith("example.com");
    const answerSecond = lateSite();
    await user.clear(field("Address"));
    await user.type(field("Address"), "other.com");
    await user.tab();
    expect(backend.lookUpSite).toHaveBeenLastCalledWith("other.com");
    await answerFirst({ name: "Example" });
    expect(field("Name").value).toBe("");
    await answerSecond({ name: "Other" });
    expect(field("Name").value).toBe("Other");
  });

  test("the look up stops when the sheet closes", async () => {
    lateSite();
    const { user } = await startWith("example.com");
    await user.click(button("Cancel"));
    await user.click(await screen.findByRole("button", { name: "Discard" }));
    expect(backend.cancelLookUp).toHaveBeenCalled();
  });
});

describe("making the app", () => {
  test("sends everything once, then shows the app with focus on it", async () => {
    const { user } = await startWith("example.com");
    await user.clear(field("Name"));
    await user.type(field("Name"), "Mine");
    await user.click(sheet().getByRole("switch", { name: "Tabs" }));
    await user.click(button("Make app"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const { token, icon, iconDesign, ...rest } = sent();
    expect(rest).toEqual({
      name: "Mine",
      url: "example.com",
      toolbar: true,
      tabs: false,
      notifications: false,
      unreadCount: false,
      blocking: null,
    });
    expect(token).toMatch(/^\w{16,}$/);
    expect(icon).toEqual({ set: "default", png: ["aWNvbg=="] });
    expect(iconDesign).toMatchObject({ kind: "letter", letter: "M", set: "default" });
    expect(document.activeElement).toBe(await screen.findByRole("button", { name: "Mine" }));
  });

  test("is done for the first app too", async () => {
    library.apps = [];
    const { user } = renderPage();
    await user.click(await screen.findByRole("button", { name: "Gmail" }));
    expect(document.activeElement).toBe(field("Name"));
    passTime(600);
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(sent()).toMatchObject({ name: "Gmail", icon: { preset: "gmail" }, iconDesign: null });
    expect(document.activeElement).toBe(await screen.findByRole("button", { name: "Gmail" }));
  });

  test("ends on the new app also when the list is asked for again meanwhile", async () => {
    const { user } = await startWith("example.com");
    backend.listApps.mockImplementationOnce(async () => {
      await Promise.resolve();
      backend.listApps.mockImplementationOnce(
        () => new Promise((resolve) => setTimeout(resolve, 20, { iconSet: "default", ...library })),
      );
      fireEvent.focus(window);
      return { iconSet: "default", ...library, apps: [] };
    });
    await user.click(button("Make app"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "example.com" }));
  });

  test("happens once however often it is pressed", async () => {
    backend.makeApp.mockReturnValue(hang());
    const { user } = await startWith("example.com");
    const make = button("Make app");
    await user.dblClick(make);
    await user.type(field("Name"), "more{Enter}{Enter}");
    await user.keyboard("{Escape}");
    await user.click(button("Cancel"));
    expect(backend.makeApp).toHaveBeenCalledOnce();
    expect(button("Making…")).toBe(make);
    expect(field("Name").value).not.toContain("more");
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
  });

  test("doesn't happen with a second Return meant for the address", async () => {
    const { user, address } = await start();
    await user.type(address, "example.com{Enter}{Enter}");
    expect(field("Name")).toBeTruthy();
    expect(backend.makeApp).not.toHaveBeenCalled();
    passTime(600);
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.makeApp).toHaveBeenCalledOnce());
  });

  test("doesn't happen with a second Return meant for a suggestion on the first page", async () => {
    library.apps = [];
    const { user } = renderPage();
    (await screen.findByRole("button", { name: "Gmail" })).focus();
    await user.keyboard("{Enter}{Enter}");
    expect(field("Name")).toBeTruthy();
    expect(backend.makeApp).not.toHaveBeenCalled();
  });

  test("doesn't happen with a Return that is held", async () => {
    await startWith("example.com");
    expect(fireEvent.keyDown(field("Name"), { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(field("Name"), { key: "Enter" })).toBe(true);
  });

  test("an address without Latin letters is named in its own, with A for a letter", async () => {
    const { user } = await startWith("пример.рф");
    expect(field("Name").value).toBe("пример.рф");
    await user.click(button("Make app"));
    await waitFor(() => expect(sent().iconDesign).toMatchObject({ kind: "letter", letter: "A" }));
  });

  test("a cleared name is the host, as the field suggests", async () => {
    const { user } = await startWith("example.com");
    await waitFor(() => expect(field("Name").value).toBe("example.com"));
    await user.clear(field("Name"));
    expect(field("Name").placeholder).toBe("example.com");
    await user.click(button("Make app"));
    await waitFor(() => expect(sent().name).toBe("example.com"));
  });

  test("the host is the name when there is none yet", async () => {
    lateSite();
    const { user } = await startWith("example.com");
    await user.click(button("Make app"));
    await waitFor(() => expect(sent().name).toBe("example.com"));
  });

  test("a second try after a failure is the same draft, so it can't make two apps", async () => {
    backend.makeApp.mockRejectedValueOnce({ code: "build_failed", detail: "codesign" });
    const { user } = await startWith("example.com");
    await user.click(button("Make app"));
    await sheet().findByRole("alert");
    await user.click(button("Make app"));
    await waitFor(() => expect(backend.makeApp).toHaveBeenCalledTimes(2));
    expect(sent(1).token).toBe(sent(0).token);
  });

  const atField: Record<string, string> = { name_invalid: "Name", name_taken: "Name", address_invalid: "Address" };

  test.each(errorCodes)("%s is explained in place and nothing typed is lost", async (code) => {
    backend.makeApp.mockRejectedValueOnce({ code, detail: "why it failed" });
    const { user } = await startWith("example.com");
    await user.type(field("Name"), "!");
    const name = field("Name").value;
    await user.click(button("Make app"));
    const alert = await sheet().findByRole("alert");
    expect(alert.textContent).toContain(en.errors[code]);
    expect(within(alert).getByText("why it failed")).toBeTruthy();
    expect(field("Name").value).toBe(name);
    expect(field("Address").value).toBe("example.com");
    const wrong = atField[code];
    if (wrong) {
      expect(field(wrong).getAttribute("aria-describedby")).toBe(alert.parentElement!.id);
      expect(document.activeElement).toBe(field(wrong));
      await user.type(field(wrong), "x");
      expect(sheet().queryByRole("alert")).toBeNull();
    }
  });
});

test("another icon clears what went wrong, and focus comes back to Change icon", async () => {
  backend.makeApp.mockRejectedValueOnce({ code: "name_taken", detail: null });
  const { user } = await startWith("example.com");
  await user.click(button("Make app"));
  await sheet().findByRole("alert");
  await user.click(button("Change icon"));
  await screen.findByRole("dialog", { name: "Change icon" });
  await user.keyboard("{Escape}");
  expect(document.activeElement).toBe(button("Change icon"));
  expect(sheet().getByRole("alert")).toBeTruthy();
  await user.click(button("Change icon"));
  await user.click(await screen.findByRole("radio", { name: "Symbol" }));
  await user.click(screen.getByRole("button", { name: "Save" }));
  expect(sheet().queryByRole("alert")).toBeNull();
  expect(document.activeElement).toBe(button("Change icon"));
});

describe("leaving", () => {
  test("just closes when nothing was typed", async () => {
    const { user } = await start();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(await newApp());
  });

  test.each(["Escape", "Cancel"])("%s asks first when something would be lost", async (how) => {
    const { user } = await startWith("example.com");
    await user.type(field("Name"), "Mine");
    const leave = () => (how === "Escape" ? user.keyboard("{Escape}") : user.click(button("Cancel")));
    await leave();
    const question = within(screen.getByRole("dialog", { name: "Discard your changes?" }));
    expect(document.activeElement).toBe(question.getByRole("button", { name: "Keep editing" }));
    await user.keyboard("{Enter}");
    expect(field("Name").value).toContain("Mine");
    await leave();
    await user.click(screen.getByRole("button", { name: "Discard" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(await newApp());
  });

  test("a click outside does nothing", async () => {
    const { user } = await startWith("example.com");
    await user.click(screen.getByRole("dialog"));
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
  });
});

describe("notifications and the unread count of a new app", () => {
  const toggle = (name: string) => sheet().getByRole<HTMLInputElement>("switch", { name });
  const state = (name: string) => [toggle(name).disabled, isOn(toggle(name))];
  const make = async (user: Awaited<ReturnType<typeof start>>["user"]) => {
    passTime(600);
    await user.click(button("Make app"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    return sent();
  };
  async function retype(user: Awaited<ReturnType<typeof start>>["user"], address: string) {
    await user.clear(field("Address"));
    await user.type(field("Address"), address);
  }

  test("are off, and both can be turned on for Gmail", async () => {
    const { user } = await startWith("mail.google.com");
    expect([state("Notifications"), state("Unread count")]).toEqual([
      [false, false],
      [false, false],
    ]);
    await user.click(toggle("Notifications"));
    await user.click(toggle("Unread count"));
    expect(await make(user)).toMatchObject({ notifications: true, unreadCount: true, blocking: null });
  });

  test("can be made without blocking", async () => {
    const { user } = await startWith("mail.google.com");
    await user.click(toggle("Block ads and trackers"));
    expect(await make(user)).toMatchObject({ blocking: false });
  });

  test("go by the site of the address, also further in", async () => {
    const { user } = await startWith("calendar.google.com/calendar/u/1");
    expect([state("Notifications"), state("Unread count")]).toEqual([
      [false, false],
      [true, false],
    ]);
    await retype(user, "discord.com");
    expect(state("Unread count")).toEqual([false, false]);
  });

  test("are sent as off once the address has no use for them", async () => {
    const { user } = await startWith("mail.google.com");
    await user.click(toggle("Notifications"));
    await user.click(toggle("Unread count"));
    await retype(user, "example.com");
    expect([state("Notifications"), state("Unread count")]).toEqual([
      [true, false],
      [true, false],
    ]);
    expect(await make(user)).toMatchObject({ notifications: false, unreadCount: false });
  });
});

describe("a site that can't be reached", () => {
  const nothing = { url: "", name: null, icon: null };
  const line = () => sheet().queryByText("islnd couldn't reach this site.");

  beforeEach(() => backend.lookUpSite.mockResolvedValue({ ...nothing, answered: false }));

  test("is said quietly under the address, and the app can still be made", async () => {
    const { user } = await startWith("exmaple.com");
    await waitFor(() => expect(line()).toBeTruthy());
    expect(line()!.closest("[role=status]")).toBeTruthy();
    expect(sheet().queryByRole("alert")).toBeNull();
    expect(field("Address").getAttribute("aria-invalid")).toBeNull();
    const described = field("Address").getAttribute("aria-describedby")!;
    expect(document.getElementById(described)!.textContent).toBe("islnd couldn't reach this site.");
    await user.click(button("Make app"));
    await waitFor(() => expect(backend.makeApp).toHaveBeenCalledOnce());
  });

  test("has its place for the line before there is anything to announce", async () => {
    const answer = lateSite();
    await startWith("exmaple.com");
    const region = field("Address").closest(".field")!.querySelector("[role=status]")!;
    expect(region.textContent).toBe("");
    expect(field("Address").getAttribute("aria-describedby")).toBeNull();
    await answer({ answered: false });
    expect(region.textContent).toBe("islnd couldn't reach this site.");
  });

  test("is no longer said once the address is changed", async () => {
    const { user } = await startWith("exmaple.com");
    await waitFor(() => expect(line()).toBeTruthy());
    await user.type(field("Address"), "m");
    expect(line()).toBeNull();
  });

  test("is no longer said once it answers", async () => {
    const { user } = await startWith("exmaple.com");
    await waitFor(() => expect(line()).toBeTruthy());
    backend.lookUpSite.mockResolvedValue({ ...nothing, answered: true });
    await user.click(button("Change icon"));
    await user.click(await screen.findByRole("button", { name: "Look again" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(line()).toBeNull();
  });

  test("is not said of a site that answers", async () => {
    backend.lookUpSite.mockResolvedValue({ ...nothing, answered: true });
    await startWith("example.com");
    await act(async () => undefined);
    expect(line()).toBeNull();
  });
});

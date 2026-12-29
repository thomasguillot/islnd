import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { svgDataUrl, tileSvg } from "@islnd/ui";
import { colorFor } from "../icon/choice";
import { anApp } from "../test/apps";
import { backend, library, renderPage, resetBackend } from "../test/page";
import { aPicture } from "../test/pictures";

beforeEach(() => {
  resetBackend(anApp("Gmail"));
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(440);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(220);
});

const sheet = () => within(screen.getByRole("dialog"));
const kind = (name: string) => sheet().getByRole("radio", { name });
const color = (name: string) => sheet().getByRole("radio", { name });
const from = () => sheet().getByTestId("app-icon").getAttribute("data-from");
const drawing = () => sheet().getByTestId("app-icon").querySelector("img")!.src;
const symbols = () => sheet().getByRole("listbox", { name: "Symbols" });
const chosen = () => symbols().querySelector("[aria-selected=true]")?.getAttribute("aria-label");

async function start() {
  const { user } = renderPage();
  await user.click(await screen.findByRole("button", { name: "New app" }));
  await user.type(sheet().getByRole("combobox"), "example.com{Enter}");
  await user.click(sheet().getByRole("button", { name: "Change icon" }));
  await sheet().findByRole("button", { name: "Back" });
  return { user };
}

async function make(user: Awaited<ReturnType<typeof start>>["user"]) {
  await user.click(sheet().getByRole("button", { name: "Back" }));
  await user.click(sheet().getByRole("button", { name: "Make app" }));
  await waitFor(() => expect(backend.makeApp).toHaveBeenCalled());
  return backend.makeApp.mock.calls.at(-1)![0];
}

test("Back goes to the form, with focus on Change icon, and so does Escape", async () => {
  const { user } = await start();
  for (const leave of [() => user.click(sheet().getByRole("button", { name: "Back" })), () => user.keyboard("{Escape}")]) {
    await leave();
    const change = sheet().getByRole("button", { name: "Change icon" });
    expect(document.activeElement).toBe(change);
    await user.click(change);
    await sheet().findByRole("button", { name: "Back" });
  }
});

describe("a symbol", () => {
  test("is found, chosen and colored, and the large icon follows at once", async () => {
    const { user } = await start();
    const before = drawing();
    await user.click(kind("Symbol"));
    expect(from()).toBe("symbol");
    await user.type(sheet().getByRole("searchbox", { name: "Search symbols" }), "mail");
    await user.click(await sheet().findByRole("option", { name: "Envelope" }));
    const envelope = drawing();
    expect(envelope).not.toBe(before);
    await user.click(color("Gold"));
    expect(drawing()).not.toBe(envelope);
    expect((await make(user)).iconDesign).toEqual({ kind: "symbol", name: "envelope", color: "yellow", set: "default" });
  });

  test("the arrow keys move through all of them, with few in the page", async () => {
    const { user } = await start();
    await user.click(kind("Symbol"));
    await user.click(sheet().getByRole("searchbox"));
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(symbols());
    expect(chosen()).toBe("Globe");
    await user.keyboard("{ArrowRight}");
    expect(chosen()).toBe("Envelope");
    await user.keyboard("{End}");
    const last = symbols().querySelector("[aria-selected=true]")!;
    expect(last.getAttribute("aria-posinset")).toBe("1512");
    expect(last.getAttribute("aria-setsize")).toBe("1512");
    expect(symbols().getAttribute("aria-activedescendant")).toBe(last.id);
    expect(last.getAttribute("title")).toBe(last.getAttribute("aria-label"));
    expect(within(symbols()).getAllByRole("option").length).toBeLessThan(200);
    await user.keyboard("{Home}{ArrowDown}");
    expect(Number(symbols().querySelector("[aria-selected=true]")!.getAttribute("aria-posinset"))).toBeGreaterThan(2);
  });

  test("says when nothing is found", async () => {
    const { user } = await start();
    await user.click(kind("Symbol"));
    await user.type(sheet().getByRole("searchbox"), "zzxxqq");
    expect(await sheet().findByText("No symbols found for “zzxxqq”.")).toBeTruthy();
  });
});

describe("a letter", () => {
  test("takes the last one typed", async () => {
    const { user } = await start();
    await user.click(kind("Letter"));
    const letter = sheet().getByRole<HTMLInputElement>("textbox", { name: "Letter" });
    expect(letter.value).toBe("E");
    await user.type(letter, "q");
    expect(letter.value).toBe("Q");
    expect((await make(user)).iconDesign).toMatchObject({ kind: "letter", letter: "Q" });
  });

  test("that can't be drawn is explained and not used", async () => {
    const { user } = await start();
    await user.click(kind("Letter"));
    const letter = sheet().getByRole<HTMLInputElement>("textbox", { name: "Letter" });
    fireEvent.change(letter, { target: { value: "E日" } });
    expect(sheet().getByRole("alert").textContent).toContain("Latin letter");
    expect((await make(user)).iconDesign).toMatchObject({ letter: "E" });
  });
});

test("ten colors have names, and the last symbol, letter and color are remembered", async () => {
  const { user } = await start();
  await user.click(kind("Letter"));
  const names = within(sheet().getByRole("radiogroup", { name: /^Color/ })).getAllByRole("radio");
  expect(names.map((one) => one.getAttribute("aria-label"))).toEqual([
    "Red", "Orange", "Gold", "Green", "Teal", "Blue", "Purple", "Pink", "Graphite", "White",
  ]);
  await user.type(sheet().getByRole("textbox", { name: "Letter" }), "z");
  await user.click(color("Pink"));
  await user.click(kind("Symbol"));
  expect(color("Pink")).toHaveProperty("checked", true);
  await user.click(await sheet().findByRole("option", { name: "Bell" }));
  await user.click(kind("Letter"));
  expect(sheet().getByRole<HTMLInputElement>("textbox", { name: "Letter" }).value).toBe("Z");
  await user.click(kind("Symbol"));
  expect(chosen()).toBe("Bell");
});

describe("a picture", () => {
  const file = () => new File([Uint8Array.from(atob(aPicture.split(",")[1]!), (letter) => letter.charCodeAt(0))], "logo", { type: "image/png" });

  test("changes nothing until there is one", async () => {
    const { user } = await start();
    const before = drawing();
    await user.click(kind("Picture"));
    expect(drawing()).toBe(before);
    backend.choosePicture.mockResolvedValueOnce(null);
    await user.click(sheet().getByRole("button", { name: "Choose a file…" }));
    expect(drawing()).toBe(before);
  });

  test("comes from a file, and can fill the icon or not", async () => {
    const { user } = await start();
    await user.click(kind("Picture"));
    backend.choosePicture.mockResolvedValueOnce(aPicture);
    await user.click(sheet().getByRole("button", { name: "Choose a file…" }));
    const fill = await sheet().findByRole("switch", { name: "Fill the icon" });
    expect(fill).toHaveProperty("checked", true);
    expect(from()).toBe("picture");
    await user.click(fill);
    expect((await make(user)).iconDesign).toEqual({ kind: "picture", fit: "inset", tile: "white", set: "default" });
  });

  test.each(["drop", "paste"])("comes from a %s", async (how) => {
    const { user } = await start();
    await user.click(kind("Picture"));
    const data = { files: [file()], items: [], types: ["Files"] };
    const target = sheet().getByRole("button", { name: "Choose a file…" });
    if (how === "drop") fireEvent.drop(target, { dataTransfer: data });
    else fireEvent.paste(target, { clipboardData: data });
    await waitFor(() => expect(from()).toBe("picture"));
  });

  test.each([
    ["picture_too_large", "too large"],
    ["picture_unsupported", "can't be used"],
    ["busy", "already being chosen"],
  ] as const)("%s is explained in place", async (code, words) => {
    const { user } = await start();
    await user.click(kind("Picture"));
    backend.choosePicture.mockRejectedValueOnce({ code, detail: "12 MB" });
    await user.click(sheet().getByRole("button", { name: "Choose a file…" }));
    expect((await sheet().findByRole("alert")).textContent).toContain(words);
  });
});

describe("the site's icon", () => {
  test("says when the site has none, and can look again", async () => {
    const { user } = await start();
    await user.click(kind("Site"));
    expect(await sheet().findByText(/no icon islnd can use/)).toBeTruthy();
    expect(from()).toBe("letter");
    backend.lookUpSite.mockResolvedValueOnce({ url: "", name: "Example", icon: { dataUrl: aPicture, kind: "png" } });
    await user.click(sheet().getByRole("button", { name: "Look again" }));
    await waitFor(() => expect(from()).toBe("site"));
  });
});

test("an app keeps its icon until another one is chosen", async () => {
  library.apps = [anApp("Mail")];
  backend.appDetails.mockResolvedValue({
    app: library.apps[0]!,
    dataSize: 0,
    preset: null,
    iconDesign: { kind: "letter", letter: "M", color: "teal", set: "default" },
  });
  const { user } = renderPage();
  await user.click(await screen.findByRole("button", { name: "Options for Mail" }));
  await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
  await user.click(await sheet().findByRole("button", { name: "Change icon" }));
  await sheet().findByRole("button", { name: "Back" });
  expect(kind("Letter")).toHaveProperty("checked", true);
  expect(color("Teal")).toHaveProperty("checked", true);
  await user.click(color("Red"));
  expect(from()).toBe("letter");
  await user.click(color("Teal"));
  expect(from()).toBe("kept");
  await user.click(color("Red"));
  await user.click(sheet().getByRole("button", { name: "Back" }));
  await user.click(sheet().getByRole("button", { name: "Save" }));
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalledOnce());
  expect(backend.changeApp.mock.calls[0]![1].iconDesign).toMatchObject({ kind: "letter", color: "red" });
});

describe("the Letter choice", () => {
  const letterOf = () => decodeURIComponent(sheet().getByTestId("kind-letter").querySelector("img")!.src);
  const drawn = (letter: string, picked: string) =>
    decodeURIComponent(svgDataUrl(tileSvg({ kind: "letter", letter, color: picked as "red" }, "default", 512)));
  const back = (user: Awaited<ReturnType<typeof start>>["user"]) => user.click(sheet().getByRole("button", { name: "Back" }));

  async function rename(user: Awaited<ReturnType<typeof start>>["user"], name: string) {
    await back(user);
    fireEvent.change(sheet().getByRole("textbox", { name: "Name" }), { target: { value: name } });
    await user.click(sheet().getByRole("button", { name: "Change icon" }));
    await sheet().findByRole("button", { name: "Back" });
  }

  test.each([
    ["Pomelo", "P"],
    ["pomelo", "P"],
    ["Été", "É"],
    ["37signals", "3"],
    ["🏝️ Holiday", "H"],
    ["日本 Post", "P"],
    ["🏝️", "E"],
    ["", "E"],
  ])("shows the first letter of %j whatever is chosen", async (name, letter) => {
    const { user } = await start();
    await rename(user, name);
    const wanted = drawn(letter, colorFor("example.com"));
    for (const one of ["Site", "Symbol", "Picture", "Letter"]) {
      await user.click(kind(one));
      expect(letterOf(), one).toBe(wanted);
    }
    expect(sheet().getByRole<HTMLInputElement>("textbox", { name: "Letter" }).value).toBe(letter);
  });

  test("follows the name after another kind was used, until a letter is picked", async () => {
    const { user } = await start();
    await user.click(kind("Symbol"));
    await rename(user, "Zebra");
    expect(letterOf()).toBe(drawn("Z", colorFor("example.com")));
    await user.click(kind("Letter"));
    await user.type(sheet().getByRole("textbox", { name: "Letter" }), "k");
    await user.click(kind("Site"));
    await rename(user, "Apple");
    expect(letterOf()).toBe(drawn("K", colorFor("example.com")));
  });

  test("the large icon follows the name while it is typed", async () => {
    const { user } = await start();
    await back(user);
    const name = sheet().getByRole("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "P");
    expect(decodeURIComponent(drawing())).toBe(drawn("P", colorFor("example.com")));
    await user.type(name, "{Backspace}q");
    expect(decodeURIComponent(drawing())).toBe(drawn("Q", colorFor("example.com")));
  });
});

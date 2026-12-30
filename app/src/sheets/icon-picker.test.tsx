import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, test, vi } from "vitest";
import { svgDataUrl, tileSvg } from "@islnd/ui";
import { colorFor } from "../icon/choice";
import { anApp } from "../test/apps";
import { backend, isOn, library, renderPage, resetBackend } from "../test/page";
import { passTime } from "../test/time";
import { aPicture } from "../test/pictures";

beforeAll(() => import("./app/IconSheet"));

beforeEach(() => {
  resetBackend(anApp("Gmail"));
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(440);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(220);
});

const sheet = () => within(screen.getAllByRole("dialog").at(-1)!);
const picker = () => screen.findByRole("dialog", { name: "Change icon" });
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
  passTime(600);
  await user.click(sheet().getByRole("button", { name: "Change icon" }));
  await picker();
  return { user };
}

async function make(user: Awaited<ReturnType<typeof start>>["user"]) {
  await user.click(sheet().getByRole("button", { name: "Save" }));
  passTime(600);
  await user.click(sheet().getByRole("button", { name: "Make app" }));
  await waitFor(() => expect(backend.makeApp).toHaveBeenCalled());
  return backend.makeApp.mock.calls.at(-1)![0];
}

describe("the sheet on the sheet", () => {
  const isInert = (element: HTMLElement | null): boolean => element !== null && (Boolean(element.inert) || isInert(element.parentElement));
  const iconBelow = () => screen.getAllByTestId("app-icon")[0]!.querySelector("img")!.src;

  test("opens on the app's own, which keeps what was typed", async () => {
    const { user } = await start();
    await user.click(sheet().getByRole("button", { name: "Cancel" }));
    const name = sheet().getByRole<HTMLInputElement>("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "Pomelo");
    await user.click(sheet().getByRole("button", { name: "Change icon" }));
    await picker();
    expect(name.isConnected).toBe(true);
    expect(name.value).toBe("Pomelo");
    expect(isInert(name)).toBe(true);
    await user.keyboard("{Escape}");
    expect(sheet().getByRole<HTMLInputElement>("textbox", { name: "Name" })).toBe(name);
    expect(isInert(name)).toBe(false);
  });

  test.each(["Cancel", "Escape"])("%s drops the changes and closes only this one, with focus on Change icon", async (how) => {
    const { user } = await start();
    const before = iconBelow();
    await user.click(kind("Letter"));
    await user.click(color("Pink"));
    expect(drawing()).not.toBe(before);
    expect(iconBelow()).toBe(before);
    if (how === "Escape") await user.keyboard("{Escape}");
    else await user.click(sheet().getByRole("button", { name: "Cancel" }));
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(drawing()).toBe(before);
    const change = sheet().getByRole("button", { name: "Change icon" });
    expect(document.activeElement).toBe(change);
    await user.click(change);
    await picker();
    expect(drawing()).toBe(before);
  });

  test("Save gives the icon to the sheet below, which makes the app", async () => {
    const { user } = await start();
    await user.click(kind("Letter"));
    await user.click(color("Pink"));
    const wanted = drawing();
    await user.click(sheet().getByRole("button", { name: "Save" }));
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(drawing()).toBe(wanted);
    expect(document.activeElement).toBe(sheet().getByRole("button", { name: "Change icon" }));
    expect(backend.makeApp).not.toHaveBeenCalled();
    await user.click(sheet().getByRole("button", { name: "Change icon" }));
    await picker();
    expect(color("Pink")).toHaveProperty("checked", true);
  });

  test("Return in the search doesn't save", async () => {
    const { user } = await start();
    await user.click(kind("Symbol"));
    await user.type(sheet().getByRole("searchbox"), "mail{Enter}");
    expect(await picker()).toBeTruthy();
  });

  test("Save waits for a picture that is on its way", async () => {
    const { user } = await start();
    await user.click(kind("Picture"));
    let answer!: (picture: string) => void;
    backend.choosePicture.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    await user.click(sheet().getByRole("button", { name: "Choose a file…" }));
    await user.click(sheet().getByRole("button", { name: "Save" }));
    expect(await picker()).toBeTruthy();
    await act(async () => answer(aPicture));
    await user.click(sheet().getByRole("button", { name: "Save" }));
    expect(from()).toBe("picture");
  });

  test("Cancel also takes back what the site answered meanwhile", async () => {
    const { user } = await start();
    await user.click(kind("Site"));
    const before = iconBelow();
    backend.lookUpSite.mockResolvedValueOnce({ url: "", name: "Example", icon: { dataUrl: aPicture, kind: "png" }, answered: true });
    await user.click(sheet().getByRole("button", { name: "Look again" }));
    await waitFor(() => expect(from()).toBe("site"));
    await user.click(sheet().getByRole("button", { name: "Cancel" }));
    expect(drawing()).toBe(before);
    expect(sheet().getByRole<HTMLInputElement>("textbox", { name: "Name" }).value).toBe("example.com");
  });
});

test("Cancel doesn't bring back a question to the site that nobody waits for", async () => {
  const { user } = renderPage();
  await user.click(await screen.findByRole("button", { name: "New app" }));
  backend.lookUpSite.mockReturnValue(new Promise(() => undefined));
  await user.type(sheet().getByRole("combobox"), "example.com{Enter}");
  const address = sheet().getByRole<HTMLInputElement>("textbox", { name: "Address" });
  const goTo = (to: string) => fireEvent.input(address, { target: { value: to } });
  const lookAgain = () => sheet().getByRole("button", { name: "Look again" });
  goTo("mail.google.com");
  await user.click(sheet().getByRole("button", { name: "Change icon" }));
  await picker();
  await user.click(kind("Site"));
  await user.click(lookAgain());
  await user.click(sheet().getByRole("button", { name: "Cancel" }));
  goTo("example.com");
  await user.click(sheet().getByRole("button", { name: "Change icon" }));
  await picker();
  expect(lookAgain().getAttribute("aria-disabled")).toBe("false");
  expect(sheet().queryByText(/^Asking/)).toBeNull();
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
    fireEvent.input(letter, { target: { value: "E日" } });
    expect(sheet().getByRole("alert").textContent).toContain("Latin letter");
    expect((await make(user)).iconDesign).toMatchObject({ letter: "E" });
  });

  test("can be typed with a dead key", async () => {
    const { user } = await start();
    await user.click(kind("Letter"));
    const letter = sheet().getByRole<HTMLInputElement>("textbox", { name: "Letter" });
    fireEvent.compositionStart(letter);
    fireEvent.input(letter, { target: { value: "\u00b4" }, isComposing: true });
    expect(letter.value).toBe("\u00b4");
    expect(sheet().queryByRole("alert")).toBeNull();
    fireEvent.input(letter, { target: { value: "é" }, isComposing: true });
    fireEvent.compositionEnd(letter);
    expect(letter.value).toBe("É");
    expect((await make(user)).iconDesign).toMatchObject({ letter: "É", picked: true });
  });

  test("follows the name again once the field is cleared", async () => {
    const { user } = await start();
    await user.click(kind("Letter"));
    const letter = sheet().getByRole<HTMLInputElement>("textbox", { name: "Letter" });
    await user.type(letter, "q");
    await user.clear(letter);
    expect(letter.value).toBe("E");
    expect((await make(user)).iconDesign).toMatchObject({ letter: "E", picked: false });
  });
});

test("the colors have names, and the last symbol, letter and color are remembered", async () => {
  const { user } = await start();
  await user.click(kind("Letter"));
  const names = within(sheet().getByRole("radiogroup", { name: /^Color/ })).getAllByRole("radio");
  expect(names.map((one) => one.getAttribute("aria-label"))).toEqual([
    "Red", "Orange", "Gold", "Green", "Teal", "Blue", "Purple", "Pink", "Graphite", "White", "Custom",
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

describe("a custom color", () => {
  const hex = () => sheet().getByRole<HTMLInputElement>("textbox", { name: "Hex color" });
  const slider = (name: string) => sheet().getByRole<HTMLInputElement>("slider", { name });
  const custom = () => sheet().queryByRole("group", { name: "Custom color" });

  async function open(user: Awaited<ReturnType<typeof start>>["user"], from = "Blue") {
    await user.click(kind("Letter"));
    await user.click(color(from));
    expect(custom()).toBeNull();
    await user.click(color("Custom"));
  }

  test("starts from the color chosen before", async () => {
    const { user } = await start();
    await open(user);
    expect(hex().value).toBe("#2f6fde");
    expect(color("Custom")).toHaveProperty("checked", true);
    expect(slider("Hue").value).toBe("218");
    expect(slider("Saturation").value).toBe("79");
    expect(slider("Brightness").value).toBe("87");
  });

  test("is typed in, drawn at once and stored", async () => {
    const { user } = await start();
    await open(user);
    const before = drawing();
    await user.clear(hex());
    await user.type(hex(), "FFEE00");
    expect(drawing()).not.toBe(before);
    expect(hex().getAttribute("aria-invalid")).toBeNull();
    expect((await make(user)).iconDesign).toMatchObject({ kind: "letter", color: "#ffee00" });
  });

  test("keeps the last good color while the field holds none", async () => {
    const { user } = await start();
    await open(user);
    const before = drawing();
    await user.clear(hex());
    await user.type(hex(), "#12");
    expect(hex().getAttribute("aria-invalid")).toBeNull();
    await user.tab();
    expect(hex().getAttribute("aria-invalid")).toBe("true");
    expect(hex().value).toBe("#12");
    expect(document.getElementById(hex().getAttribute("aria-describedby")!)!.textContent).toContain("hex color");
    expect(drawing()).toBe(before);
    await user.clear(hex());
    await user.type(hex(), "zz");
    expect(hex().getAttribute("aria-invalid")).toBe("true");
    expect(drawing()).toBe(before);
  });

  test("takes three digits when the field is left", async () => {
    const { user } = await start();
    await open(user);
    await user.clear(hex());
    await user.type(hex(), "#f00");
    await user.tab();
    expect(hex().value).toBe("#ff0000");
  });

  const save = (user: Awaited<ReturnType<typeof start>>["user"]) => user.click(sheet().getByRole("button", { name: "Save" }));
  const reopen = async (user: Awaited<ReturnType<typeof start>>["user"]) => {
    await user.click(sheet().getByRole("button", { name: "Change icon" }));
    await picker();
  };

  test("is dropped with Cancel, and not remembered as the app's own", async () => {
    const { user } = await start();
    await user.click(kind("Letter"));
    await user.click(color("Blue"));
    await save(user);
    const before = drawing();
    await reopen(user);
    await user.click(color("Custom"));
    await user.clear(hex());
    await user.type(hex(), "#1a2b3c");
    await user.click(sheet().getByRole("button", { name: "Cancel" }));
    expect(drawing()).toBe(before);
    await reopen(user);
    expect(color("Blue")).toHaveProperty("checked", true);
    await user.click(color("Custom"));
    expect(hex().value).toBe("#2f6fde");
  });

  test("is kept with Save, and shown as chosen when the picker is opened again", async () => {
    const { user } = await start();
    await open(user);
    await user.clear(hex());
    await user.type(hex(), "#1a2b3c");
    await save(user);
    await reopen(user);
    expect(color("Custom")).toHaveProperty("checked", true);
    expect(hex().value).toBe("#1a2b3c");
    await user.click(color("Pink"));
    await save(user);
    await reopen(user);
    await user.click(color("Custom"));
    expect(hex().value).toBe("#1a2b3c");
  });

  test.each(["#f00{Enter}", "#ff0000{Enter}"])("%s applies the value and saves", async (typed) => {
    const { user } = await start();
    await open(user);
    await user.clear(hex());
    await user.type(hex(), typed);
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    await reopen(user);
    expect(hex().value).toBe("#ff0000");
  });

  test("Return on a value that is no color says so and saves nothing", async () => {
    const { user } = await start();
    await open(user);
    await user.clear(hex());
    await user.type(hex(), "#12{Enter}");
    expect(await picker()).toBeTruthy();
    expect(hex().getAttribute("aria-invalid")).toBe("true");
  });

  test("Save with no color in the field says so and saves nothing", async () => {
    const { user } = await start();
    await open(user);
    await user.clear(hex());
    await user.type(hex(), "#12");
    await save(user);
    expect(screen.getAllByRole("dialog", { hidden: true })).toHaveLength(2);
    expect(hex().getAttribute("aria-invalid")).toBe("true");
    expect(document.activeElement).toBe(hex());
    await user.clear(hex());
    await user.type(hex(), "#123456");
    await save(user);
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    await reopen(user);
    expect(hex().value).toBe("#123456");
  });

  test("moves with the arrow keys, in the area and along the hue", async () => {
    const { user } = await start();
    await open(user);
    slider("Saturation").focus();
    await user.keyboard("{ArrowRight}");
    expect(slider("Saturation").value).toBe("80");
    await user.keyboard("{ArrowDown}");
    expect(slider("Brightness").value).toBe("86");
    expect(document.activeElement).toBe(slider("Brightness"));
    expect(slider("Brightness").getAttribute("aria-valuetext")).toBe("86%");
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    expect(slider("Saturation").value).toBe("70");
    fireEvent.change(slider("Hue"), { target: { value: "0" } });
    expect(hex().value).toBe("#db4242");
    expect(slider("Hue").getAttribute("aria-valuetext")).toBe("0°");
  });

  test("keeps its hue through black", async () => {
    const { user } = await start();
    await open(user);
    fireEvent.change(slider("Brightness"), { target: { value: "0" } });
    expect(hex().value).toBe("#000000");
    expect(slider("Hue").value).toBe("218");
    fireEvent.change(slider("Brightness"), { target: { value: "100" } });
    expect(slider("Saturation").value).toBe("79");
  });

  test("is kept while other swatches and kinds are tried", async () => {
    const { user } = await start();
    await open(user);
    await user.clear(hex());
    await user.type(hex(), "#1a2b3c");
    for (const other of ["White", "Blue"]) {
      await user.click(color(other));
      await user.click(color("Custom"));
      expect(hex().value).toBe("#1a2b3c");
    }
    await user.click(color("Pink"));
    for (const other of ["Symbol", "Picture", "Letter"]) await user.click(kind(other));
    await user.click(color("Custom"));
    expect(hex().value).toBe("#1a2b3c");
  });

  test("typed with three digits gives its hue to a press in the area", async () => {
    const { user } = await start();
    await open(user, "Red");
    await user.clear(hex());
    await user.type(hex(), "#0f0");
    const area = sheet().getByRole("group", { name: "Custom color" }).querySelector<HTMLElement>(".color-area")!;
    area.setPointerCapture = () => undefined;
    vi.spyOn(area, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 100, 100));
    fireEvent(area, new MouseEvent("pointerdown", { bubbles: true, button: 0, clientX: 50, clientY: 0 }));
    expect(hex().value).toBe("#80ff80");
  });

  test("that the app has is found again after another swatch, and is no change", async () => {
    backend.appDetails.mockImplementation(async () => ({
      app: library.apps[0]!,
      dataSize: 0,
      preset: null,
      iconDesign: { kind: "letter", letter: "G", color: "#7a1fa2", picked: false, set: "default" },
    }));
    const { user } = renderPage();
    await user.click(await screen.findByRole("button", { name: "Options for Gmail" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings…" }));
    await waitFor(() => expect(backend.appDetails).toHaveBeenCalled());
    await user.click(sheet().getByRole("button", { name: "Change icon" }));
    await picker();
    await user.click(color("White"));
    expect(from()).toBe("letter");
    await user.click(color("Custom"));
    expect(hex().value).toBe("#7a1fa2");
    expect(from()).toBe("kept");
  });

  test("is shown as chosen when the settings are opened again", async () => {
    backend.appDetails.mockImplementation(async () => ({
      app: library.apps[0]!,
      dataSize: 0,
      preset: null,
      iconDesign: { kind: "letter", letter: "G", color: "#7a1fa2", picked: false, set: "default" },
    }));
    const { user } = renderPage();
    await user.click(await screen.findByRole("button", { name: "Options for Gmail" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings…" }));
    await waitFor(() => expect(backend.appDetails).toHaveBeenCalled());
    await user.click(sheet().getByRole("button", { name: "Change icon" }));
    await picker();
    expect(color("Custom")).toHaveProperty("checked", true);
    expect(hex().value).toBe("#7a1fa2");
  });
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
    expect(isOn(fill)).toBe(true);
    expect(from()).toBe("picture");
    await user.click(fill);
    expect((await make(user)).iconDesign).toEqual({ kind: "picture", fit: "inset", tile: "white", set: "default" });
  });

  const give = (how: string, given: File) => {
    const data = { files: [given], items: [], types: ["Files"] };
    const target = sheet().getByRole("button", { name: "Choose a file…" });
    if (how === "drop") fireEvent.drop(target, { dataTransfer: data });
    else fireEvent.paste(target, { clipboardData: data });
  };

  test.each([
    ["drop", "a PNG", "image/png", "png"],
    ["drop", "an SVG", "image/svg+xml", "<svg><script>alert(1)</script></svg>"],
    ["paste", "an SVG", "image/svg+xml", "<svg/>"],
    ["drop", "an ICO", "image/x-icon", "ico"],
    ["drop", "an ICNS", "image/icns", "icns"],
    ["paste", "an ICNS", "", "icns"],
    ["paste", "a file without a type", "", "<svg/>"],
  ])("comes from a %s of %s, read by the maker", async (how, _, type, contents) => {
    const { user } = await start();
    await user.click(kind("Picture"));
    give(how, new File([contents], "logo", { type }));
    await waitFor(() => expect(from()).toBe("picture"));
    expect(backend.readPicture).toHaveBeenCalledExactlyOnceWith(btoa(contents));
    expect(decodeURIComponent(drawing())).toContain(aPicture);
    expect(decodeURIComponent(drawing())).not.toContain(btoa(contents));
  });

  test("that is too large isn't even read", async () => {
    const { user } = await start();
    await user.click(kind("Picture"));
    const large = file();
    Object.defineProperty(large, "size", { value: 10 * 1024 * 1024 + 1 });
    give("drop", large);
    expect((await sheet().findByRole("alert")).textContent).toContain("too large");
    expect(backend.readPicture).not.toHaveBeenCalled();
  });

  test("that takes long says so, leaves the rest usable, and explains when it fails", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { user } = await start();
    await user.click(kind("Picture"));
    let refuse!: (failure: unknown) => void;
    backend.choosePicture.mockReturnValueOnce(new Promise((_, reject) => (refuse = reject)));
    await user.click(sheet().getByRole("button", { name: "Choose a file…" }));
    await act(() => vi.advanceTimersByTimeAsync(1100));
    expect(sheet().getByText("Getting the picture…")).toBeTruthy();
    await user.click(kind("Letter"));
    expect(from()).toBe("letter");
    await user.click(kind("Picture"));
    await act(async () => refuse({ code: "picture_unsupported", detail: "it couldn't be drawn in time" }));
    expect(sheet().getByRole("alert").textContent).toContain("can't be used");
    expect(sheet().getByText("it couldn't be drawn in time")).toBeTruthy();
    expect(sheet().queryByText("Getting the picture…")).toBeNull();
  });

  test("that comes late doesn't replace what was picked meanwhile", async () => {
    const { user } = await start();
    await user.click(kind("Picture"));
    let answer!: (picture: string) => void;
    backend.choosePicture.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    await user.click(sheet().getByRole("button", { name: "Choose a file…" }));
    await user.click(kind("Letter"));
    await user.type(sheet().getByRole("textbox", { name: "Letter" }), "k");
    await user.click(color("Pink"));
    await act(async () => answer(aPicture));
    expect(isOn(kind("Letter"))).toBe(true);
    expect(sheet().getByRole<HTMLInputElement>("textbox", { name: "Letter" }).value).toBe("K");
    expect(color("Pink")).toHaveProperty("checked", true);
    await user.click(kind("Picture"));
    expect(from()).toBe("picture");
  });

  test("that was asked for earlier doesn't replace a later one", async () => {
    const { user } = await start();
    await user.click(kind("Picture"));
    let answer!: (picture: string) => void;
    backend.choosePicture.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const choose = sheet().getByRole("button", { name: "Choose a file…" });
    await user.click(choose);
    give("drop", file());
    await waitFor(() => expect(from()).toBe("picture"));
    const later = drawing();
    await act(async () => answer("data:image/png;base64,AAAA"));
    expect(drawing()).toBe(later);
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
    backend.lookUpSite.mockResolvedValueOnce({ url: "", name: "Example", icon: { dataUrl: aPicture, kind: "png" }, answered: true });
    await user.click(sheet().getByRole("button", { name: "Look again" }));
    await waitFor(() => expect(from()).toBe("site"));
  });
});

describe("the letter of an app that was made before", () => {
  async function rename(design: Record<string, unknown>, to: string) {
    library.apps = [anApp("Mail")];
    backend.appDetails.mockResolvedValue({ app: library.apps[0]!, dataSize: 0, preset: null, iconDesign: design });
    const { user } = renderPage();
    await user.click(await screen.findByRole("button", { name: "Options for Mail" }));
    await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
    await act(async () => undefined);
    expect(from()).toBe("kept");
    fireEvent.input(sheet().getByRole("textbox", { name: "Name" }), { target: { value: to } });
    await user.click(sheet().getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.changeApp).toHaveBeenCalledOnce());
    return backend.changeApp.mock.calls[0]![1];
  }
  const design = { kind: "letter", letter: "M", color: "teal", set: "default" };

  test.each([
    ["automatic", { ...design, picked: false }],
    ["from before that was stored", design],
  ])("follows a new name when it was %s", async (_, stored) => {
    const { icon, iconDesign } = await rename(stored, "Work");
    expect(icon).not.toBe("keep");
    expect(iconDesign).toEqual({ ...design, letter: "W", picked: false });
  });

  test.each([
    ["picked, even if it is the first one", { ...design, picked: true }],
    ["another one from before that was stored", { ...design, letter: "X" }],
  ])("stays when it was %s", async (_, stored) => {
    expect((await rename(stored, "Work")).icon).toBe("keep");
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
  await picker();
  expect(isOn(kind("Letter"))).toBe(true);
  expect(color("Teal")).toHaveProperty("checked", true);
  await user.click(color("Red"));
  expect(from()).toBe("letter");
  await user.click(color("Teal"));
  expect(from()).toBe("kept");
  await user.click(color("Red"));
  await user.click(sheet().getByRole("button", { name: "Save" }));
  passTime(600);
  await user.click(sheet().getByRole("button", { name: "Save" }));
  await waitFor(() => expect(backend.changeApp).toHaveBeenCalledOnce());
  expect(backend.changeApp.mock.calls[0]![1].iconDesign).toMatchObject({ kind: "letter", color: "red" });
});

describe("the Letter choice", () => {
  const letterOf = () => decodeURIComponent(sheet().getByTestId("kind-letter").querySelector("img")!.src);
  const drawn = (letter: string, picked: string) =>
    decodeURIComponent(svgDataUrl(tileSvg({ kind: "letter", letter, color: picked as "red" }, "default", 512)));
  const save = (user: Awaited<ReturnType<typeof start>>["user"]) => user.click(sheet().getByRole("button", { name: "Save" }));

  async function rename(user: Awaited<ReturnType<typeof start>>["user"], name: string) {
    await save(user);
    fireEvent.input(sheet().getByRole("textbox", { name: "Name" }), { target: { value: name } });
    await user.click(sheet().getByRole("button", { name: "Change icon" }));
    await picker();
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
    await save(user);
    const name = sheet().getByRole("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "P");
    expect(decodeURIComponent(drawing())).toBe(drawn("P", colorFor("example.com")));
    await user.type(name, "{Backspace}q");
    expect(decodeURIComponent(drawing())).toBe(drawn("Q", colorFor("example.com")));
  });
});

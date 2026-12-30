import type { TileColor } from "@islnd/ui/palette";
import type { IconSpec } from "@islnd/ui/tile";
import { appLetter, demo, moveTo, readHost, suggestName, type App, type Chosen } from "../lib/app";
import { setText } from "../lib/dom";
import { iconUri } from "../lib/icons";
import { raiseIsland } from "./sea";

const select = <T extends Element = HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const selectAll = <T extends Element = HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];

const addressField = select<HTMLInputElement>("#address");
const nameField = select<HTMLInputElement>("#app-name");
const addressHint = select("#address-hint");
const hintText = addressHint.textContent!;
const previewPage = select("#preview-page");
const demoPage = select("#preview-page .postcard");
const skeletonPage = select("#preview-page .skeleton");
const demoLabel = previewPage.getAttribute("aria-label")!;

let app: App = { host: demo.host, symbol: demo.symbol, color: demo.color };
const chosen: Chosen = { name: false, symbol: false, color: false };
let complaint: number | undefined;

const check = (group: string, value: string) => {
  const input = document.querySelector<HTMLInputElement>(`input[name=${group}][value="${value}"]`);
  if (input) input.checked = true;
};

const symbolPath = (name: string) => select<SVGPathElement>(`input[name=symbol][value="${name}"] + svg path`).getAttribute("d")!;

function showApp(): void {
  const typed = nameField.value.trim();
  const name = typed || "Untitled";
  const letter = appLetter(typed, app.host);
  const spec: IconSpec =
    app.symbol === "letter"
      ? { kind: "letter", letter, color: app.color }
      : { kind: "symbol", path: symbolPath(app.symbol), color: app.color };

  const picture = iconUri(spec);
  for (const image of selectAll<HTMLImageElement>("[data-your-icon] img")) image.src = picture;
  const madeIsland = select(".island.made");
  madeIsland.querySelector("img")!.src = iconUri(spec, "default", Number(madeIsland.dataset.turn));
  for (const element of selectAll("[data-app-name]")) element.textContent = name;
  for (const element of selectAll("[data-host]")) element.textContent = app.host;

  const letterInput = select<HTMLInputElement>("input[name=symbol][value=letter]");
  select("#letter").textContent = letter;
  letterInput.setAttribute("aria-label", `Letter ${letter}`);
  letterInput.parentElement!.title = `Letter ${letter}`;

  const isDemo = app.host === demo.host;
  select(`input[name=symbol][value="${demo.symbol}"]`).parentElement!.hidden = !isDemo;
  demoPage.hidden = !isDemo;
  skeletonPage.hidden = isDemo;
  previewPage.setAttribute("aria-label", isDemo ? demoLabel : `${app.host}, open in its own window`);
  raiseIsland();
}

function bounceInDock(): void {
  const icon = select(".yours .icon");
  icon.classList.remove("bounce");
  void icon.offsetWidth;
  icon.classList.add("bounce");
}

addressField.addEventListener("input", () => {
  clearTimeout(complaint);
  const host = readHost(addressField.value);
  if (!host) {
    complaint = window.setTimeout(() => {
      setText(addressHint, `Use an address like ${demo.host}.`);
      addressHint.classList.add("error");
      addressField.setAttribute("aria-invalid", "true");
    }, 900);
    return;
  }
  setText(addressHint, hintText);
  addressHint.classList.remove("error");
  addressField.removeAttribute("aria-invalid");

  app = moveTo(app, chosen, host);
  if (!chosen.name) nameField.value = suggestName(host);
  if (!chosen.symbol) check("symbol", app.symbol);
  if (!chosen.color) check("color", app.color);
  showApp();
});

nameField.addEventListener("input", () => {
  chosen.name = nameField.value !== "";
  showApp();
});

for (const input of selectAll<HTMLInputElement>("input[name=symbol], input[name=color]")) {
  input.addEventListener("change", () => {
    if (input.name === "symbol") {
      chosen.symbol = input.value !== demo.symbol;
      app.symbol = input.value;
    } else {
      chosen.color = true;
      app.color = input.value as TileColor;
    }
    showApp();
    bounceInDock();
  });
}

import { BUTTONS, visible } from "./button";
import { around, attribute, boxOf, fits, isInReach, isShown, nameOf, parentOf, wordsOf } from "./elements";
import { asksForMoney, isAboutCookies } from "./words";

/** How much may be in what floats beside the banner itself, and in a banner that no rule names. */
const BESIDE = 200;
const LONGEST_UNNAMED = 1500;
const LONGEST = 8000;

const text = (element: Element) => (element instanceof HTMLElement ? wordsOf(element) : "");

/** What it says apart from its buttons, as "Necessary cookies only" doesn't make a banner. */
const beside = (element: Element) =>
  [...element.querySelectorAll(BUTTONS)].reduce((left, button) => left.replace(visible(button), " "), text(element));

function floats(element: Element): boolean {
  const { position } = getComputedStyle(element);
  if (position === "fixed" || position === "sticky" || fits(element, ":modal")) return true;
  const isDialog = nameOf(element) === "dialog" || /^(alert)?dialog$/.test(attribute(element, "role") ?? "");
  return isDialog && position === "absolute";
}

/** First or last in the page, or along its whole top edge. */
function isAtEdge(element: Element): boolean {
  const { top, width } = boxOf(element);
  if (Math.abs(top + scrollY) <= 8 && width >= innerWidth * 0.9) return true;
  if (parentOf(element) !== document.body) return false;
  const shown = [...document.body.children].filter((one) => boxOf(one).height > 0 && text(one).trim() !== "");
  return shown[0] === element || shown.at(-1) === element;
}

/** What sets the banner apart from the page: itself, a part of it, or what is around it and holds little else. */
function apart(banner: Element, button: Element): Element | null {
  for (const one of around(button)) {
    if (floats(one)) return one;
    if (one === banner) break;
  }
  const most = text(banner).length + BESIDE;
  for (const one of [banner, ...around(banner)]) {
    if (one === document.body || text(one).length > most) return null;
    if (floats(one) || isAtEdge(one)) return one;
  }
  return null;
}

/** The banner this button is in: what the rule names, or else the nearest that is about cookies. */
export function bannerOf(button: Element, named: string): Element | null {
  const all = [...around(button)];
  const isBanner = (one: Element) => fits(one, named) && isAboutCookies(beside(one), false);
  return (
    all.find((one) => one !== document.body && isBanner(one)) ??
    all.find((one) => text(one).length <= LONGEST_UNNAMED && isAboutCookies(beside(one), true)) ??
    null
  );
}

/** Whether a banner can be answered: set apart, its button in reach, and with no price on rejecting. */
export function isAnswerable(banner: Element, button: Element, isFrame: boolean): boolean {
  // A frame is shown for its banner alone, and what is around it can't be seen from here.
  const whole = isFrame ? document.body : apart(banner, button);
  if (!whole || !isShown(whole) || !isInReach(button, whole)) return false;
  if (text(whole).length > LONGEST || asksForMoney(text(whole)) || asksForMoney(text(banner))) return false;
  // In a form that goes on around the banner, the press would be about more than the banner.
  const form = [...around(button)].find((one) => nameOf(one) === "form");
  return !form || [form, ...around(form)].some((one) => one === banner || one === whole);
}

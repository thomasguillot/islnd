import { BUTTONS, visible } from "./button";
import { around, attribute, boxOf, fits, formOf, hasOrders, isInReach, isShown, nameOf, parentOf, wordsOf } from "./elements";
import { asksForMoney, isAboutCookies } from "./words";

/** How much may be in what floats beside the banner itself, and in a banner that no rule names. */
const BESIDE = 200;
const ROW = 40;
const LONGEST_UNNAMED = 1500;
const LONGEST = 8000;

const text = (element: Element) => (element instanceof HTMLElement ? wordsOf(element) : "");

/** What it says apart from its buttons and links, as "Reject cookies" or "Cookie policy" don't make a banner. */
const beside = (element: Element) =>
  [...element.querySelectorAll(`${BUTTONS}, a`)].reduce((left, one) => left.replace(visible(one), " "), text(element));

function floats(element: Element): boolean {
  const { position } = getComputedStyle(element);
  if (position === "fixed" || position === "sticky" || fits(element, ":modal")) return true;
  const isDialog = nameOf(element) === "dialog" || /^(alert)?dialog$/.test(attribute(element, "role") ?? "");
  return isDialog && position === "absolute";
}

/** First or last in the page, or along its whole top edge, with more than itself in the page. */
function isAtEdge(element: Element): boolean {
  if (text(document.body).length <= text(element).length + BESIDE) return false;
  const { top, width } = boxOf(element);
  if (Math.abs(top + scrollY) <= 8 && width >= innerWidth * 0.9) return true;
  if (parentOf(element) !== document.body) return false;
  const shown = [...document.body.children].filter((one) => boxOf(one).height > 0 && text(one).trim() !== "");
  return shown.length > 1 && (shown[0] === element || shown.at(-1) === element);
}

/** What sets the banner apart from the page: itself, a part of it, or what is around it and holds little else. */
function apart(banner: Element, button: Element): Element | null {
  for (const one of around(button)) {
    // A row of buttons can float within the banner, with next to nothing to say.
    const words = beside(one);
    if (floats(one) && (one === banner || words.trim().length > ROW || isAboutCookies(words, false))) return one;
    if (one === banner) break;
  }
  const most = text(banner).length + BESIDE;
  for (const one of [banner, ...around(banner)]) {
    if (one === document.body || text(one).length > most) return null;
    if (floats(one) || isAtEdge(one)) return one;
  }
  return null;
}

const isWholePage = (element: Element) => element === document.body || element === document.documentElement;

/** Whether anything around the button is about cookies, before any rule is asked. */
export const isNearCookies = (button: Element) =>
  [...around(button)].some((one) => {
    const words = text(one);
    return words.length <= LONGEST && isAboutCookies(words, false);
  });

/** The banner this button is in: what the rule names, or else the nearest that is about cookies, if it may be. */
export function bannerOf(button: Element, named: string, mayClimb: boolean): Element | null {
  const all = [...around(button)].filter((one) => !isWholePage(one));
  const known = all.find((one) => fits(one, named) && isAboutCookies(beside(one), false));
  if (known || !mayClimb) return known ?? null;
  return all.find((one) => text(one).length <= LONGEST_UNNAMED && isAboutCookies(beside(one), true)) ?? null;
}

/** Where people read what others wrote. */
const WRITTEN = "article, [role=article], [role=feed], [role=listitem], main li";

/**
 * Whether a banner can be answered: set apart, about cookies by itself, its button in reach, with no
 * price on rejecting, and nothing in it that would do more.
 */
export function isAnswerable(banner: Element, button: Element, isStrict: boolean, isFrame: boolean): boolean {
  // A frame is shown for its banner alone, and what is around it can't be seen from here.
  const whole = isFrame ? document.body : apart(banner, button);
  if (!whole || !isShown(whole) || !isInReach(button, whole)) return false;

  const inside = [button, ...around(button)];
  // An element doesn't count what is in a shadow root as its text, so all on the way out are asked.
  const parts = inside.slice(1, inside.indexOf(whole) + 1);
  if (!parts.some((one) => isAboutCookies(beside(one), isStrict))) return false;
  if ([...parts, banner].some((one) => text(one).length > LONGEST || asksForMoney(text(one)))) return false;
  if (inside.some((one) => fits(one, WRITTEN))) return false;
  if (inside.slice(0, inside.indexOf(banner) + 1).some(hasOrders)) return false;
  // In a form that goes on around the banner, the press would be about more than the banner.
  const form = formOf(button);
  return !form || form === banner || [...around(form)].includes(banner);
}

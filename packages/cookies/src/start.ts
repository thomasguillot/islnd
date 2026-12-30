import { bannerOf, isAnswerable } from "./banner";
import { BUTTONS, isPressable, mayReject } from "./button";
import { around, nameOf } from "./elements";
import { isSignIn } from "./places";

/** The host of a shadow root or "", the buttons in it, the banners, and a pattern for the address or "". */
type Rule = [host: string, buttons: string, banners: string, url: string];

declare global {
  /** Those for pages or for frames. `hosts` is known apart, as most pages never need the rest. */
  var cookieRules: { hosts: string; rules: string };
  var signInPlaces: string[];
}

const LOOK_EVERY = 500;
const MOST_LOOKS = 60;
/** Buttons are often there before they work, and there is only one press. */
const STEADY_FOR = 1500;
const LATEST_READY = 5000;
/** A page that loads itself again after each answer would do so for good. */
const NOT_AGAIN_FOR = 60_000;
const NOTE = "cookie-banner-answered";

const isPage = window.top === window;
const isSigningIn = () => isSignIn(location.href, location.ancestorOrigins, signInPlaces);

const { hosts } = cookieRules;
let known: Rule[] | undefined;
const rules = () =>
  (known ??= (JSON.parse(cookieRules.rules) as Rule[]).filter(([, , , url]) => url === "" || new RegExp(url).test(location.href)));

/** The banners of these rules around a button they name, or null. */
function namedBy(button: Element, root: Document | ShadowRoot): string | null {
  const found = rules().filter(([host, buttons]) => {
    if (host ? !(root instanceof ShadowRoot && root.host.matches(host)) : root !== document) return false;
    return [...root.querySelectorAll(buttons)].some((one) => one === button || [...around(one)].includes(button));
  });
  return found.length > 0 ? found.map(([, , banners]) => banners).join() : null;
}

function find(): Element | null {
  const roots: (Document | ShadowRoot)[] = [document];
  if (hosts) for (const { shadowRoot } of document.querySelectorAll(hosts)) if (shadowRoot) roots.push(shadowRoot);
  for (const root of roots) {
    for (const button of root.querySelectorAll(BUTTONS)) {
      if (!mayReject(button)) continue;
      const named = namedBy(button, root);
      if (named === null || !isPressable(button)) continue;
      const banner = bannerOf(button, named);
      if (banner && isAnswerable(banner, button, !isPage)) return button;
    }
  }
  return null;
}

/** The page's own handlers run. What the web engine would do with a form afterwards doesn't happen. */
function press(button: Element) {
  const stop = (event: Event) => event.preventDefault();
  const form = [...around(button)].find((one) => nameOf(one) === "form");
  for (const target of [window, form]) target?.addEventListener("submit", stop, true);
  HTMLElement.prototype.click.call(button);
  for (const target of [window, form]) target?.removeEventListener("submit", stop, true);
}

/** Kept with the page, and only once it sees a press, so it learns nothing new from it. */
function wasAnswered(): boolean {
  const [address, time] = JSON.parse(sessionStorage.getItem(NOTE) ?? "[]");
  return address === location.href && Math.abs(Date.now() - time) < NOT_AGAIN_FOR;
}

const began = performance.now();
let last: Element | null = null;
let since = 0;
let looks = 0;

function look() {
  // The web engine all but stops the time of a page that isn't shown.
  if (document.hidden) return document.addEventListener("visibilitychange", tryToLook, { once: true });
  if (looks++ > MOST_LOOKS || isSigningIn()) return;
  const now = performance.now();
  const isReady = document.readyState === "complete" || now - began > LATEST_READY;
  const button = isReady ? find() : null;
  if (button !== last) since = now;
  last = button;
  if (!button || now - since < STEADY_FOR) return void setTimeout(tryToLook, LOOK_EVERY);
  if (wasAnswered()) return;
  sessionStorage.setItem(NOTE, JSON.stringify([location.href, Date.now()]));
  press(button);
}

/** An error nobody catches would reach the page, with the name of what failed in it. */
function tryToLook() {
  try {
    look();
  } catch {
    // Then the banner stays.
  }
}

if (/^https?:$/.test(location.protocol) && !isSigningIn() && (isPage || rules().length > 0)) tryToLook();

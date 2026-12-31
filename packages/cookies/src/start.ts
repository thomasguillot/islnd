import { bannerOf, isAnswerable } from "./banner";
import { BUTTONS, isKnownOther, isPressable, mayReject } from "./button";
import { formOf } from "./elements";
import { isSignIn } from "./places";

/**
 * The host of a shadow root or "", the buttons in it, the banners, a pattern for the address or "",
 * whether only a text about cookies will do, and whether the banner may be one the rule doesn't name.
 */
type Rule = [host: string, buttons: string, banners: string, url: string, isStrict: 0 | 1, mayClimb: 0 | 1];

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
/** One look may take this long, and goes on where it was the next time. */
const LOOK_AT_MOST = 8;
/** With more buttons than this that say they reject, it isn't a page with a banner but one with a list. */
const MOST_BUTTONS = 6;
/** A site that loads again after each answer would do so for good. */
const MOST_ANSWERS = 3;
const ANSWERS_IN = 60_000;
const NOTE = "cookie-banner-answered";

const isPage = window.top === window;
const isSigningIn = () => isSignIn(location.href, location.ancestorOrigins, signInPlaces);

const { hosts } = cookieRules;
let known: Rule[] | undefined;
const rules = () =>
  (known ??= (JSON.parse(cookieRules.rules) as Rule[]).filter(([, , , url]) => url === "" || new RegExp(url).test(location.href)));

/** Whether a rule means this button, or something in it. */
function isMeant(button: Element, [host, buttons]: Rule): boolean {
  const root = button.getRootNode();
  if (host ? !(root instanceof ShadowRoot && root.host.matches(host)) : root !== document) return false;
  return button.matches(buttons) || button.querySelector(buttons) !== null;
}

/** Asks for the rules that mean this button first, as reading what is around it takes long on a large page. */
const canBeRejected = (button: Element) =>
  rules().some((rule) => {
    if (!isMeant(button, rule)) return false;
    const [, , named, url, isStrict, mayClimb] = rule;
    const banner = bannerOf(button, named, mayClimb === 1);
    if (banner === null) return false;
    // "Consent" and "privacy" are about much more than cookies, so the rule has to be sure of its banner.
    const needsCookies = isStrict === 1 || (url === "" && !banner.matches(named));
    return isAnswerable(banner, button, needsCookies, !isPage);
  });

type Found = { button: Element | null; isDone: boolean; isHopeless: boolean };

function find(): Found {
  const roots: (Document | ShadowRoot)[] = [document];
  if (hosts) for (const { shadowRoot } of document.querySelectorAll(hosts)) if (shadowRoot) roots.push(shadowRoot);
  const rejecting: Element[] = [];
  const buttons = roots.flatMap((root) => [...root.querySelectorAll(BUTTONS)]);
  const until = performance.now() + LOOK_AT_MOST;
  for (const button of buttons) {
    if (isKnownOther(button)) continue;
    if (performance.now() > until) return { button: null, isDone: false, isHopeless: false };
    if (mayReject(button)) rejecting.push(button);
    if (rejecting.length > MOST_BUTTONS) return { button: null, isDone: true, isHopeless: true };
  }
  const button = rejecting.find((one) => isPressable(one) && canBeRejected(one)) ?? null;
  return { button, isDone: true, isHopeless: false };
}

const listen = EventTarget.prototype.addEventListener;
const ignore = EventTarget.prototype.removeEventListener;

/** The page's own handlers run. What the web engine would do with a form afterwards doesn't happen. */
function press(button: Element) {
  const stop = (event: Event) => event.preventDefault();
  const targets = [window, formOf(button)].filter((target) => target !== null);
  try {
    for (const target of targets) listen.call(target, "submit", stop, true);
    HTMLElement.prototype.click.call(button);
  } finally {
    for (const target of targets) ignore.call(target, "submit", stop, true);
  }
}

/** Kept with the site for this visit, and only once it sees a press, so it learns nothing new from it. */
function noteAnswer(): boolean {
  const noted: unknown = JSON.parse(sessionStorage.getItem(NOTE) ?? "[]");
  if (!Array.isArray(noted) || noted.length >= MOST_ANSWERS) return false;
  const lately = noted.filter((time) => Math.abs(Date.now() - time) < ANSWERS_IN);
  sessionStorage.setItem(NOTE, JSON.stringify([...lately, Date.now()]));
  return true;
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
  const { button, isDone, isHopeless } = isReady ? find() : { button: null, isDone: true, isHopeless: false };
  if (isHopeless) return;
  if (isDone && button !== last) since = now;
  if (isDone) last = button;
  if (!button || now - since < STEADY_FOR) return void setTimeout(tryToLook, LOOK_EVERY);
  if (noteAnswer()) press(button);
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

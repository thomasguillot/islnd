import AutoConsent from "@duckduckgo/autoconsent";
import type { Rules } from "./start";

/** For how long to look for a banner, and after which nothing is pressed any more. */
const LOOK_FOR = 30_000;
const PRESS_FOR = 45_000;
const MOST_PRESSES = 200;
/** A page that loads itself again after each answer would do so for good. */
const MOST_IN_A_ROW = 3;
const A_ROW = 60_000;
const NOTE = "cookie-banner-answered";

const nothing = async () => {};

/**
 * When this address was last answered. It is kept with the page, and only once the page has seen a
 * press, so it learns nothing new from it.
 */
function answersLately(): number[] {
  try {
    const [address, ...times]: unknown[] = JSON.parse(sessionStorage.getItem(NOTE) ?? "[]");
    const isLately = (time: unknown): time is number => typeof time === "number" && Math.abs(Date.now() - time) < A_ROW;
    return address === location.href ? times.filter(isLately).slice(-MOST_IN_A_ROW) : [];
  } catch {
    return [];
  }
}

function noteAnswer(before: number[]) {
  try {
    sessionStorage.setItem(NOTE, JSON.stringify([location.href, ...before, Date.now()]));
  } catch {
    // A page without storage of its own can't be followed.
  }
}

function classes(): Set<string> {
  const lists = new Set<string | null>();
  for (const element of document.getElementsByTagName("*")) lists.add(element.getAttribute("class"));
  return new Set([...lists].flatMap((list) => list?.split(/\s+/) ?? []));
}

/** Takes the rules out that ask for something this page has. */
function takeMarked(marked: Rules["marked"]): string[] {
  const names = classes();
  const isThere = (mark: string) =>
    mark.startsWith("#") ? document.getElementById(mark.slice(1)) !== null : names.has(mark.slice(1));
  const taken: string[] = [];
  for (let at = marked.length - 1; at >= 0; at--) {
    if (marked[at]![0].some(isThere)) taken.push(marked.splice(at, 1)[0]![1]);
  }
  return taken;
}

/** Looks for a banner that one of the rules knows, and rejects it. */
export function start(rules: string[], marked: Rules["marked"], isPage: boolean, isSigningIn: () => boolean) {
  const before = answersLately();
  if (before.length >= MOST_IN_A_ROW) return;

  const began = performance.now();
  const consent = new AutoConsent(nothing);
  const { domActions } = consent;
  let presses = 0;
  let hasStopped = false;

  // Every rule presses with this. The page doesn't see it, as it has a `click` of its own.
  const press = HTMLElement.prototype.click;
  function pressIfAllowed(this: HTMLElement) {
    if (hasStopped) return;
    // Only now, as most pages have no banner, and this knows the words of many languages.
    const { mayPress }: typeof import("./press") = require("./press");
    const mustSay = consent.foundCmp?.name.startsWith("?") ?? true;
    hasStopped =
      performance.now() - began > PRESS_FOR ||
      presses >= MOST_PRESSES ||
      isSigningIn() ||
      !mayPress(this, this.ownerDocument.location?.href ?? location.href, mustSay);
    if (hasStopped) return;
    if (presses++ === 0) noteAnswer(before);
    press.call(this);
  }
  HTMLElement.prototype.click = pressIfAllowed;

  // An error nobody catches here would reach the page, with the name of what failed in it.
  const orFail = <Args extends unknown[]>(run: (...args: Args) => Promise<boolean>) => {
    return async (...args: Args) => {
      try {
        return await run(...args);
      } catch {
        return false;
      }
    };
  };
  consent._start = orFail(consent._start.bind(consent));
  consent.handlePopup = orFail(consent.handlePopup.bind(consent));
  domActions.waitForThenClick = orFail(domActions.waitForThenClick.bind(domActions));

  const find = domActions.elementSelector.bind(domActions);
  domActions.elementSelector = (selector) => {
    const found = hasStopped ? [] : find(selector);
    // Some rules reach into a frame of the same origin, which has a `click` of its own too.
    const inside = found[0]?.ownerDocument.defaultView;
    if (inside && inside !== window) inside.HTMLElement.prototype.click = pressIfAllowed;
    return found;
  };
  const waitForMutation = domActions.waitForMutation.bind(domActions);
  domActions.waitForMutation = async (selector) => {
    if (hasStopped || performance.now() - began > LOOK_FOR) throw new Error("enough");
    return waitForMutation(selector, LOOK_FOR);
  };

  // The library would take the keyboard back from where the person went meanwhile.
  const restoreFocus = consent.restoreFocus.bind(consent);
  consent.restoreFocus = () => {
    const { activeElement, body } = document;
    if (isPage && (!activeElement || activeElement === body)) restoreFocus();
  };

  const add = (some: string) => consent.parseDeclarativeRules({ autoconsent: [], compact: JSON.parse(some) });
  rules.forEach(add);
  const findCmp = consent.findCmp.bind(consent);
  consent.findCmp = async (retries) => {
    takeMarked(marked).forEach(add);
    return findCmp(retries);
  };

  consent.initialize(
    {
      autoAction: "optOut",
      enablePrehide: false,
      enableCosmeticRules: false,
      enableGeneratedRules: false,
      enableHeuristicDetection: false,
      heuristicMode: "off",
      isMainWorld: false,
      logs: {
        lifecycle: false,
        rulesteps: false,
        detectionsteps: false,
        evals: false,
        errors: false,
        messages: false,
        waits: false,
      },
    },
    null,
  );
}

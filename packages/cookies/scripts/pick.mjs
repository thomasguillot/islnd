/** Splits at commas that aren't inside brackets or quotes. */
export function alternatives(selector) {
  const parts = [""];
  let depth = 0;
  let quote = "";
  for (let at = 0; at < selector.length; at++) {
    const letter = selector[at];
    if (letter === "\\") {
      parts[parts.length - 1] += letter + (selector[++at] ?? "");
      continue;
    }
    if (quote) quote = letter === quote ? "" : quote;
    else if (letter === '"' || letter === "'") quote = letter;
    else if (letter === "(" || letter === "[") depth++;
    else if (letter === ")" || letter === "]") depth--;
    if (letter === "," && depth === 0 && !quote) parts.push("");
    else parts[parts.length - 1] += letter;
  }
  return parts.map((part) => part.trim()).filter(Boolean);
}

const PRESSES = ["click", "waitForThenClick"];
const NAMES = ["exists", "visible", "waitFor", "waitForVisible"];
/** Never a button that rejects, whatever it says. */
const NOT_A_BUTTON = /(^|[\s>+~])label\b[^\s>+~]*$|(checkbox|radio)[^\s>+~]*$|:checked[^\s>+~]*$/;

/** Leads to more choices, saves them or accepts, by its name. Leaving these out only saves room. */
const IS_OTHER = /setting|prefer|manage|custom|config|option|detail|more|adjust|save|toggle|switch|allow-?all|accept-?all/i;
const REJECTS = /reject|refus|declin|den(y|ied)|necess|essential|required|without|minimal|(^|[^a-z])no([^a-z]|$)/i;

/** The element with the shadow root, if the selector goes through one, and what is looked for in it. */
function places(selector) {
  const chain = [selector].flat();
  const inside = chain.at(-1);
  if (inside.startsWith("xpath/")) return [];
  return alternatives(inside).map((part) => [...chain.slice(0, -1), part]);
}

function all(steps, names) {
  return (steps ?? []).flatMap((step) =>
    step.negated || step.check === "none"
      ? []
      : [
          ...names.filter((name) => step[name]).flatMap((name) => places(step[name])),
          ...all(step.if && [step.if], names),
          ...all(step.then, names),
          ...all(step.else, names),
          ...all(step.any, names),
        ],
  );
}

/** What a rule presses first, on each of its ways. All after that is in a dialog that isn't open yet. */
function first(steps) {
  const found = [];
  for (const step of steps ?? []) {
    const press = PRESSES.find((name) => step[name]);
    if (press) {
      found.push(...places(step[press]));
      if (!step.optional) return { found, hasPressed: true };
    }
    const ways = step.any ? step.any.map((one) => first([one])) : step.if ? [first(step.then), first(step.else)] : [];
    found.push(...ways.flatMap((way) => way.found));
    if (ways.length > 0 && ways.every(({ hasPressed }) => hasPressed)) return { found, hasPressed: true };
  }
  return { found, hasPressed: false };
}

const key = (place) => place.join(" >> ");
const once = (found) => [...new Map(found.map((place) => [key(place), place])).values()];
const isInReach = (place) => place.length <= 2 && !/iframe/i.test(place[0]);

const bare = (selector) => selector.replace(/:(not|has)\((?:[^()]|\([^()]*\))*\)/g, "");
/** IDs that any page or app may have, and that say nothing about what is in them. */
const COMMON_ID =
  /#(app|root|__next|__nuxt|main|content|container|wrapper|modal|dialog|popup|popin|notice|notification|banner|bar|aviso|colorbox|toast-container|notification-banner-container|bannerContent|shadowHost|opt-in|reject-all|rejectAll|rejectAllButton|cb-RejectAll|continueWithoutAccepting|deny_full_submit_1)(?![\w-])/gi;
const ABOUT_COOKIES =
  /cook[iy]|consent|gdpr|rgpd|rodo|dsgvo|lgpd|ccpa|cpra|cmp|privacy|datenschutz|dataprotection|tracking|kakor|kakev|galet|ciastecz|kvkk/i;
/** Makers of banners whose class names hold their own name. */
const MAKERS =
  /klaro|\bunic\b|osano|\bas-oil|avacy|brlbs|cassie|nesil|\bcval-|iubenda|macaron|orejime|\bstc-banner|\bt972__|T360|truste|axept|--ax-|\bzbc-|zbottom-cp|usercentrics|\buc-|fs-cc|fides|didomi|ketch|termsfeed|eccmm|\bch2-|cacsp|skcc|termly|cc_css_reboot|kaiserschmarn|wcpConsent|ytd-consent/i;

/** Whether a selector only fits something about cookies: 2 when it says so or has an ID, 1 when it names a maker. */
export function telling(selector) {
  const rest = bare(selector).replace(COMMON_ID, "");
  if (ABOUT_COOKIES.test(rest) || /#[\w\\-]/.test(rest)) return 2;
  return MAKERS.test(rest) ? 1 : 0;
}

/** What a selector for a button says about what is around it. */
export function surroundings(selector) {
  let depth = 0;
  let end = 0;
  for (let at = 0; at < selector.length; at++) {
    if (/[[(]/.test(selector[at])) depth++;
    if (/[\])]/.test(selector[at])) depth--;
    if (depth === 0 && /[\s>]/.test(selector[at])) end = at;
    if (depth === 0 && /[+~]/.test(selector[at])) return surroundings(selector.slice(0, at).trim());
  }
  return selector.slice(0, end).replace(/[\s>]+$/, "");
}

/**
 * Where a rule of the library looks for the button, and what it names as the banner, or null if it has
 * nothing to press. Which button rejects, the buttons' own words say.
 */
export function pick(rule) {
  if (rule.name.startsWith("auto_") || rule.cosmetic) return null;
  const accepts = new Set(all(rule.optIn, PRESSES).map(key));
  const isUsable = (place) => {
    const end = place.at(-1).split(/[\s>+~]+(?![^[(]*[\])])/).at(-1).replace(/:not\(.*\)/g, "");
    const isKnown = NOT_A_BUTTON.test(place.at(-1)) || (IS_OTHER.test(end) && !REJECTS.test(end));
    return isInReach(place) && !accepts.has(key(place)) && !isKnown;
  };
  const buttons = once(first(rule.optOut).found).filter(isUsable);
  if (buttons.length === 0) return null;
  const banners = once(all([...rule.detectPopup, ...rule.detectCmp], NAMES)).filter(isInReach);
  const { urlPattern = "", main = true, frame = false } = rule.runContext ?? {};
  return { name: rule.name, url: urlPattern, main, frame, buttons, banners };
}

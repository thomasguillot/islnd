import { isSignIn } from "./places";

/**
 * Rules as JSON, so that only those a page may need are read. First comes what one of them asks for:
 * an ID or a class for `marked`, a part of the address for `sites`.
 */
export type Rules = { always: string; marked: [string[], string][]; sites: [string[], string][] };

declare global {
  var pageRules: Rules | undefined;
  var frameRules: Rules;
  var signInPlaces: string[];
}

const isSigningIn = () => isSignIn(location.href, location.ancestorOrigins, signInPlaces);

const isPage = window.top === window;
/** Sourcepoint shows its banners in frames of any host, and the library knows them by their address. */
const isSourcepoint = /[?&](message_id|requestUUID|consentUUID)=/.test(location.search) || /^ccpa-/.test(location.hostname);

if (/^https?:$/.test(location.protocol) && !isSigningIn()) {
  const { always, marked, sites } = (isPage && globalThis.pageRules) || frameRules;
  const rules = sites.filter(([parts]) => parts.some((part) => location.href.includes(part))).map(([, rule]) => rule);
  if (isPage) rules.push(always);
  if (rules.length > 0 || isSourcepoint) {
    // Most frames get no further, and then the library isn't run at all.
    const { start }: typeof import("./reject") = require("./reject");
    try {
      start(rules, marked, isPage, isSigningIn);
    } catch {
      // The page would hear of it.
    }
  }
}
delete globalThis.pageRules;

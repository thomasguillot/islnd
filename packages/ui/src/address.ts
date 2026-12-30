/// <reference path="./punycode.d.ts" />
import { toUnicode } from "punycode/punycode.es6.js";

const hasScheme = /^[a-z\d+.-]+:\/\//i;

/**
 * What the person typed as an address, or null when it can't be one. It refuses what parse_address
 * in the core refuses, so that the person hears of it at once.
 */
export function readAddress(text: string): URL | null {
  const address = text.trim();
  if (/\s/.test(address)) return null;
  let url: URL;
  try {
    url = new URL(hasScheme.test(address) ? address : `https://${address}`);
  } catch {
    return null;
  }

  const typed = typedHost(address).replace(/\.$/, "");
  const host = url.hostname.replace(/\.$/, "");
  const local = host === "localhost";
  const secure =
    url.protocol === "https:" || (url.protocol === "http:" && (local || host === "127.0.0.1" || host.endsWith(".test")));
  const dotted = host.includes(".") && host.split(".").every(Boolean);
  const signedIn = url.username !== "" || url.password !== "";
  // The parser turns "1234" or "1.1" into another IPv4 address, so what was typed counts too.
  const rewritten = /^\d+\.\d+\.\d+\.\d+$/.test(url.hostname) && url.hostname !== typed;
  const typedInFull = url.hostname === "localhost" || typed.includes(".");

  return secure && (local || dotted) && !signedIn && typedInFull && !rewritten ? url : null;
}

function typedHost(address: string): string {
  const rest = hasScheme.test(address) ? address.slice(address.indexOf("://") + 3) : address;
  const authority = rest.replace(/^[/\\]+/, "").split(/[/\\?#]/)[0]!;
  return authority.slice(authority.lastIndexOf("@") + 1).split(":")[0]!;
}

/** An international host in its own letters instead of "xn--". */
export function readableHost(host: string): string {
  try {
    return toUnicode(host);
  } catch {
    return host;
  }
}

/** The host without www, or what was typed as long as it has none. */
export function hostOf(text: string): string {
  const url = readAddress(text);
  return url ? readableHost(url.hostname.replace(/^www\./, "")) : text.trim();
}

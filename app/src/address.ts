import { presets, type Preset } from "@islnd/ui";

const mostSuggestions = 5;

/** What the person typed as an address, or null when it can't be one. The maker has the last word. */
export function readAddress(text: string): URL | null {
  const address = text.trim();
  if (/\s/.test(address)) return null;
  try {
    const url = new URL(/^[a-z\d+.-]+:\/\//i.test(address) ? address : `https://${address}`);
    return url.hostname.includes(".") || url.hostname === "localhost" ? url : null;
  } catch {
    return null;
  }
}

/** The host without www, or what was typed as long as it has none. */
export function hostOf(text: string): string {
  return readAddress(text)?.hostname.replace(/^www\./, "") ?? text.trim();
}

/** An address without what goes without saying. */
export const shorten = (url: string) => url.replace(/^https:\/\//, "").replace(/^((?:http:\/\/)?[^/]+)\/$/, "$1");

export const isSameAddress = (one: string, other: string) =>
  one === other || (readAddress(one)?.href ?? one) === readAddress(other)?.href;

export const presetAt = (address: string): Preset | null =>
  presets.find(({ url }) => isSameAddress(url, address)) ?? null;

/** What the known site at an address does. Goes by the host, as the maker does. */
export function supportsAt(address: string): NonNullable<Preset["supports"]> {
  const host = readAddress(address)?.hostname.replace(/\.$/, "");
  return presets.find(({ url, supports }) => supports && new URL(url).hostname === host)?.supports ?? {};
}

/** Known sites whose name or address has the text in it, the closest first. */
export function suggest(text: string): Preset[] {
  const wanted = text.trim().toLowerCase().replace(/^https?:\/\//, "").replace(/^www\./, "");
  if (!wanted) return [];
  const rank = ({ name, url }: Preset) => {
    const address = shorten(url).replace(/^www\./, "");
    if (name.toLowerCase().startsWith(wanted)) return 0;
    if (address.startsWith(wanted)) return 1;
    return name.toLowerCase().includes(wanted) || address.includes(wanted) ? 2 : 3;
  };
  return presets
    .map((preset) => ({ preset, rank: rank(preset) }))
    .filter((found) => found.rank < 3)
    .sort((a, b) => a.rank - b.rank)
    .slice(0, mostSuggestions)
    .map((found) => found.preset);
}

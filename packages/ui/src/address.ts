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

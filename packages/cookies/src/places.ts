/** Null for what isn't an address. `URL.parse` is newer than the oldest macOS islnd runs on. */
export function toUrl(address: string, base?: string): URL | null {
  try {
    return new URL(address, base);
  } catch {
    return null;
  }
}

/**
 * Whether people sign in here. An entry is a host with its subdomains, or a host with a path, as
 * `github.com/login`. A frame inside such a page counts too.
 */
export function isSignIn(address: string, around: Iterable<string>, places: readonly string[]): boolean {
  const { hostname, pathname } = new URL(address);
  const hosts = [hostname, ...[...around].map((origin) => toUrl(origin)?.hostname ?? "")];
  return places.some((place) => {
    const slash = place.indexOf("/");
    if (slash >= 0) return hostname === place.slice(0, slash) && pathname.startsWith(place.slice(slash));
    return hosts.some((host) => host === place || host.endsWith(`.${place}`));
  });
}

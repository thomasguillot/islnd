// Everything git would take is public once it is pushed.
import { readFileSync } from "node:fs";
import { relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { repoFiles } from "./check-registry.mjs";

const LOCKFILE = /(^|\/)(pnpm-lock\.yaml|package-lock\.json|yarn\.lock|Cargo\.lock)$/;
const PACKAGES = /^(registry\.npmjs\.org|github\.com|(index\.|static\.)?crates\.io)$/;
const NPM = /^(registry\.npmjs\.org|localhost|127\.0\.0\.1|.+\.test)$/;
const INSIDE = /\.(internal|intranet|local|lan|corp|home\.arpa)$/;

const HOST = String.raw`https?:\/\/(?:[^\s/@"']+@)?([\w.-]+)`;
const ADDRESS = new RegExp(HOST, "gi");
const TARBALL = new RegExp(String.raw`${HOST}[^\s"']*\.tgz`, "gi");
const REGISTRY = new RegExp(String.raw`registry["']?\s*[:=]\s*["']?${HOST}`, "gi");

const STAND_INS = ["me", "ann"];

const PLACES = [
  [/^docs\//, "docs/ is for local notes"],
  [/(^|\/)\.(?!(github|well-known)\/)[^/]+\//, "a dot folder"],
  [/\.(key|pem|p8|p12|pfx|keychain|keychain-db|mobileprovision)$/i, "a key"],
  [/(^|\/)(\.env(\.[^/]+)?|id_(rsa|dsa|ecdsa|ed25519))$/, "a key"],
];

// Copied from the kit or written by Tailwind.
const KIT = /^packages\/glass\/kit[\w-]*\.css$/;

export const misplaced = (name) => PLACES.filter(([place]) => place.test(name)).map(([, why]) => why);

export function privateHosts(name, text) {
  const hosts = (pattern) => [...text.matchAll(pattern)].map(([, host]) => host.toLowerCase());
  const found = [
    ...hosts(ADDRESS).filter((host) => INSIDE.test(host) || (LOCKFILE.test(name) && !PACKAGES.test(host))),
    ...[...hosts(TARBALL), ...hosts(REGISTRY)].filter((host) => !NPM.test(host)),
  ];
  return [...new Set(found)].map((host) => `the host ${host}`);
}

export const personalPaths = (text) =>
  [...new Set([...text.matchAll(/\/Users\/([\w.-]+)/g)].filter(([, who]) => !STAND_INS.includes(who)).map(([path]) => path))].map(
    (path) => `the path ${path}`,
  );

export function cssComments(name, text) {
  const styles = name.endsWith(".css")
    ? [text]
    : /\.(astro|html)$/.test(name)
      ? [...text.matchAll(/<style[^>]*>([^]*?)<\/style>/g)].map(([, css]) => css)
      : [];
  const parts = /"(?:\\[^]|[^"\\])*"|'(?:\\[^]|[^'\\])*'|url\([^"')]*\)|(\/\*)/g;
  const found = !KIT.test(name) && styles.some((css) => [...css.matchAll(parts)].some(([, comment]) => comment));
  return found ? ["a comment in CSS"] : [];
}

export const problems = (name, text) => [
  ...misplaced(name),
  ...privateHosts(name, text),
  ...personalPaths(text),
  ...cssComments(name, text),
];

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = fileURLToPath(new URL("..", import.meta.url));
  const found = repoFiles(root).flatMap((file) => {
    const name = relative(root, file);
    return problems(name, readFileSync(file, "latin1")).map((problem) => `  ${name}: ${problem}`);
  });
  if (found.length > 0) {
    console.error(`This must not be in a public repo:\n${found.join("\n")}`);
    process.exit(1);
  }
}

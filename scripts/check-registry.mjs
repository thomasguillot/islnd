// The address of a private package registry must not leave this Mac in a file or an app.
import { execFileSync } from "node:child_process";
import { lstatSync, readFileSync, readdirSync, readlinkSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const PUBLIC = "registry.npmjs.org";
const LOCAL = /^(127\.0\.0\.1|localhost|\[::1\])$/;

export function addresses(config) {
  const found = Object.entries(config)
    .filter(([key]) => key === "registry" || key.endsWith(":registry"))
    .map(([, value]) => new URL(value))
    .filter(({ hostname }) => hostname !== PUBLIC)
    // On its own a local host name is in plenty of files.
    .map(({ hostname, host }) => (LOCAL.test(hostname) ? host : hostname));
  return [...new Set(found)];
}

function files(path) {
  const stat = lstatSync(path);
  if (stat.isDirectory()) return readdirSync(path).flatMap((name) => files(join(path, name)));
  return stat.isFile() || stat.isSymbolicLink() ? [path] : [];
}

/** What git keeps of a file. Of a link, that is where it points. */
export const contents = (file) => (lstatSync(file).isSymbolicLink() ? Buffer.from(readlinkSync(file)) : readFileSync(file));

export function holding(paths, wanted) {
  return paths.flatMap(files).filter((file) => {
    const bytes = contents(file);
    return wanted.some((address) => bytes.includes(address));
  });
}

/** What git would take: tracked files and new ones that aren't ignored. */
export function repoFiles(root) {
  return execFileSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], { cwd: root, encoding: "utf8" })
    .split("\0")
    .filter(Boolean)
    .map((name) => join(root, name))
    .filter((file) => {
      try {
        const stat = lstatSync(file);
        return stat.isFile() || stat.isSymbolicLink();
      } catch {
        return false;
      }
    });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = fileURLToPath(new URL("..", import.meta.url));
  const config = execFileSync("npm", ["config", "list", "--json"], { cwd: root, encoding: "utf8" });
  const wanted = addresses(JSON.parse(config));
  const found = holding([...repoFiles(root), ...process.argv.slice(2)], wanted);
  if (found.length > 0) {
    console.error(`A private registry's address is in:\n${found.map((file) => `  ${file}`).join("\n")}`);
    process.exit(1);
  }
}

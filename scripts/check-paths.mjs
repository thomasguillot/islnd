// A program must not say who built it.
import { homedir, userInfo } from "node:os";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { holding } from "./check-registry.mjs";

export const personal = (account, home) => [`/Users/${account}`, `${home}/`];

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const found = holding(process.argv.slice(2), personal(userInfo().username, homedir()));
  if (found.length > 0) {
    console.error(`A path with the account name is in:\n${found.map((file) => `  ${file}`).join("\n")}`);
    process.exit(1);
  }
}

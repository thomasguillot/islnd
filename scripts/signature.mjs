// Installed copies of islnd refuse an update that was signed with another key, or for another
// version. That has to come out before it is published.
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const lines = (wrapped) => Buffer.from(wrapped.trim(), "base64").toString("utf8").split("\n");
const ED25519 = Buffer.from("302a300506032b6570032100", "hex");

/** Says what is wrong with a signature, or null. Both the key and the signature are as Tauri writes them. */
export function problem({ file, signature, key, version }) {
  const own = Buffer.from(lines(key)[1] ?? "", "base64");
  if (own.length !== 42) return "the public key can't be read";
  const [, first = "", comment = "", second = ""] = lines(signature);
  const signed = Buffer.from(first, "base64");
  if (signed.length !== 74 || signed.toString("latin1", 0, 2) !== "ED") return "the signature can't be read";
  if (!signed.subarray(2, 10).equals(own.subarray(2, 10))) return "it was signed with another key than the public key in tauri.conf.json";
  const publicKey = createPublicKey({ key: Buffer.concat([ED25519, own.subarray(10)]), format: "der", type: "spki" });
  const seal = signed.subarray(10);
  if (!verify(null, createHash("blake2b512").update(file).digest(), publicKey, seal)) return "it doesn't belong to the file";
  const trusted = comment.replace(/^trusted comment: /, "");
  if (!verify(null, Buffer.concat([seal, Buffer.from(trusted)]), publicKey, Buffer.from(second, "base64"))) return "its comment was changed";
  if (!trusted.split("\t").includes(`version:${version}`)) return `it isn't signed for version ${version}`;
  return null;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [file, version] = process.argv.slice(2);
  const config = JSON.parse(readFileSync(new URL("../app/src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  const found = problem({
    file: readFileSync(file),
    signature: readFileSync(`${file}.sig`, "utf8"),
    key: config.plugins.updater.pubkey,
    version,
  });
  if (found) {
    console.error(`The signature of ${file} can't be used: ${found}.`);
    process.exit(1);
  }
}

import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { test } from "node:test";
import { problem } from "./signature.mjs";

const wrap = (...lines) => Buffer.from(`${lines.join("\n")}\n`).toString("base64");

function keys(id) {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const raw = publicKey.export({ format: "der", type: "spki" }).subarray(-32);
  const name = Buffer.from(id);
  return { privateKey, name, key: wrap("untrusted comment: key", Buffer.concat([Buffer.from("Ed"), name, raw]).toString("base64")) };
}

function signature({ privateKey, name }, file, comment, sealed = comment) {
  const seal = sign(null, createHash("blake2b512").update(file).digest(), privateKey);
  const all = sign(null, Buffer.concat([seal, Buffer.from(sealed)]), privateKey);
  const first = Buffer.concat([Buffer.from("ED"), name, seal]).toString("base64");
  return wrap("untrusted comment: signature", first, `trusted comment: ${comment}`, all.toString("base64"));
}

test("only a signature for this file, key and version is good", () => {
  const [own, other] = [keys("8 bytes."), keys("others..")];
  const file = Buffer.from("the update");
  const comment = "timestamp:1\tfile:islnd.app.tar.gz\tversion:1.2.0";
  const look = (more) => problem({ file, signature: signature(own, file, comment), key: own.key, version: "1.2.0", ...more });
  assert.equal(look({}), null);
  assert.match(look({ key: other.key }), /another key/);
  assert.match(look({ file: Buffer.from("changed") }), /belong/);
  assert.match(look({ version: "1.2.1" }), /1\.2\.1/);
  assert.match(look({ signature: signature(own, file, comment, "timestamp:1") }), /comment/);
  assert.match(look({ signature: signature(own, file, "timestamp:1") }), /version/);
  assert.match(look({ signature: "" }), /can't be read/);
  assert.match(look({ key: "PLACEHOLDER" }), /public key can't be read/);
});

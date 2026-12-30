import { expect, test } from "vitest";
import { say } from "./label";

test.each([
  ["Reject all", "rejects"],
  ["Alle ablehnen", "rejects"],
  ["Tout refuser", "rejects"],
  ["Continue without accepting", "rejects"],
  ["Accept only necessary cookies", "rejects"],
  ["Cookie settings", "leads"],
  ["Confirm my choices", "leads"],
  ["Auswahl speichern", "leads"],
  ["Accept all", "accepts"],
  ["Alle akzeptieren", "accepts"],
  ["Tout accepter", "accepts"],
  ["OK", "accepts"],
  ["Got it", "accepts"],
  ["Close", "accepts"],
  ["Continue", "accepts"],
  ["Reject and subscribe", "accepts"],
  ["Accept all or reject all", "accepts"],
  ["Weather", "unknown"],
])("%s: %s", (text, meaning) => {
  expect(say([text])).toBe(meaning);
});

test("what a person reads comes before what is hidden", () => {
  expect(say(["Reject", "Close"])).toBe("rejects");
  expect(say(["Accept", "Reject"])).toBe("accepts");
  expect(say(["×", "Close"])).toBe("accepts");
  expect(say([])).toBe("unknown");
});

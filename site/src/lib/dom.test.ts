import { expect, it } from "vitest";
import { setText } from "./dom";

it("writes a text only when it changes, so a live region isn't read again", () => {
  let writes = 0;
  let text = "same";
  const element = {
    get textContent() {
      return text;
    },
    set textContent(next: string) {
      writes += 1;
      text = next;
    },
  };
  setText(element, "same");
  setText(element, "other");
  setText(element, "other");
  expect([writes, text]).toEqual([1, "other"]);
});

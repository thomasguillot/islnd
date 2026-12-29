import { experimental_AstroContainer as AstroContainer } from "astro/container";
import { beforeAll, describe, expect, it } from "vitest";
import Maker from "./Maker.astro";

let maker: string;

beforeAll(async () => {
  const container = await AstroContainer.create();
  maker = await container.renderToString(Maker);
});

const tags = (html: string, pattern: RegExp) => html.match(pattern) ?? [];

describe("the maker", () => {
  it("keeps the browser from restoring a picked icon or color the script doesn't know", () => {
    const radios = tags(maker, /<input type="radio"[^>]*>/g);
    expect(radios.length).toBeGreaterThan(20);
    for (const radio of radios) expect(radio).toContain('autocomplete="off"');
  });

  it("reads the Dock as one picture, not a list of empty items", () => {
    expect(maker).toMatch(/<div class="dock" role="img" aria-label="[^"]+"/);
    expect(maker.slice(maker.indexOf('class="dock"'), maker.indexOf('class="result"'))).not.toMatch(/<(ul|li)/);
  });
});

import { experimental_AstroContainer as AstroContainer } from "astro/container";
import { topics } from "@islnd/help";
import { BackButton } from "../glass/BackButton";
import { AddressField, NameField } from "../glass/fields";
import { HeroButtons } from "../glass/HeroButtons";
import { stylesOf } from "../glass/html";
import { beforeAll, describe, expect, it } from "vitest";
import Accounts from "./Accounts.astro";
import Answers from "./Answers.astro";
import Grid from "./Grid.astro";
import Hero from "./Hero.astro";
import Maker from "./Maker.astro";

let hero: string;
let maker: string;
let accounts: string;
let answers: string;
let grid: string;

beforeAll(async () => {
  const container = await AstroContainer.create();
  hero = await container.renderToString(Hero);
  maker = await container.renderToString(Maker);
  accounts = await container.renderToString(Accounts);
  grid = await container.renderToString(Grid);
  answers = await container.renderToString(Answers);
});

const tags = (html: string, pattern: RegExp) => html.match(pattern) ?? [];

describe("the glass", () => {
  it("is in the page before any script runs", () => {
    expect(hero).toMatch(/<a [^>]*href="[^"]+\/releases\/latest"[^>]*>.*Download for Mac<\/a>/s);
    expect(hero).toMatch(/<a [^>]*href="[^"]+"[^>]*>.*View on GitHub<\/a>/s);
    expect(maker).toMatch(/<input [^>]*id="address"[^>]*value="postcard\.example"/);
    expect(maker).toMatch(/<input [^>]*id="app-name"[^>]*value="Postcard"/);
  });

  it("brings no style attributes, which the policy refuses", () => {
    expect(hero + maker).not.toMatch(/ style=/);
  });

  it("puts in style attributes only what the stylesheets say too", () => {
    const styles = [HeroButtons, BackButton, AddressField, NameField].flatMap(stylesOf);
    expect([...new Set(styles)].sort()).toEqual([
      "height:40px;padding-left:16px;padding-right:16px",
      "position:absolute;z-index:-1;max-width:none;pointer-events:none;width:0;height:0",
    ]);
  });
});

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

describe("the made-up mail", () => {
  it("is hidden inside the pictures of it", () => {
    expect(maker).toMatch(/<div class="postcard" aria-hidden="true"/);
    expect(maker).toMatch(/<div class="skeleton" hidden(="")? aria-hidden="true"/);
    expect(maker).not.toContain("<h3");
    expect(tags(accounts, /<div class="contents" aria-hidden="true"/g)).toHaveLength(2);
  });
});

describe("the two accounts", () => {
  it("are in the same window, apart from the name", () => {
    const rows = tags(accounts, /<div class="toolbar".*?(?=<div class="banner")/gs).map((row) => row.replace(/<strong[^>]*>[^<]*<\/strong>/, ""));
    expect(rows).toHaveLength(2);
    expect(rows[0]).toBe(rows[1]);
  });
});

describe("islnd's own window", () => {
  it("is one picture, whose first app is the visitor's", () => {
    expect(tags(grid, /role="img" aria-label="[^"]+"/g)).toHaveLength(1);
    expect(tags(grid, /<div class="contents" aria-hidden="true"/g)).toHaveLength(1);
    expect(tags(grid, /data-your-icon/g)).toHaveLength(1);
    expect(tags(grid, /data-app-name/g)).toHaveLength(1);
    expect(grid.indexOf("data-app-name")).toBeLessThan(grid.indexOf("Postcard Home"));
  });
});

describe("the help", () => {
  const questions = topics.flatMap((topic) => topic.questions);

  it("has every question of the app, each with a link to itself", () => {
    expect(tags(answers, /<h3/g)).toHaveLength(questions.length);
    for (const { id } of questions) {
      expect(tags(answers, new RegExp(`id="${id}"`, "g"))).toHaveLength(1);
      expect(tags(answers, new RegExp(`<h3><a href="#${id}">`, "g"))).toHaveLength(1);
    }
  });

  it("shows the names of controls without the asterisks around them", () => {
    expect(answers).toContain("<b>Block ads and trackers</b>");
    expect(answers).not.toMatch(/\*|'/);
  });
});

import { describe, expect, it, vi } from "vitest";
import { findSymbol, searchSymbols } from "./phosphor";
import data from "../../data/phosphor-fill.json";

const names = (query: string) => searchSymbols(query).map((symbol) => symbol.name);

describe("the symbol data", () => {
  it("holds every symbol with only what is needed", () => {
    expect(data).toHaveLength(1512);
    expect(new Set(data.map((symbol) => symbol.name)).size).toBe(1512);
    for (const symbol of data) {
      expect(Object.keys(symbol)).toEqual(["name", "label", "tags", "path"]);
      expect(symbol.path).toMatch(/^M[\d\s.,a-zA-Z-]+$/);
      expect(symbol.tags.join()).not.toMatch(/\*/);
    }
  });
});

describe("searchSymbols", () => {
  it("searches tags as well as names", () => {
    expect(names("money")).toEqual(expect.arrayContaining(["wallet", "bank"]));
  });

  it("puts the exact name first, then names that start with it", () => {
    expect(names("bank")[0]).toBe("bank");
    expect(names("money")[0]).toBe("money");
    expect(names("chat")[0]).toBe("chat");
    expect(names("envelope").slice(0, 4).every((name) => name.startsWith("envelope"))).toBe(true);
  });

  it("puts an exact tag next, everyday symbols first", () => {
    const found = names("mail");
    expect(found[0]).toBe("mailbox");
    expect(found[1]).toBe("envelope");
  });

  it("forgives plurals, hyphens, case and accents", () => {
    expect(names("wallets")[0]).toBe("wallet");
    expect(names("boxes")).toContain("package");
    expect(names("batteries")).toContain("battery-full");
    for (const query of ["credit-card", "credit card", "creditcard", "Credit  Cards", " CRÉDIT-CARD "]) {
      expect(names(query)[0]).toBe("credit-card");
    }
    expect(names("e-mail")).toContain("envelope");
    expect(names("bookmark")).toContain("bookmarks");
  });

  it("finds the singular behind each kind of plural", () => {
    const plurals = {
      cookies: "cookie", taxis: "taxi", hoodies: "hoodie", beanies: "beanie", martinis: "martini",
      houses: "house", suitcases: "suitcase", watches: "watch", batteries: "battery-full",
      buses: "bus", keys: "key",
    };
    for (const [plural, name] of Object.entries(plurals)) {
      expect(names(plural).slice(0, 3), plural).toContain(name);
    }
    expect(names("houses")[0]).toBe("house");
    expect(names("suitcases")[0]).toBe("suitcase");
    expect(names("bus")[0]).toBe("bus");
  });

  it("matches every word, in any order", () => {
    expect(names("card credit")[0]).toBe("credit-card");
    expect(names("arrow up")[0]).toBe("arrow-up");
    expect(names("up arrow")[0]).toBe("arrow-up");
    expect(names("credit zebra")).toEqual([]);
  });

  it("starts with every symbol, everyday ones first, and finds nothing for nonsense", () => {
    const all = names("  ");
    expect(all).toHaveLength(1512);
    expect(new Set(all).size).toBe(1512);
    expect(all.slice(0, 3)).toEqual(["globe", "envelope", "chat-circle"]);
    expect(all.slice(48, 50)).toEqual(["acorn", "address-book"]);
    expect(names("-")).toEqual(all);
    expect(names("zzxxqq")).toEqual([]);
  });

  it("compares each name and tag only a few times", () => {
    const fields = data.reduce((sum, symbol) => sum + 1 + symbol.tags.length, 0);
    for (const query of ["a", "money", "credit cards", "arrow circle up right", "zzxxqq"]) {
      const compare = vi.spyOn(String.prototype, "startsWith");
      searchSymbols(query);
      const { length } = compare.mock.calls;
      compare.mockRestore();
      expect(length, query).toBeGreaterThan(0);
      expect(length, query).toBeLessThan(fields * 12);
    }
  });
});

describe("findSymbol", () => {
  it("only knows real names", () => {
    expect(findSymbol("globe")?.label).toBe("Globe");
    expect(findSymbol("constructor")).toBeUndefined();
  });
});

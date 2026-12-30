import type { PreparedPicture } from "@islnd/ui";
import { describe, expect, test } from "vitest";
import { firstChoice, iconFor, type IconSources } from "./choice";

const sources: IconSources = { kept: null, preset: null, site: null, name: "Example", host: "example.com" };
const prepared: PreparedPicture = { dataUrl: "whole", ownTile: "tile", fit: "fill", tile: "white", canFill: true };

describe("a picture that brings its own tile", () => {
  const shown = (kind: "site" | "picture", fit: PreparedPicture["fit"]) => {
    const choice = { ...firstChoice(sources), kind };
    const icon =
      kind === "site"
        ? iconFor({ ...choice, siteFit: fit }, { ...sources, site: prepared })
        : iconFor({ ...choice, picture: { ...prepared, fit } }, sources);
    return "spec" in icon && icon.spec;
  };

  test.each(["site", "picture"] as const)("fills the icon with that, and is whole otherwise, from a %s", (kind) => {
    expect(shown(kind, "fill")).toMatchObject({ dataUrl: "tile", fit: "fill" });
    expect(shown(kind, "inset")).toMatchObject({ dataUrl: "whole", fit: "inset" });
  });
});

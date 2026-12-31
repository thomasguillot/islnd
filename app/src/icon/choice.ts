import {
  isCustomColor,
  isFinished,
  letterOf,
  pictureFor,
  presetIcon,
  tileColors,
  type Color,
  type HexColor,
  type IconSpec,
  type PreparedPicture,
  type Preset,
  type TileColor,
} from "@islnd/ui";
import { readDesign, type Design } from "./design";

export const iconKinds = ["site", "symbol", "letter", "picture"] as const;
export type IconKind = (typeof iconKinds)[number];

/** What was picked for each kind, so that nothing is lost on the way from one to another. */
export type IconChoice = {
  kind: IconKind;
  /** Shown for as long as the picked kind has nothing to show, like a site that hasn't answered. */
  before: IconKind;
  symbol: { name: string; path: string };
  /** Null takes the first letter of the name. */
  letter: string | null;
  color: Color;
  /** The last color of the person's own, to go back to after trying one of the ten. */
  custom: HexColor | null;
  picture: PreparedPicture | null;
  /** Null takes what suits the site's icon. */
  siteFit: PreparedPicture["fit"] | null;
};

/** The icon an app has now. */
export type Kept = { picture: string | null; kind: IconKind; design: Design | null };

export type IconSources = {
  kept: Kept | null;
  preset: Preset | null;
  site: PreparedPicture | null;
  name: string;
  host: string;
};

export type Icon =
  | { from: "kept"; picture: string | null }
  | { from: "preset"; preset: Preset }
  | { from: IconKind; spec: IconSpec; design: Design };

const hostColors = tileColors.filter((color) => color !== "white");

/** Always the same color for the same host. */
export function colorFor(host: string): TileColor {
  let sum = 0;
  for (const letter of host) sum = (sum * 31 + letter.codePointAt(0)!) % 65_521;
  return hostColors[sum % hostColors.length]!;
}

export function keptIcon(picture: string | null, preset: string | null, design: unknown, name: string): Kept {
  const known = readDesign(design, name);
  return { picture, kind: known?.kind ?? (preset ? "site" : "picture"), design: known };
}

export function firstChoice({ kept, preset, host }: IconSources): IconChoice {
  const choice: IconChoice = {
    kind: "site",
    before: "letter",
    symbol: { name: "globe", path: "" },
    letter: null,
    color: colorFor(host),
    custom: null,
    picture: null,
    siteFit: null,
  };
  const design = kept?.design;
  if (design?.kind === "symbol" || design?.kind === "letter") {
    const { color } = design;
    const own = { ...choice, kind: design.kind, color, custom: isCustomColor(color) ? color : null };
    if (design.kind === "symbol") return { ...own, symbol: { name: design.name, path: "" } };
    return { ...own, letter: design.picked ? design.letter : null };
  }
  if (kept) return { ...choice, kind: kept.kind };
  if (!preset) return choice;
  const symbol = { name: preset.symbol, path: presetIcon(preset).path };
  return { ...choice, kind: isFinished(preset) ? "site" : "symbol", symbol, color: preset.color };
}

export function canShow(kind: IconKind, { picture }: IconChoice, { kept, preset, site }: IconSources): boolean {
  if (kind === "site") return Boolean(site || kept?.kind === "site" || (preset && isFinished(preset)));
  if (kind === "picture") return Boolean(picture || kept?.kind === "picture");
  return true;
}

export function pickKind(choice: IconChoice, kind: IconKind, sources: IconSources): IconChoice {
  return { ...choice, kind, before: canShow(choice.kind, choice, sources) ? choice.kind : choice.before };
}

/** The letter that was picked, or else the one that the name or the host gives. */
export const letterFor = ({ letter }: IconChoice, { name, host }: IconSources) =>
  letter ?? letterOf(name, host);

/** The icon that a choice comes to with what is known by now. */
export function iconFor(choice: IconChoice, sources: IconSources): Icon {
  const { kept, preset, site } = sources;
  const { color, symbol, picture } = choice;
  const kind = canShow(choice.kind, choice, sources) ? choice.kind : choice.before;

  if (kind === "site" || kind === "picture") {
    const shown = kind === "picture" ? picture : site && { ...site, fit: choice.siteFit ?? site.fit };
    if (shown) {
      const { fit, tile } = shown;
      const dataUrl = pictureFor(shown, fit);
      return { from: kind, spec: { kind: "picture", dataUrl, fit, tile }, design: { kind, fit, tile } };
    }
    if (kept?.kind === kind) return { from: "kept", picture: kept.picture };
    if (preset && kind === "site") return { from: "preset", preset };
  }

  if (kind === "symbol") {
    const design: Design = { kind, name: symbol.name, color };
    if (isSame(design, kept?.design)) return { from: "kept", picture: kept!.picture };
    return { from: kind, spec: { kind, path: symbol.path, color }, design };
  }
  const letter = letterFor(choice, sources);
  const design: Design = { kind: "letter", letter, color, picked: choice.letter !== null };
  if (isSame(design, kept?.design)) return { from: "kept", picture: kept!.picture };
  return { from: "letter", spec: { kind: "letter", letter, color }, design };
}

const isSame = (one: Design, other: Design | null | undefined) => JSON.stringify(one) === JSON.stringify(other);

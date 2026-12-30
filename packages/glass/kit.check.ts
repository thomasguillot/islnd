import type { createMenuController } from "@ui-sdk/react/menu";
import type { GlassButton } from "./kit/glass-button";
import type { GlassCard } from "./kit/glass-card";
import type { GlassDialog, GlassDialogContent } from "./kit/glass-dialog";
import type { announceGlass, GLOW, GLOW_SMALL } from "./kit/engine";
import type { drawDom } from "./kit/dom-snapshot";
import type { GlassInput } from "./kit/glass-input";
import type { GLASS_CSS, GlassLayer } from "./kit/glass-layer";
import type { GlassMenu, GlassMenuContent, GlassMenuItem, GlassMenuTrigger } from "./kit/glass-menu";
import type { CARD, CSS, surfaceCard } from "./kit/glass-popup";
import type { FROSTED, PANEL_DARK } from "./kit/glass-surface";
import type { GlassTabs } from "./kit/glass-tabs";
import type { Switch } from "./kit/controls/Switch";
import type { glassTokens } from "./kit/controls/glass/tokens";
import type * as declared from "./src/kit.js";

type Declared = typeof declared;
type Real = {
  createMenuController: typeof createMenuController;
  drawDom: typeof drawDom;
  announceGlass: typeof announceGlass;
  GLOW: typeof GLOW;
  GLOW_SMALL: typeof GLOW_SMALL;
  glassTokens: typeof glassTokens;
  GlassButton: typeof GlassButton;
  GlassCard: typeof GlassCard;
  GlassDialog: typeof GlassDialog;
  GlassDialogContent: typeof GlassDialogContent;
  GlassInput: typeof GlassInput;
  GLASS_CSS: typeof GLASS_CSS;
  GlassLayer: typeof GlassLayer;
  GlassMenu: typeof GlassMenu;
  GlassMenuContent: typeof GlassMenuContent;
  GlassMenuItem: typeof GlassMenuItem;
  GlassMenuTrigger: typeof GlassMenuTrigger;
  CARD: typeof CARD;
  POPUP_CSS: typeof CSS;
  surfaceCard: typeof surfaceCard;
  FROSTED: typeof FROSTED;
  PANEL_DARK: typeof PANEL_DARK;
  GlassTabs: typeof GlassTabs;
  GlassSwitch: typeof Switch;
};

type PropsOf<T> = T extends (props: infer Props) => unknown ? Props : never;
type KeysOf<T> = T extends unknown ? keyof T : never;
type ValueOf<T, Key extends PropertyKey> = T extends unknown ? (Key extends keyof T ? T[Key] : never) : never;

/**
 * The props of one that the other doesn't know, or doesn't take with these words, numbers or booleans.
 * React passes on `ref` whether a component declares it or not.
 */
type Misfits<One, Other> = {
  [Key in Exclude<KeysOf<One>, "ref">]: Key extends KeysOf<Other>
    ? [NonNullable<ValueOf<One, Key>>] extends [string | number | boolean]
      ? [ValueOf<One, Key>] extends [ValueOf<Other, Key>]
        ? never
        : Key
      : never
    : Key;
}[Exclude<KeysOf<One>, "ref">];

type Components = Extract<keyof Declared, `Glass${string}`>;
type Names = Exclude<keyof Declared, keyof Real>;
type Props = {
  [Name in Components]: [Misfits<PropsOf<Declared[Name]>, PropsOf<Real[Name]>>] extends [never]
    ? never
    : [Name, Misfits<PropsOf<Declared[Name]>, PropsOf<Real[Name]>>];
}[Components];

/** What src/kit.d.ts declares and the kit doesn't have, by name and by property. Both have to be empty. */
export const missing: [Names, Props] extends [never, never] ? true : [Names, Props] = true;

/** The kit's own values and functions have to fit what is declared. */
type Values = "drawDom" | "announceGlass" | "GLOW" | "GLOW_SMALL" | "glassTokens" | "GLASS_CSS" | "CARD" | "POPUP_CSS" | "FROSTED" | "PANEL_DARK";
declare const real: Real;
export const fits: () => Pick<Declared, Values> = () => real;

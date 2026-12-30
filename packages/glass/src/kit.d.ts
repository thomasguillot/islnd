import type { ComponentProps, ComponentType, CSSProperties, HTMLAttributes, ReactNode, Ref } from "react";

/** The part of the kit that islnd uses, so that islnd's own checks end here. */
type ButtonProps = Omit<ComponentProps<"button">, "ref"> & { ref?: Ref<HTMLButtonElement> };
type Material = "clear" | "tinted";
type Size = "sm" | "md" | "lg";
type Surface = "liquid" | "frosted" | "hybrid";
type Optics = {
  borderColor?: string;
  borderAlpha?: number;
  cursorLight?: boolean;
  tintColor?: string;
  caustic?: number;
  refraction?: number;
  rim?: number;
  saturation?: number;
  frostMix?: number;
  mirror?: number;
  pointerLight?: boolean;
  inner?: number;
  reflection?: number;
  shadow?: number;
  dark?: { tint?: number; tintColor?: string; borderColor?: string; borderAlpha?: number };
};

type Box = { left: number; top: number; right: number; bottom: number };
export function drawDom(context: CanvasRenderingContext2D, root: Element, options: { origin: { left: number; top: number }; region: Box }): void;
export function announceGlass(...parts: ("face" | "frame" | "bend" | "pass")[]): void;
export const GLOW: { amount: number };
export const GLOW_SMALL: { amount: number };

type Glass = { material?: Material; surface?: Surface; backdrop?: string; optics?: Optics };

type Tokens = Record<"track" | "accent" | "surface" | "frostCenter" | "frostEdge", string>;
export const glassTokens: { light: Tokens; dark: Tokens };

export const GlassButton: ComponentType<ButtonProps & Glass & { size?: Size; pull?: boolean; icon?: ReactNode; iconPosition?: "start" | "end"; asChild?: boolean; tint?: number }>;

export type CardLook = { surface?: Surface | "clear"; tint?: number; blur?: number; optics?: Optics };
export const GlassCard: ComponentType<HTMLAttributes<HTMLDivElement> & CardLook & { ref?: Ref<HTMLDivElement> }>;

export const GlassDialog: ComponentType<{
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onOpenChangeComplete?: (open: boolean) => void;
  closeOnOutsidePress?: boolean;
  children: ReactNode;
}>;
type FocusTarget = "none" | (() => HTMLElement | null);
export const GlassDialogContent: ComponentType<
  HTMLAttributes<HTMLDivElement> & {
    ref?: Ref<HTMLDivElement>;
    dim?: number;
    tint?: number;
    blur?: number;
    optics?: Optics;
    initialFocus?: FocusTarget;
    finalFocus?: FocusTarget;
  }
>;

export const GlassInput: ComponentType<
  Omit<ComponentProps<"input">, "size" | "onSelect"> & Glass & {
    size?: Size;
    clearable?: boolean;
    tint?: number;
    onValueChange?: (value: string, details: { event?: Event }) => void;
    inputClassName?: string;
  }
>;

export function GlassLayer(props: { surface?: Surface; swell?: boolean; floating?: boolean; look?: { color?: string } }): ReactNode;

export const GLASS_CSS: string;
export const POPUP_CSS: string;

type MenuController = { open: (options: { focus: "first" | "popup" }) => void; close: () => void; isOpen: () => boolean | undefined };
export function createMenuController(): MenuController;
export const GlassMenu: ComponentType<{
  controller: MenuController;
  onOpenChange: (open: boolean) => void;
  onOpenChangeComplete?: (open: boolean) => void;
  children: ReactNode;
}>;
export const GlassMenuTrigger: ComponentType<Pick<ButtonProps, "className" | "style" | "tabIndex" | "aria-hidden" | "aria-label">>;
export const GlassMenuContent: ComponentType<
  HTMLAttributes<HTMLDivElement> & {
    ref?: Ref<HTMLDivElement>;
    side?: "top" | "bottom" | "left" | "right";
    align?: "start" | "center" | "end";
    sideOffset?: number;
    finalFocus?: FocusTarget;
  }
>;
export const GlassMenuItem: ComponentType<{ className?: string; onSelect?: () => void; children: ReactNode }>;

export const CARD: { tint: number; blur: number; frostMix: number; saturation: number };
type Tone = Record<"lift" | "gain" | "curve" | "saturation", number>;
export const FROSTED: { light: Tone; dark: Tone };
export type PanelDark = { color: string; rgb: [number, number, number]; tint: number };
export const PANEL_DARK: { controls: PanelDark };
export function surfaceCard(dark: PanelDark): CardLook;

export function GlassTabs<T extends string>(props: {
  options: readonly { value: T; label: ReactNode; icon?: ReactNode }[];
  value: T;
  onValueChange: (value: T) => void;
  "aria-label": string;
  size?: Size;
  highlightClassName?: string;
  className?: string;
}): ReactNode;

export const GlassSwitch: ComponentType<{
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: "";
  size?: Size;
  lensScale?: number;
  color?: string;
  disabled?: boolean;
  control?: ButtonProps & { style?: CSSProperties };
}>;

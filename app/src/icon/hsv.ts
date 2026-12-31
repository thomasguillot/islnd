import type { HexColor } from "@islnd/ui";

/** Hue in degrees, saturation and brightness from 0 to 1. */
export type Hsv = { hue: number; saturation: number; brightness: number };

export function toHex({ hue, saturation, brightness }: Hsv): HexColor {
  const channel = (offset: number) => {
    const at = (offset + hue / 60) % 6;
    const value = brightness * (1 - saturation * Math.max(0, Math.min(at, 4 - at, 1)));
    return Math.round(value * 255)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${channel(5)}${channel(3)}${channel(1)}`;
}

/** A gray has no hue of its own, so it keeps the one given. */
export function toHsv(hex: string, grayHue = 0): Hsv {
  const [red, green, blue] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255) as [number, number, number];
  const most = Math.max(red, green, blue);
  const spread = most - Math.min(red, green, blue);
  let sixth = 0;
  if (spread === 0) sixth = grayHue / 60;
  else if (most === red) sixth = ((green - blue) / spread + 6) % 6;
  else if (most === green) sixth = (blue - red) / spread + 2;
  else sixth = (red - green) / spread + 4;
  return { hue: sixth * 60, saturation: most === 0 ? 0 : spread / most, brightness: most };
}

/** What was typed as #rrggbb, with or without the #. Three digits count once typing is over. */
export function readHex(text: string, isDone = false): HexColor | null {
  let digits = text.trim().replace(/^#/, "").toLowerCase();
  if (isDone && digits.length === 3) digits = [...digits].map((digit) => digit + digit).join("");
  return /^[0-9a-f]{6}$/.test(digits) ? `#${digits}` : null;
}

export const canBeHex = (text: string) => /^\s*#?[0-9a-f]{0,6}\s*$/i.test(text);

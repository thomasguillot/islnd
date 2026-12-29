export type IconSet = "default" | "classic";

const tileWidths: Record<number, number> = { 16: 14, 32: 28, 64: 52, 128: 104, 256: 206, 512: 412, 1024: 824 };

export function iconSizes(set: IconSet): number[] {
  return Object.keys(tileWidths)
    .map(Number)
    .filter((pixels) => set === "classic" || pixels > 16);
}

export const tileWidth = (pixels: number) => tileWidths[pixels] ?? (pixels * 824) / 1024;
export const isSmall = (pixels: number) => pixels <= 32;

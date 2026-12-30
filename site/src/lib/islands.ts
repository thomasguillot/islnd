import type { TileColor } from "@islnd/ui/palette";
import { demo } from "./demo";

export type Island = {
  symbol: string;
  color: TileColor;
  seed: number;
  turn: number;
  desktop: [left: number, top: number, size: number];
  phone?: [left: number, top: number, size: number];
  place?: "beside-headline" | "desktop-only" | "near-shore" | "made";
};

export const islands: Island[] = [
  { symbol: demo.symbol, color: "red", seed: 1.2, turn: -9, desktop: [56, 14, 112], phone: [12, 40, 68] },
  { symbol: "chat-circle-text", color: "green", seed: 3.9, turn: 7, desktop: [73.5, 32, 82], phone: [57, 67, 46] },
  { symbol: "file-text", color: "blue", seed: 5.1, turn: 12, desktop: [86.5, 14, 90], place: "beside-headline" },
  { symbol: "map-pin", color: "teal", seed: 2.4, turn: -13, desktop: [51.5, 52, 86], phone: [18, 225, 50] },
  { symbol: "calendar-dots", color: "orange", seed: 0.4, turn: 5, desktop: [70.5, 55.5, 104], phone: [65, 231, 62] },
  { symbol: "camera", color: "purple", seed: 6, turn: -6, desktop: [88.5, 47, 78], place: "desktop-only" },
  { symbol: "music-notes", color: "pink", seed: 1.9, turn: 10, desktop: [39.5, 64.5, 68], phone: [38, 368, 44], place: "near-shore" },
  { symbol: demo.symbol, color: "red", seed: 3.2, turn: -8, desktop: [10, 66.5, 52], phone: [76, 397, 46], place: "made" },
];

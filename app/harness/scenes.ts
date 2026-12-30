import type { App } from "../src/bindings";
import type { Status } from "../src/problems";
import type { IconSpec } from "@islnd/ui";
import { findSymbol } from "@islnd/ui/symbols";

export type Scene = { name: string | null; icon: IconSpec | "gmail" | "docs" | null; status?: Status } & Partial<
  Pick<App, "open" | "waitingForUpdate" | "lastOpened" | "notifications" | "unreadCount" | "detected" | "notificationsRefused">
>;

const symbol = (name: string, color: Extract<IconSpec, { kind: "symbol" }>["color"]): IconSpec => ({
  kind: "symbol",
  path: findSymbol(name)!.path,
  color,
});
const letter = (first: string, color: Extract<IconSpec, { kind: "letter" }>["color"]): IconSpec => ({
  kind: "letter",
  letter: first,
  color,
});

const gmail: Scene = { name: "Gmail", icon: "gmail" };
const docs: Scene = { name: "Docs", icon: "docs" };
const calendar: Scene = { name: "Calendar", icon: symbol("calendar-dots", "orange") };
const p2: Scene = { name: "P2", icon: symbol("chat-text", "graphite") };
const eight: Scene[] = [
  gmail,
  docs,
  calendar,
  p2,
  { name: "Drive", icon: symbol("folder-simple", "green") },
  { name: "Figma", icon: symbol("pen-nib", "purple") },
  { name: "Notion", icon: letter("N", "white") },
  { name: "Quillby", icon: letter("Q", "yellow") },
];

export const scenes: Record<string, Scene[]> = {
  "0": [],
  "1": [gmail],
  "4": [gmail, docs, calendar, p2],
  "8": eight,
  "30": Array.from({ length: 30 }, (_, at) => ({ ...eight[at % 8]!, name: `${eight[at % 8]!.name} ${at + 1}` })),
  "50": Array.from({ length: 50 }, (_, at) => ({ ...eight[at % 8]!, name: `${eight[at % 8]!.name} ${at + 1}` })),
  names: [
    { ...gmail, name: "Work Gmail" },
    { ...docs, name: "Shared documents for the whole design team" },
    { ...calendar, name: "Donaudampfschifffahrtsgesellschaft" },
    { ...p2, name: "Été à Montréal" },
    { name: "Ελλάδα 日本語 العربية", icon: letter("Ε", "teal") },
    { name: "🏝️ Island 🌊", icon: symbol("island", "blue") },
    { name: "Two words that wrap", icon: letter("T", "pink"), open: true },
    { name: "i", icon: letter("i", "red") },
  ],
  problems: [
    gmail,
    { ...docs, name: "Work Docs", status: "missing" },
    { ...calendar, status: "broken" },
    { ...p2, name: "Shared notes for the design team", status: "broken" },
    { name: null, icon: null, status: "damaged" },
    { name: "Notion", icon: letter("N", "white"), status: "unknown" },
  ],
  newer: [gmail, { ...docs, name: "Work Docs", status: "newer" }],
  waiting: [
    { ...gmail, open: true, waitingForUpdate: true },
    { ...docs, open: true, waitingForUpdate: true },
    calendar,
  ],
  open: [{ ...gmail, name: "Work Gmail", open: true }, { ...docs, lastOpened: 1_798_561_313 }],
  // What the notification switches can look like: not seen yet, seen, on, and refused by macOS.
  unseen: [gmail],
  seen: [{ ...gmail, detected: { notifications: true, unreadCount: true } }],
  on: [{ ...gmail, notifications: true, unreadCount: true }],
  refused: [{ ...gmail, notifications: true, unreadCount: true, notificationsRefused: true }],
  "waiting-one": [{ ...gmail, open: true, waitingForUpdate: true }, docs],
};

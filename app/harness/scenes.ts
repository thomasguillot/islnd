import type { App, NewVersion, NoteBlock } from "../src/bindings";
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

const block = (kind: NoteBlock["kind"], text: string): NoteBlock => ({
  kind,
  parts: text.split("|").map((part, at) => ({ text: part, look: at % 2 === 1 ? ("strong" as const) : ("plain" as const) })).filter((part) => part.text),
});

const versions: NewVersion["notes"] = [
  {
    version: "1.2.0",
    blocks: [
      block("paragraph", "islnd 1.2.0 finds an app by its name and keeps more of your windows."),
      block("heading", "What's new"),
      block("bullet", "|Search your apps.| Start typing in islnd, and only the apps with that name stay."),
      block("bullet", "|More windows.| An app opens every window it had, on the display it was on."),
      block("heading", "Fixed"),
      block("bullet", "A download with a very long name no longer covers the toolbar."),
    ],
  },
  {
    version: "1.1.0",
    blocks: [
      block("bullet", "|Picture in Picture.| Keep a video in sight while you use another app."),
      block("bullet", "The icon picker remembers the last color you made."),
      { kind: "bullet", parts: [{ text: "Hold ", look: "plain" }, { text: "Command-Shift-R", look: "code" }, { text: " to load a page again without its cache.", look: "plain" }] },
    ],
  },
  { version: "1.0.1", blocks: [block("bullet", "Fixed an app that opened twice after a restart.")] },
];

export function updateOf(name: string): NewVersion | null {
  if (name === "none") return null;
  return { version: "1.2.0", notes: name === "one" ? versions.slice(0, 1) : versions, needsPassword: name === "password" };
}

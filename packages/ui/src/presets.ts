import paths from "../data/preset-symbols.json";
import { svgDataUrl } from "./icon/canvas";
import type { TileColor } from "./icon/palette";
import { tileSvg, type IconSpec } from "./icon/tile";

export type Preset = {
  slug: string;
  name: string;
  url: string;
  symbol: keyof typeof paths;
  color: TileColor;
  /** What the site is known to do, as `known` in the core has it. */
  supports?: { notifications?: boolean; unreadCount?: boolean };
};

/** Popular sites, the four for the first launch first. Symbols are neutral, never a brand's logo. */
export const presets: Preset[] = [
  { slug: "gmail", name: "Gmail", url: "https://mail.google.com/", symbol: "envelope", color: "red", supports: { notifications: true, unreadCount: true } },
  { slug: "docs", name: "Docs", url: "https://docs.google.com/", symbol: "file-text", color: "blue" },
  { slug: "calendar", name: "Calendar", url: "https://calendar.google.com/", symbol: "calendar-dots", color: "orange", supports: { notifications: true } },
  { slug: "drive", name: "Drive", url: "https://drive.google.com/", symbol: "folder-simple", color: "green" },
  { slug: "sheets", name: "Sheets", url: "https://docs.google.com/spreadsheets/", symbol: "table", color: "green" },
  { slug: "slides", name: "Slides", url: "https://docs.google.com/presentation/", symbol: "presentation-chart", color: "yellow" },
  { slug: "meet", name: "Meet", url: "https://meet.google.com/", symbol: "video-camera", color: "teal" },
  { slug: "photos", name: "Photos", url: "https://photos.google.com/", symbol: "image", color: "pink" },
  { slug: "youtube", name: "YouTube", url: "https://www.youtube.com/", symbol: "play", color: "red" },
  { slug: "outlook", name: "Outlook", url: "https://outlook.office.com/mail/", symbol: "envelope", color: "blue", supports: { notifications: true } },
  { slug: "notion", name: "Notion", url: "https://www.notion.so/", symbol: "notebook", color: "graphite" },
  { slug: "slack", name: "Slack", url: "https://app.slack.com/client", symbol: "hash", color: "purple", supports: { notifications: true } },
  { slug: "linear", name: "Linear", url: "https://linear.app/", symbol: "list-checks", color: "purple" },
  { slug: "figma", name: "Figma", url: "https://www.figma.com/files", symbol: "pen-nib", color: "pink" },
  { slug: "github", name: "GitHub", url: "https://github.com/", symbol: "git-branch", color: "graphite" },
  { slug: "trello", name: "Trello", url: "https://trello.com/", symbol: "kanban", color: "blue" },
  { slug: "whatsapp", name: "WhatsApp", url: "https://web.whatsapp.com/", symbol: "chat-circle", color: "green", supports: { notifications: true, unreadCount: true } },
  { slug: "discord", name: "Discord", url: "https://discord.com/app", symbol: "headset", color: "purple", supports: { notifications: true, unreadCount: true } },
  { slug: "linkedin", name: "LinkedIn", url: "https://www.linkedin.com/", symbol: "briefcase", color: "blue" },
  { slug: "spotify", name: "Spotify", url: "https://open.spotify.com/", symbol: "music-notes", color: "green" },
  { slug: "chatgpt", name: "ChatGPT", url: "https://chatgpt.com/", symbol: "chat-text", color: "graphite" },
  { slug: "claude", name: "Claude", url: "https://claude.ai/", symbol: "sparkle", color: "orange" },
];

const finished: Record<string, string> = {
  gmail: new URL("../icons/gmail/classic.svg", import.meta.url).href,
  docs: new URL("../icons/docs/classic.svg", import.meta.url).href,
};

/** Presets with a drawing of their own. The rest are their symbol on a tile. */
export const isFinished = ({ slug }: Preset) => slug in finished;

export const presetIcon = ({ symbol, color }: Preset) =>
  ({ kind: "symbol", path: paths[symbol], color }) satisfies IconSpec;

/** The address of a picture with its own glass edge, to show in islnd's window. */
export function presetPicture(preset: Preset): string {
  return finished[preset.slug] ?? svgDataUrl(tileSvg(presetIcon(preset), "classic", 256));
}

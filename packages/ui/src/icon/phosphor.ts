import data from "../../data/phosphor-fill.json";

export type Symbol = { name: string; label: string; tags: string[]; path: string };

const symbols: Symbol[] = data;
const byName = new Map(symbols.map((symbol) => [symbol.name, symbol]));

const starters = [
  "globe", "envelope", "chat-circle", "chats", "calendar", "calendar-check", "check-circle", "list-checks",
  "kanban", "note", "notebook", "file-text", "folder", "cloud", "table", "chart-bar",
  "chart-line-up", "presentation-chart", "users", "user-circle", "video-camera", "phone", "bell", "bookmark",
  "newspaper", "book-open", "graduation-cap", "music-notes", "headphones", "play-circle", "film-strip", "image",
  "camera", "palette", "pencil", "code", "terminal-window", "robot", "sparkle", "lightbulb",
  "shopping-cart", "storefront", "wallet", "bank", "house", "map-pin", "airplane", "heart",
];

type Field = { words: string[]; joined: string; stems: string[]; stem: string };
type Entry = { symbol: Symbol; name: Field; tags: Field[]; isStarter: boolean };

function singular(word: string): string {
  if (word.length < 4) return word;
  if (word.endsWith("ies")) return `${word.slice(0, -3)}y`;
  if (/(?:s|x|z|ch|sh)es$/.test(word)) return word.slice(0, -2);
  return /[^siu]s$/.test(word) ? word.slice(0, -1) : word;
}

function field(text: string): Field {
  const words = text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .split(/[\s\-_/.,']+/)
    .filter(Boolean);
  const stems = words.map(singular);
  return { words, joined: words.join(""), stems, stem: stems.join("") };
}

const entries: Entry[] = symbols.map((symbol) => ({
  symbol,
  name: field(symbol.name),
  tags: symbol.tags.map(field),
  isStarter: starters.includes(symbol.name),
}));

const starts = (words: string[], start: string) => words.some((word) => word.startsWith(start));

function rank({ name, tags }: Entry, query: Field): number {
  const { joined, stem } = query;
  if (name.joined === joined) return 0;
  if (name.stem === stem) return 1;
  if (name.joined.startsWith(joined)) return 2;
  if (name.stem.startsWith(stem)) return 3;
  if (name.stems.includes(stem)) return 4;
  if (tags.some((tag) => tag.joined === joined)) return 5;
  if (tags.some((tag) => tag.stem === stem)) return 6;
  if (starts(name.words, joined)) return 7;
  if (tags.some((tag) => tag.joined.startsWith(joined))) return 8;
  if (tags.some((tag) => tag.stem.startsWith(stem) || starts(tag.words, joined))) return 9;
  if (query.stems.length > 1) {
    if (query.stems.every((word) => starts(name.stems, word))) return 4;
    if (query.stems.every((word) => starts(name.stems, word) || tags.some((tag) => starts(tag.stems, word)))) return 10;
  }
  return stem.length > 2 && name.joined.includes(stem) ? 11 : Infinity;
}

export function findSymbol(name: string): Symbol | undefined {
  return byName.get(name);
}

export function searchSymbols(query: string): Symbol[] {
  const wanted = field(query);
  if (wanted.joined === "") {
    return starters.map((name) => byName.get(name)!);
  }
  return entries
    .map((entry) => ({ ...entry, rank: rank(entry, wanted) }))
    .filter((found) => found.rank < Infinity)
    .sort(
      (a, b) =>
        a.rank - b.rank ||
        Number(b.isStarter) - Number(a.isStarter) ||
        a.symbol.name.length - b.symbol.name.length,
    )
    .map((found) => found.symbol);
}

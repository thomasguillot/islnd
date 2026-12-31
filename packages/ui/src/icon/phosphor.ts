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

type Field = { words: string[]; joined: string; forms: string[] };
type Entry = { symbol: Symbol; name: Field; tags: Field[]; isStarter: boolean };

function singulars(word: string): string[] {
  if (word.length < 4 || !word.endsWith("s") || word.endsWith("ss")) return [];
  const found = [word.slice(0, -1)];
  if (word.endsWith("ies")) found.push(`${word.slice(0, -3)}y`);
  if (/(?:s|x|z|ch|sh)es$/.test(word)) found.push(word.slice(0, -2));
  return found;
}

function field(text: string): Field {
  const words = text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .split(/[\s\-_/.,']+/)
    .filter(Boolean);
  const joined = words.join("");
  const before = words.slice(0, -1).join("");
  return { words, joined, forms: [joined, ...singulars(words.at(-1) ?? "").map((word) => before + word)] };
}

const entries: Entry[] = symbols.map((symbol) => ({
  symbol,
  name: field(symbol.name),
  tags: symbol.tags.map(field),
  isStarter: starters.includes(symbol.name),
}));

const starts = (words: string[], start: string) => words.some((word) => word.startsWith(start));
const shares = (one: string[], other: string[]) => one.some((form) => other.includes(form));

function rank({ name, tags }: Entry, { words, joined, forms }: Field, choices: string[][]): number {
  if (name.joined === joined) return 0;
  if (shares(name.forms, forms)) return 1;
  if (name.joined.startsWith(joined)) return 2;
  if (forms.some((form) => name.joined.startsWith(form))) return 3;
  if (shares(name.words, forms)) return 4;
  if (tags.some((tag) => tag.joined === joined)) return 5;
  if (tags.some((tag) => shares(tag.forms, forms))) return 6;
  if (starts(name.words, joined)) return 7;
  if (tags.some((tag) => tag.joined.startsWith(joined))) return 8;
  if (tags.some((tag) => forms.some((form) => tag.joined.startsWith(form)) || starts(tag.words, joined))) return 9;
  if (words.length > 1) {
    const hasAll = (fields: Field[]) =>
      choices.every((choice) => fields.some((one) => choice.some((word) => starts(one.words, word))));
    if (hasAll([name])) return 4;
    if (hasAll([name, ...tags])) return 10;
  }
  return forms.some((form) => form.length > 2 && name.joined.includes(form)) ? 11 : Infinity;
}

export function findSymbol(name: string): Symbol | undefined {
  return byName.get(name);
}

const everydayFirst = [
  ...starters.map((name) => byName.get(name)!),
  ...symbols.filter(({ name }) => !starters.includes(name)),
];

/** Every symbol when nothing is asked for, everyday ones first. */
export function searchSymbols(query: string): Symbol[] {
  const wanted = field(query);
  if (wanted.joined === "") return everydayFirst;
  const choices = wanted.words.map((word) => [word, ...singulars(word)]);
  return entries
    .map((entry) => ({ ...entry, rank: rank(entry, wanted, choices) }))
    .filter((found) => found.rank < Infinity)
    .sort(
      (a, b) =>
        a.rank - b.rank ||
        Number(b.isStarter) - Number(a.isStarter) ||
        a.symbol.name.length - b.symbol.name.length,
    )
    .map((found) => found.symbol);
}

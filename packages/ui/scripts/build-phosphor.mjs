import { copyFileSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { icons } from "@phosphor-icons/core";

const here = dirname(fileURLToPath(import.meta.url));
const source = join(here, "../node_modules/@phosphor-icons/core");

const spelling = {
  ai: "AI", api: "API", btc: "BTC", cny: "CNY", codepen: "CodePen", codesandbox: "CodeSandbox",
  cpp: "C++", css: "CSS", csv: "CSV", cv: "CV", eth: "ETH", eur: "EUR", gbp: "GBP", gif: "GIF",
  github: "GitHub", gitlab: "GitLab", gps: "GPS", hd: "HD", hdmi: "HDMI", html: "HTML", id: "ID",
  ini: "INI", inr: "INR", jpg: "JPG", jpy: "JPY", js: "JS", jsx: "JSX", krw: "KRW", kzt: "KZT",
  lastfm: "Last.fm", linkedin: "LinkedIn", md: "MD", ngn: "NGN", paypal: "PayPal",
  pdf: "PDF", png: "PNG", powerpoint: "PowerPoint", ppt: "PPT", py: "PY", qr: "QR", rs: "RS",
  rss: "RSS", rub: "RUB", sim: "SIM", soundcloud: "SoundCloud", sql: "SQL", svg: "SVG",
  tiktok: "TikTok", ts: "TS", tsx: "TSX", tv: "TV", txt: "TXT", usb: "USB", vr: "VR",
  wechat: "WeChat", whatsapp: "WhatsApp", xls: "XLS", youtube: "YouTube",
};

const names = {
  "dev-to-logo": "Dev.to logo",
  "ny-times-logo": "NY Times logo",
  "open-ai-logo": "OpenAI logo",
};

const capitalized = (word) => word[0].toUpperCase() + word.slice(1);

function label(name) {
  if (Object.hasOwn(names, name)) {
    return names[name];
  }
  const words = name.split("-");
  const isProduct = words.includes("logo");
  return words
    .map((word, index) => {
      if (Object.hasOwn(spelling, word)) {
        return spelling[word];
      }
      const isName = isProduct && !["logo", "simple"].includes(word);
      return index === 0 || isName ? capitalized(word) : word;
    })
    .join(" ");
}

function outline(name) {
  const svg = readFileSync(join(source, `assets/fill/${name}-fill.svg`), "utf8");
  const paths = [...svg.matchAll(/<path d="([^"]+)"\/>/g)].map((match) => match[1]);
  const elements = svg.match(/<\w/g).length;
  if (paths.length === 0 || elements !== paths.length + 1 || paths.some((path) => !/^M[\d\s.,a-zA-Z-]+$/.test(path))) {
    throw new Error(`${name} is not made of plain paths`);
  }
  return paths.join("");
}

const symbols = icons
  .map((icon) => ({
    name: icon.name,
    label: label(icon.name),
    tags: [...new Set([...icon.tags, ...(icon.alias ? [icon.alias.name] : [])])].filter(
      (tag) => !/^\*.*\*$/.test(tag),
    ),
    path: outline(icon.name),
  }))
  .sort((a, b) => (a.name < b.name ? -1 : 1));

writeFileSync(
  join(here, "../data/phosphor-fill.json"),
  `[\n${symbols.map((symbol) => JSON.stringify(symbol)).join(",\n")}\n]\n`,
);

const paths = new Map(symbols.map(({ name, path }) => [name, path]));
const presets = readFileSync(join(here, "../src/presets.ts"), "utf8");
const used = new Set(["globe", ...[...presets.matchAll(/symbol: "([\w-]+)"/g)].map((match) => match[1])]);
writeFileSync(
  join(here, "../data/preset-symbols.json"),
  `${JSON.stringify(Object.fromEntries([...used].sort().map((name) => [name, paths.get(name)])), null, 2)}\n`,
);
copyFileSync(join(source, "LICENSE"), join(here, "../licenses/phosphor.txt"));
console.log(`${symbols.length} symbols`);

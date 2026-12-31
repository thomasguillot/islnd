export const islandShape = { wobble: 0.021, sand: 0.18, near: 0.38, far: 0.64 };
export const shore = { heroInset: 104, footerInset: 96, width: 118, footerShift: 1310 };
export const islndI = {
  foot: [46.2, 73],
  neck: [50.19, 49.44],
  dot: [53.99, 27.06],
  land: 4.3,
  sand: 7.8,
  near: 15,
  far: 29,
  shoalTo: [14, -70],
  shoalWidth: 30,
};

const round = (value: number) => value.toFixed(1);

export function distanceToCoast(angle: number, seed: number, radius: number): number {
  const x = Math.abs(Math.cos(angle) * radius) - 0.275;
  const y = Math.abs(Math.sin(angle) * radius) - 0.275;
  let distance = Math.hypot(Math.max(x, 0), Math.max(y, 0)) + Math.min(Math.max(x, y), 0) - 0.225;
  distance -= islandShape.wobble * (Math.sin(2 * angle + seed) + 0.8 * Math.sin(3 * angle + seed * 2.3) + 0.3 * Math.sin(5 * angle + seed * 4.1));
  const t = Math.min(1, Math.max(0, (distance - islandShape.sand) / (0.55 - islandShape.sand)));
  return distance - t * t * (3 - 2 * t) * (0.085 * Math.sin(2 * angle + seed * 1.7) + 0.05 * Math.sin(3 * angle - seed));
}

type Point = [number, number];

export function contour(seed: number, level: number): string {
  const points = Array.from({ length: 72 }, (_, index): Point => {
    const turn = (index / 72) * Math.PI * 2;
    const angle = turn > Math.PI ? turn - 2 * Math.PI : turn;
    let low = 0;
    let high = 2.4;
    for (let step = 0; step < 30; step++) {
      const middle = (low + high) / 2;
      if (distanceToCoast(angle, seed, middle) < level) low = middle;
      else high = middle;
    }
    return [150 + Math.cos(angle) * low * 100, 150 + Math.sin(angle) * low * 100];
  });
  const at = (index: number) => points[(index + points.length) % points.length]!;
  const between = (a: Point, b: Point) => `${round((a[0] + b[0]) / 2)} ${round((a[1] + b[1]) / 2)}`;
  const curves = points.map((point, index) => `Q${round(point[0])} ${round(point[1])} ${between(point, at(index + 1))}`);
  return `M${between(at(-1), at(0))}${curves.join("")}Z`;
}

const waterline = (x: number) => 15 * Math.sin(x / 171 + 1) + 7 * Math.sin(x / 83 + 2.2) + 2.5 * Math.sin(x / 37 + 0.6);
const dryEdge = (x: number) => 16 * Math.sin(x / 203 + 1.7) + 6 * Math.sin(x / 71 + 0.4);
const depths = [
  ["outer", shore.width],
  ["inner", shore.width * 0.44],
  ["sand", 0],
] as const;

function trace(height: (x: number) => number): string {
  let path = "";
  for (let x = 0; x <= 3200; x += 16) path += `${x ? "L" : "M"}${x} ${round(height(x))}`;
  return path;
}

export const heroShore = {
  bands: depths.map(([band, depth]) => ({ band, path: `${trace((x) => 320 - shore.heroInset - waterline(x) - depth)}V320H0Z` })),
  beach: `${trace((x) => 320 - shore.heroInset - waterline(x) * 0.8 + 42 - dryEdge(x) * 0.6)}V320H0Z`,
};

export const footerShore = {
  bands: depths.map(([band, depth]) => ({ band, path: `${trace((x) => shore.footerInset + waterline(x + shore.footerShift) + depth)}V0H0Z` })),
  beach: `${trace((x) => shore.footerInset + waterline(x + shore.footerShift) * 0.8 - 48 + dryEdge(x) * 0.6)}V0H0Z`,
};

export const footerWaterAt = (x: number) => round(shore.footerInset + waterline(x + shore.footerShift));

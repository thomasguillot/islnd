type Rgb = [number, number, number];

export function toRgb(hex: string): Rgb {
  const digits = hex.slice(1);
  const pairs = digits.length === 3 ? [...digits].map((digit) => digit + digit) : digits.match(/../g)!;
  return pairs.map((pair) => parseInt(pair, 16)) as Rgb;
}

export const fade = (color: Rgb, over: Rgb, opacity: number) =>
  color.map((value, at) => value * opacity + over[at]! * (1 - opacity)) as Rgb;

const weigh = (color: Rgb, linear: (value: number) => number, [red, green, blue]: Rgb) =>
  red * linear(color[0] / 255) + green * linear(color[1] / 255) + blue * linear(color[2] / 255);

/** The size of the lightness contrast Lc, from APCA 0.1.9 (W3 constants). */
export function apca(text: Rgb, ground: Rgb): number {
  const [front, back] = [text, ground].map((color) => {
    const luminance = weigh(color, (value) => value ** 2.4, [0.2126729, 0.7151522, 0.072175]);
    return luminance < 0.022 ? luminance + (0.022 - luminance) ** 1.414 : luminance;
  }) as [number, number];
  const contrast = back > front ? (back ** 0.56 - front ** 0.57) * 1.14 : (front ** 0.62 - back ** 0.65) * 1.14;
  return contrast < 0.1 ? 0 : (contrast - 0.027) * 100;
}

export function wcag(one: Rgb, other: Rgb): number {
  const linear = (value: number) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
  const [dark, light] = [one, other]
    .map((color) => weigh(color, linear, [0.2126, 0.7152, 0.0722]))
    .sort((a, b) => a - b) as [number, number];
  return (light + 0.05) / (dark + 0.05);
}

/** Colors the glass is drawn in, which it can't take from the stylesheet. Checked in looks.test.ts. */
export const looks = {
  /** Of what is behind a sheet, in pixels. */
  blur: 24,
  light: {
    pane: "#ffffff",
    cover: 0.84,
    controls: { track: "#8b8781", accent: "#186a7f" },
  },
  dark: {
    pane: "#242321",
    rgb: [36 / 255, 35 / 255, 33 / 255] as [number, number, number],
    cover: 0.86,
    controls: { track: "#7d7972", accent: "#62bcd2" },
  },
};

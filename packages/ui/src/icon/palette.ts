export type TileColor =
  | "red"
  | "orange"
  | "yellow"
  | "green"
  | "teal"
  | "blue"
  | "purple"
  | "pink"
  | "graphite"
  | "white";

export type HexColor = `#${string}`;

/** One of the ten, or one of the person's own as #rrggbb. */
export type Color = TileColor | HexColor;

export type Palette = {
  tile: [string, string, string];
  glow: [string, string, string];
  rim: [string, string, string];
  shade: string;
  line: string;
  paper: [string, string];
  outline?: { large: number; small: number };
};

export const palettes: Record<TileColor, Palette> = {
  red: {
    tile: ["#e96255", "#de4a3c", "#df3221"],
    glow: ["#f9887d", "#f58277", "#ee6b5f"],
    rim: ["#fce0dd", "#f8c0bb", "#f9cdc9"],
    shade: "#a31e11",
    line: "#64211b",
    paper: ["#ffffff", "#fdedec"],
  },
  orange: {
    tile: ["#df6f24", "#dd5d08", "#d45003"],
    glow: ["#dd7f49", "#dc7c44", "#df6e36"],
    rim: ["#f9dfd4", "#f2bfa9", "#f4ccba"],
    shade: "#9c3800",
    line: "#6a3012",
    paper: ["#ffffff", "#fbede7"],
  },
  yellow: {
    tile: ["#b98521", "#b57800", "#ae6c04"],
    glow: ["#bb8f46", "#ba8d42", "#bc832c"],
    rim: ["#f0e3d4", "#e1c8a8", "#e6d3ba"],
    shade: "#7f4d01",
    line: "#573a0b",
    paper: ["#ffffff", "#f6efe7"],
  },
  green: {
    tile: ["#49a057", "#1e9348", "#038948"],
    glow: ["#67ac6f", "#62a96b", "#46a25f"],
    rim: ["#d9ebdc", "#b3d7b9", "#c3dec7"],
    shade: "#006031",
    line: "#114120",
    paper: ["#ffffff", "#eaf3eb"],
  },
  teal: {
    tile: ["#2b9a98", "#058a8d", "#007f86"],
    glow: ["#5bacab", "#54a9a7", "#379da0"],
    rim: ["#d8e9ea", "#b0d4d5", "#c0dcdd"],
    shade: "#00585e",
    line: "#013c3e",
    paper: ["#ffffff", "#e9f3f3"],
  },
  blue: {
    tile: ["#4883e9", "#2f6fde", "#1c61d7"],
    glow: ["#6fa2f9", "#699df5", "#528bee"],
    rim: ["#d7e4fb", "#afc9f7", "#bfd4f9"],
    shade: "#0f4198",
    line: "#153264",
    paper: ["#ffffff", "#e9f0fd"],
  },
  purple: {
    tile: ["#9167dc", "#8552d3", "#7d42d0"],
    glow: ["#aa89ec", "#a683e9", "#9970e2"],
    rim: ["#e8e1fa", "#d1c3f5", "#dacff6"],
    shade: "#572994",
    line: "#37225b",
    paper: ["#ffffff", "#f2eefb"],
  },
  pink: {
    tile: ["#e05693", "#d53a84", "#d21b74"],
    glow: ["#f47fae", "#f078a9", "#e7619b"],
    rim: ["#fadce6", "#f5b9ce", "#f7c7d7"],
    shade: "#980c52",
    line: "#621d3c",
    paper: ["#ffffff", "#fcebf1"],
  },
  graphite: {
    tile: ["#585b61", "#4a4d54", "#41454c"],
    glow: ["#66686e", "#63656b", "#595c62"],
    rim: ["#e4e5e7", "#cbcccf", "#d5d6d8"],
    shade: "#23252a",
    line: "#151619",
    paper: ["#ffffff", "#f0f0f1"],
  },
  white: {
    tile: ["#fefefe", "#f4f4f6", "#e5e5ea"],
    glow: ["#ffffff", "#ffffff", "#ffffff"],
    rim: ["#ffffff", "#ffffff", "#ffffff"],
    shade: "#8a8c96",
    line: "#3c3e46",
    paper: ["#46484f", "#26272c"],
    outline: { large: 0.9, small: 2.2 },
  },
};

export const tileColors = Object.keys(palettes) as TileColor[];

/** The flat color that stands for a tile where only a sample is shown. */
export const sampleOf = (color: Color) =>
  Object.hasOwn(palettes, color) ? palettes[color as TileColor].tile[1] : color;

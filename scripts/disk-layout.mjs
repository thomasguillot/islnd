export const picture = { width: 660, height: 440 };
export const icon = 128;
export const text = 16;
export const app = [146, 184];
export const applications = [514, 184];

/** Where Finder may write a name, with room to spare as it doesn't say where exactly. */
export const label = ([x, y]) => ({ left: x - 62, right: x + 62, top: y + icon / 2, bottom: y + icon / 2 + 32 });

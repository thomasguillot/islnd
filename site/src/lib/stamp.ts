type Sheet = { across: number; down: number; pitch: number; hole: number; corner: number };

/** The outline of a stamp torn from its sheet, with half round holes along each side and a whole tooth at each corner. */
export function perforated({ across, down, pitch, hole, corner }: Sheet, x: number, y: number): string {
  const tooth = pitch - 2 * hole;
  const side = (holes: number, axis: "h" | "v", sign: 1 | -1) => {
    const end = 2 * hole * sign;
    const tear = `a${hole} ${hole} 0 0 0 ${axis === "h" ? `${end} 0` : `0 ${end}`}`;
    const edge = `${axis}${(tooth - corner) * sign}`;
    return edge + Array.from({ length: holes }, () => tear).join(`${axis}${tooth * sign}`) + edge;
  };
  const turn = (right: 1 | -1, below: 1 | -1) => `a${corner} ${corner} 0 0 1 ${corner * right} ${corner * below}`;
  return `M${x + corner} ${y}${side(across, "h", 1)}${turn(1, 1)}${side(down, "v", 1)}${turn(-1, 1)}${side(across, "h", -1)}${turn(-1, -1)}${side(down, "v", -1)}${turn(1, -1)}Z`;
}

const boat = "M123.1 63.9C106 88.4 88.8 117.8 76.6 152.1H123.1ZM135.4 83.5V152.1H177C172.1 132.5 157.4 108 135.4 83.5ZM71.7 164.4C76.6 186.4 88.8 196.2 103.5 196.2H152.5C167.2 196.2 179.5 186.4 184.4 164.4Z";

/** A stamp with a boat cut out of it, on the grid of 256 that the app's symbols have. */
export const stamp = perforated({ across: 4, down: 5, pitch: 44, hole: 12, corner: 5 }, 30, 8) + boat;

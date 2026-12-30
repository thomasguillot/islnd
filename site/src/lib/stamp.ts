/** The outline of a stamp torn from its sheet: a row of half round holes along each side. */
export function perforated(width: number, height: number, across: number, down: number, radius: number, x: number, y: number): string {
  const side = (length: number, holes: number, axis: "h" | "v", sign: 1 | -1) => {
    const step = length / holes;
    const tooth = step - 2 * radius;
    const move = (distance: number) => `${axis}${(distance * sign).toFixed(2)}`;
    const end = (2 * radius * sign).toFixed(2);
    const hole = `a${radius} ${radius} 0 0 0 ${axis === "h" ? `${end} 0` : `0 ${end}`}`;
    return Array.from({ length: holes }, () => move(tooth / 2) + hole + move(tooth / 2)).join("");
  };
  return `M${x} ${y}${side(width, across, "h", 1)}${side(height, down, "v", 1)}${side(width, across, "h", -1)}${side(height, down, "v", -1)}Z`;
}

const boat = "M123.1 63.9C106 88.4 88.8 117.8 76.6 152.1H123.1ZM135.4 83.5V152.1H177C172.1 132.5 157.4 108 135.4 83.5ZM71.7 164.4C76.6 186.4 88.8 196.2 103.5 196.2H152.5C167.2 196.2 179.5 186.4 184.4 164.4Z";

/** A stamp with a boat cut out of it, on the grid of 256 that the app's symbols have. */
export const stamp = perforated(196, 235.2, 4, 5, 12.7, 30, 10) + boat;

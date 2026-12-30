/** The outline of a stamp torn from its sheet: a row of half round holes along each side. */
export function perforated(width: number, height: number, across: number, down: number, radius: number, x = 0, y = 0): string {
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

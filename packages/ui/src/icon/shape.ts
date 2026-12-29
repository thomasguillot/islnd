export type Shape = {
  left: number;
  top: number;
  right: number;
  bottom: number;
  ink: number;
  x: number;
  y: number;
};

type Point = [number, number];

const counts: Record<string, number> = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0 };
const steps = 16;
const rows = 80;

function* segments(path: string): Generator<[string, number[]]> {
  let at = 0;
  const read = (pattern: RegExp) => {
    pattern.lastIndex = at;
    const match = pattern.exec(path);
    if (match) at = pattern.lastIndex;
    return match?.[1];
  };
  let command = "";
  while (true) {
    const letter = read(/[\s,]*([a-zA-Z])/y);
    if (letter) command = letter;
    else if (!/[\s,]*[-+.\d]/y.test(path.slice(at)) || command.toUpperCase() === "Z") return;
    const count = counts[command.toUpperCase()];
    if (count === undefined) return;
    const values: number[] = [];
    while (values.length < count) {
      const isFlag = count === 7 && (values.length === 3 || values.length === 4);
      const value = read(isFlag ? /[\s,]*([01])/y : /[\s,]*([-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?)/iy);
      if (value === undefined) return;
      values.push(Number(value));
    }
    yield [command, values];
    if (command === "M") command = "L";
    if (command === "m") command = "l";
  }
}

function arc(from: Point, values: number[], to: Point): Point[] {
  const [radiusX, radiusY, rotation, large, sweep] = values as [number, number, number, number, number];
  let rx = Math.abs(radiusX);
  let ry = Math.abs(radiusY);
  if (rx === 0 || ry === 0 || (from[0] === to[0] && from[1] === to[1])) return [to];
  const cos = Math.cos((rotation * Math.PI) / 180);
  const sin = Math.sin((rotation * Math.PI) / 180);
  const halfX = (from[0] - to[0]) / 2;
  const halfY = (from[1] - to[1]) / 2;
  const x = cos * halfX + sin * halfY;
  const y = cos * halfY - sin * halfX;
  const grow = Math.max(1, Math.hypot(x / rx, y / ry));
  rx *= grow;
  ry *= grow;
  const spread = (x / rx) ** 2 + (y / ry) ** 2;
  const reach = Math.sqrt(Math.max(0, 1 / spread - 1)) * (large === sweep ? -1 : 1);
  const middleX = (reach * rx * y) / ry;
  const middleY = (-reach * ry * x) / rx;
  const start = Math.atan2((y - middleY) / ry, (x - middleX) / rx);
  let turn = Math.atan2((-y - middleY) / ry, (-x - middleX) / rx) - start;
  if (sweep && turn < 0) turn += 2 * Math.PI;
  if (!sweep && turn > 0) turn -= 2 * Math.PI;
  const centerX = cos * middleX - sin * middleY + (from[0] + to[0]) / 2;
  const centerY = sin * middleX + cos * middleY + (from[1] + to[1]) / 2;
  const count = Math.max(2, Math.ceil(Math.abs(turn) / (Math.PI / steps)));
  return Array.from({ length: count }, (_, index) => {
    const angle = start + (turn * (index + 1)) / count;
    const alongX = rx * Math.cos(angle);
    const alongY = ry * Math.sin(angle);
    return [centerX + cos * alongX - sin * alongY, centerY + sin * alongX + cos * alongY];
  });
}

function curve(points: Point[]): Point[] {
  return Array.from({ length: steps }, (_, index) => {
    const at = (index + 1) / steps;
    let row = points;
    while (row.length > 1) {
      row = row.slice(1).map((point, before) => {
        const previous = row[before]!;
        return [previous[0] + (point[0] - previous[0]) * at, previous[1] + (point[1] - previous[1]) * at];
      });
    }
    return row[0]!;
  });
}

function outlines(path: string): Point[][] {
  const found: Point[][] = [];
  let line: Point[] = [];
  let here: Point = [0, 0];
  let handle: Point = here;
  let before = "";
  for (const [command, values] of segments(path)) {
    const kind = command.toUpperCase();
    const [baseX, baseY] = command === kind ? [0, 0] : here;
    const point = (index: number): Point => [baseX + values[index]!, baseY + values[index + 1]!];
    const mirrored = (kinds: string): Point =>
      kinds.includes(before) ? [2 * here[0] - handle[0], 2 * here[1] - handle[1]] : here;
    const drawCurve = (points: Point[]) => {
      line.push(...curve([here, ...points]));
      handle = points.at(-2)!;
      here = points.at(-1)!;
    };
    if (kind === "M") {
      here = point(0);
      line = [here];
      found.push(line);
    } else if (kind === "Z") {
      here = line[0] ?? here;
      line = [here];
      found.push(line);
    } else if (kind === "C") {
      drawCurve([point(0), point(2), point(4)]);
    } else if (kind === "S") {
      drawCurve([mirrored("CS"), point(0), point(2)]);
    } else if (kind === "Q") {
      drawCurve([point(0), point(2)]);
    } else if (kind === "T") {
      drawCurve([mirrored("QT"), point(0)]);
    } else if (kind === "A") {
      const to = point(5);
      line.push(...arc(here, values, to));
      here = to;
    } else {
      if (kind === "H") here = [baseX + values[0]!, here[1]];
      else if (kind === "V") here = [here[0], baseY + values[0]!];
      else here = point(0);
      line.push(here);
    }
    before = kind;
  }
  return found.filter((points) => points.length > 1);
}

function weigh(drawn: Point[][], top: number, height: number) {
  const row = height / rows;
  const crossings: [number, number][][] = Array.from({ length: rows }, () => []);
  for (const points of drawn) {
    points.forEach(([x, y], index) => {
      const [nextX, nextY] = points[(index + 1) % points.length]!;
      const from = Math.ceil((Math.min(y, nextY) - top) / row - 0.5);
      const to = Math.ceil((Math.max(y, nextY) - top) / row - 0.5);
      for (let at = Math.max(0, from); at < Math.min(rows, to); at += 1) {
        const level = top + (at + 0.5) * row;
        crossings[at]!.push([x + ((level - y) / (nextY - y)) * (nextX - x), nextY > y ? 1 : -1]);
      }
    });
  }
  let ink = 0;
  let sumX = 0;
  let sumY = 0;
  crossings.forEach((found, at) => {
    found.sort((a, b) => a[0] - b[0]);
    let winding = 0;
    found.forEach(([x, turn], index) => {
      const before = found[index - 1]?.[0] ?? x;
      if (winding !== 0) {
        const area = (x - before) * row;
        ink += area;
        sumX += (area * (x + before)) / 2;
        sumY += area * (top + (at + 0.5) * row);
      }
      winding += turn;
    });
  });
  return { ink, x: sumX / ink, y: sumY / ink };
}

type Edges = Pick<Shape, "left" | "top" | "right" | "bottom">;

function edgesOf(drawn: Point[][]): Edges {
  const edges = { left: Infinity, top: Infinity, right: -Infinity, bottom: -Infinity };
  for (const [x, y] of drawn.flat()) {
    edges.left = Math.min(edges.left, x);
    edges.right = Math.max(edges.right, x);
    edges.top = Math.min(edges.top, y);
    edges.bottom = Math.max(edges.bottom, y);
  }
  return edges;
}

export function measureEdges(path: string): Edges {
  return edgesOf(outlines(path));
}

export function measure(path: string): Shape {
  const drawn = outlines(path);
  const edges = edgesOf(drawn);
  return { ...edges, ...weigh(drawn, edges.top, edges.bottom - edges.top) };
}

import { islandShape, islndI, shore } from "../lib/coast";
import waterSource from "./water.glsl?raw";

const vertexShader = "#version 300 es\nin vec2 corner;void main(){gl_Position=vec4(corner,0,1);}";
const uniformNames = ["resolution", "density", "time", "swell", "islands", "islandTurns", "islandCount", "shoreline", "islndI", "colors"] as const;
const bandColors = ["--deep", "--shelf", "--outer", "--inner", "--wet-sand", "--land"];
const frameGap = { hero: 42, footer: 59 };
const stillTime = 41;
const reducedMotion = matchMedia("(prefers-reduced-motion:reduce)");

const shapes: Record<string, Record<string, number | number[]>> = { islandShape, islndI };
const waterShader = waterSource.replace(/\$\{(\w+)\.(\w+)(?:\[(\d)\])?\}/g, (_, group: string, key: string, index?: string) => {
  const entry = shapes[group]![key]!;
  const value = Array.isArray(entry) ? entry[Number(index)]! : entry;
  return Number.isInteger(value) ? `${value}.` : `${value}`;
});

type Island = {
  element: HTMLElement;
  x: number;
  y: number;
  size: number;
  seed: number;
  turn: number;
  isMade: boolean;
  scale: number;
};

type Drawing = {
  gl: WebGL2RenderingContext;
  uniforms: Record<(typeof uniformNames)[number], WebGLUniformLocation | null>;
};

type Sea = {
  element: HTMLElement;
  canvas: HTMLCanvasElement;
  ball: HTMLElement | null;
  ballX: number;
  islands: Island[];
  visible: number;
  frame: number;
  drawing: Drawing | null;
  failed: boolean;
};

let time = stillTime;
let lastFrame = 0;
let nextFrame = 0;
let appMade = false;

const seas = [...document.querySelectorAll<HTMLElement>(".water")].map(
  (element): Sea => ({
    element,
    canvas: element.querySelector("canvas")!,
    ball: element.querySelector<HTMLElement>(".ball"),
    ballX: 0,
    islands: [],
    visible: 0,
    frame: 0,
    drawing: null,
    failed: false,
  }),
);

const readColor = (name: string) => {
  const hex = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  const long = hex.length === 4 ? `#${[...hex.slice(1)].map((digit) => digit + digit).join("")}` : hex;
  return [1, 3, 5].map((at) => parseInt(long.slice(at, at + 2), 16) / 255);
};

function startSea(sea: Sea): boolean {
  const gl = sea.canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, powerPreference: "low-power" });
  if (!gl) return false;
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, vertexShader], [gl.FRAGMENT_SHADER, waterShader]] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.bindAttribLocation(program, 0, "corner");
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return false;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  const uniforms = Object.fromEntries(uniformNames.map((name) => [name, gl.getUniformLocation(program, name)])) as Drawing["uniforms"];
  sea.drawing = { gl, uniforms };
  return true;
}

function measureSea(sea: Sea, { gl, uniforms }: Drawing): void {
  const { element, canvas } = sea;
  const width = element.clientWidth;
  const height = element.clientHeight;
  const density = Math.min(devicePixelRatio || 1, 2, Math.sqrt(3e6 / (width * height)));
  canvas.width = Math.round(width * density);
  canvas.height = Math.round(height * density);
  gl.viewport(0, 0, canvas.width, canvas.height);
  gl.uniform2f(uniforms.resolution, canvas.width, canvas.height);
  gl.uniform1f(uniforms.density, density);
  gl.uniform3fv(uniforms.colors, bandColors.flatMap(readColor));

  sea.islands = [...element.querySelectorAll<HTMLElement>(".island")].map((island) => ({
    element: island,
    x: island.offsetLeft + island.offsetWidth / 2,
    y: island.offsetTop + island.offsetHeight / 2,
    size: island.offsetWidth,
    seed: Number(island.dataset.seed),
    turn: (Number(island.dataset.turn) * Math.PI) / 180,
    isMade: island.classList.contains("made"),
    scale: 0,
  }));
  gl.uniform1i(uniforms.islandCount, sea.islands.length);
  if (sea.islands.length) gl.uniform1fv(uniforms.islandTurns, sea.islands.map((island) => island.turn));

  const letter = element.querySelector(".islnd-i");
  if (letter) {
    const box = letter.getBoundingClientRect();
    const frame = element.getBoundingClientRect();
    gl.uniform3f(uniforms.islndI, box.x - frame.x + box.width / 2, box.y - frame.y + box.height / 2, box.width / 100);
    gl.uniform4f(uniforms.shoreline, shore.footerInset, 1, shore.width, shore.footerShift);
  } else {
    gl.uniform3f(uniforms.islndI, 0, 0, 0);
    gl.uniform4f(uniforms.shoreline, height - shore.heroInset, -1, shore.width, 0);
  }
  if (sea.ball) sea.ballX = sea.ball.offsetLeft + shore.footerShift;
}

const waveAt = (x: number, moment: number) => 5 * Math.sin(moment * 0.46 + x / 420) + 2 * Math.sin(moment * 0.7 - x / 190);

function moveBall(sea: Sea, ball: HTMLElement): void {
  const shadow = ball.querySelector<HTMLElement>(".shadow")!;
  const seams = ball.querySelector<SVGElement>(".seams")!;
  const lift = reducedMotion.matches ? 0 : waveAt(sea.ballX, time - 0.7);
  const water = reducedMotion.matches ? 0 : waveAt(sea.ballX, time);
  const wet = Math.min(1, Math.max(0, (water - lift + 4) / 8));
  ball.style.transform = `translate(${(lift * 0.55).toFixed(2)}px,${(-lift * 1.1).toFixed(2)}px)`;
  seams.style.transform = `rotate(${(-14 + lift * 3.2).toFixed(2)}deg)`;
  shadow.style.opacity = (1 - wet * 0.6).toFixed(2);
}

function growMadeIsland(sea: Sea, island: Island): boolean {
  if (!appMade) return false;
  if (sea.visible > innerHeight * 0.45) island.element.classList.add("risen");
  if (island.scale === 1) return false;
  const { scale } = getComputedStyle(island.element);
  island.scale = scale === "none" ? 1 : parseFloat(scale);
  return island.element.classList.contains("risen") && island.scale < 1;
}

function drawSea(sea: Sea, { gl, uniforms }: Drawing): boolean {
  let isGrowing = false;
  if (sea.islands.length) {
    const values = sea.islands.flatMap((island) => {
      if (island.isMade) isGrowing = growMadeIsland(sea, island);
      return [island.x, island.y, island.size * (island.isMade ? island.scale : 1), island.seed];
    });
    gl.uniform4fv(uniforms.islands, values);
  }
  gl.uniform1f(uniforms.time, reducedMotion.matches ? stillTime : time);
  gl.uniform1f(uniforms.swell, reducedMotion.matches ? 0 : 1);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  if (sea.ball) {
    if (reducedMotion.matches || sea.frame % 2 === 0) moveBall(sea, sea.ball);
    sea.frame += 1;
  }
  sea.element.classList.add("live");
  return isGrowing;
}

const seaInView = () =>
  document.hidden ? undefined : seas.filter((sea) => sea.drawing && sea.visible > 0).sort((a, b) => b.visible - a.visible)[0];

function step(now: number): void {
  nextFrame = 0;
  const sea = seaInView();
  if (!sea?.drawing) return;
  if (!reducedMotion.matches) time += Math.min(now - lastFrame, 70) / 1000;
  lastFrame = now;
  const isGrowing = drawSea(sea, sea.drawing);
  if (!reducedMotion.matches || isGrowing) {
    nextFrame = window.setTimeout(() => (nextFrame = requestAnimationFrame(step)), sea.ball ? frameGap.footer : frameGap.hero);
  }
}

function wake(): void {
  if (nextFrame) return;
  lastFrame = performance.now();
  nextFrame = requestAnimationFrame(step);
}

const viewObserver = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      const sea = seas.find(({ element }) => element === entry.target)!;
      sea.visible = entry.intersectionRect.height;
      if (!entry.isIntersecting || sea.drawing || sea.failed) continue;
      if (startSea(sea)) measureSea(sea, sea.drawing!);
      else sea.failed = true;
    }
    wake();
  },
  { threshold: Array.from({ length: 21 }, (_, index) => index / 20) },
);

const sizeObserver = new ResizeObserver((entries) => {
  for (const { target } of entries) {
    const sea = seas.find(({ element }) => element === target)!;
    if (!sea.drawing) continue;
    measureSea(sea, sea.drawing);
    drawSea(sea, sea.drawing);
  }
});

for (const sea of seas) {
  viewObserver.observe(sea.element);
  sizeObserver.observe(sea.element);
  sea.canvas.addEventListener("webglcontextlost", () => {
    sea.drawing = null;
    sea.failed = true;
    sea.element.classList.remove("live");
  });
}
document.addEventListener("visibilitychange", wake);
reducedMotion.addEventListener("change", () => {
  for (const sea of seas) if (sea.drawing) drawSea(sea, sea.drawing);
  wake();
});

export function raiseIsland(): void {
  appMade = true;
  wake();
}

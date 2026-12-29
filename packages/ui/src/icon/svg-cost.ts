import { PictureError } from "./picture-error";
import { readRaster, toBytes, type Size } from "./raster";
import { measureEdges } from "./shape";
import { attribute, isFilterStep, number, type FilterStep, type Item } from "./svg-items";
import type { SvgElement, Tally } from "./svg-parse";

const unreadable = () => new PictureError("unreadable");
const unsupported = () => new PictureError("unsupported");
const tooLarge = () => new PictureError("too-large");

// Costs are in twentieths of a millisecond, measured in WebKit on an M-series Mac.
const mostWork = 20_000;
const mostSteps = 20;
const mostFiltered = 20;
const mostOfEach = 50;
const largestArea = 16;
const filterCost = 5_500;
const maskCost = 1_300;
const dashCost = 9_000;
const layerCost = 380;
const letterCost = 3;
const megapixelCost = 100;
const stepCosts: Record<FilterStep, number> = {
  feGaussianBlur: 1_100,
  feOffset: 1_200,
  feBlend: 4_200,
  feColorMatrix: 700,
  feComponentTransfer: 900,
  feComposite: 3_700,
  feFlood: 300,
  feMerge: 200,
  feMergeNode: 1_800,
  feDropShadow: 14_000,
};
const shared = ["mask", "clipPath", "pattern"];

type Load = { work: number; filter: number; mask: number; clipPath: number; pattern: number };

function outlineCost(characters: number): number {
  return characters * 0.02 + mostWork * (characters / 40_000) ** 2;
}

function imageCost(link: string): number {
  if (!/^data:/i.test(link)) return 0;
  const [, body] = /^data:image\/(?:png|jpe?g|webp);base64,([A-Za-z0-9+/]+={0,2})$/i.exec(link.replace(/\s/g, "")) ?? [];
  if (!body) throw unsupported();
  let raster: Size | undefined;
  try {
    raster = readRaster(toBytes(body));
  } catch (error) {
    throw error instanceof PictureError ? error : unreadable();
  }
  if (!raster) throw unreadable();
  return (raster.width * raster.height * megapixelCost) / 1_000_000;
}

type Edges = { left: number; top: number; right: number; bottom: number };

function shapeEdges(item: Item): Edges | undefined {
  const [x = 0, y = 0, width = 0, height = 0, cx = 0, cy = 0, r = 0, rx = r, ry = r] = [
    "x", "y", "width", "height", "cx", "cy", "r", "rx", "ry",
  ].map((name) => {
    const text = attribute(item, name);
    return text === undefined ? undefined : number(text);
  });
  if (item.kind === "path") return measureEdges(attribute(item, "d") ?? "");
  if (item.kind === "rect" || item.kind === "image") return { left: x, top: y, right: x + width, bottom: y + height };
  if (item.kind === "circle" || item.kind === "ellipse") return { left: cx - rx, top: cy - ry, right: cx + rx, bottom: cy + ry };
  return undefined;
}

function sizeOfDrawn(items: Item[], drawn: Item, edgesOf: (item: Item) => Edges | undefined): Size | undefined {
  const within = items.slice(drawn.index, drawn.end);
  const all = { left: Infinity, top: Infinity, right: -Infinity, bottom: -Infinity };
  for (const item of within) {
    if (item !== drawn && attribute(item, "transform")) return undefined;
    if (item.kind === "g") continue;
    const edges = edgesOf(item);
    if (!edges) return undefined;
    all.left = Math.min(all.left, edges.left);
    all.top = Math.min(all.top, edges.top);
    all.right = Math.max(all.right, edges.right);
    all.bottom = Math.max(all.bottom, edges.bottom);
  }
  return { width: all.right - all.left, height: all.bottom - all.top };
}

function areaOf(region: SvgElement, units: string, scale: number, box: Size, drawn: () => Size | undefined): number {
  const isFollowing = attribute(region, units) !== "userSpaceOnUse";
  const base = isFollowing ? drawn() : box;
  if (!base) return largestArea;
  const share = (name: "width" | "height") => {
    const text = attribute(region, name) ?? "120%";
    const part = text.endsWith("%") ? number(text.slice(0, -1)) / 100 : number(text.replace(/px$/, "")) / (isFollowing ? 1 : box[name]);
    return (Math.abs(part) * scale * base[name]) / box[name];
  };
  const area = share("width") * share("height");
  return area < largestArea ? area : largestArea;
}

type Find = (id: string) => Item | undefined;

function finder(items: Item[]): Find {
  const targets = new Map<string, Item>();
  const repeated = new Set<string>();
  for (const item of items) {
    const id = attribute(item, "id");
    if (id === undefined) continue;
    if (targets.has(id)) repeated.add(id);
    else targets.set(id, item);
  }
  return (id) => {
    if (repeated.has(id)) throw unsupported();
    return targets.get(id);
  };
}

const linksOf = (item: Item) => item.attributes.filter(([name]) => name === "href").map(([, value]) => value);

function useTargets(item: Item, find: Find): Item[] {
  if (item.kind !== "use") return [];
  return linksOf(item).flatMap((link) => {
    if (/[&%]/.test(link)) throw unsupported();
    return (link.startsWith("#") && find(link.slice(1))) || [];
  });
}

const layersOf = (item: Item, find: Find) =>
  item.references.flatMap(({ id }) => find(id) ?? []).filter(({ kind }) => shared.includes(kind));

const patternsOf = (item: Item, find: Find) => item.paints.flatMap((id) => find(id) ?? []).filter(({ kind }) => kind === "pattern");

function checkCounts(total: Omit<Load, "work">) {
  if (total.filter > mostFiltered || Math.max(total.mask, total.clipPath, total.pattern) > mostOfEach) throw tooLarge();
}

function checkDefinitions(items: Item[], find: Find) {
  const count = (test: (kind: string) => boolean) => items.filter(({ kind }) => test(kind)).length;
  if (count(isFilterStep) > mostSteps || shared.some((one) => count((kind) => kind === one) > mostOfEach)) throw tooLarge();

  const direct = { filter: 0, mask: 0, clipPath: 0, pattern: 0 };
  for (const { references } of items) {
    for (const { id } of references) {
      const kind = find(id)?.kind;
      if (kind === "filter" || kind === "mask" || kind === "clipPath") direct[kind] += 1;
    }
  }
  checkCounts(direct);
}

function checkNesting(items: Item[], find: Find) {
  const usesBefore = [0];
  const layersBefore = [0];
  for (const item of items) {
    if ([...shared, "filter"].includes(item.kind) && linksOf(item).length > 0) throw unsupported();
    const isLayered = layersOf(item, find).length > 0 || patternsOf(item, find).length > 0;
    usesBefore.push(usesBefore.at(-1)! + Number(item.kind === "use"));
    layersBefore.push(layersBefore.at(-1)! + Number(isLayered));
  }
  const holdsAny = (before: number[], { index, end }: Item) => before[end]! > before[index]!;
  for (const item of items) {
    if (useTargets(item, find).some((target) => holdsAny(usesBefore, target))) throw unsupported();
    if (!shared.includes(item.kind)) continue;
    const reached = items.slice(item.index, item.end).flatMap((inside) => useTargets(inside, find));
    if ([item, ...reached].some((one) => holdsAny(layersBefore, one))) throw unsupported();
  }
}

type Filter = { cost: number; radius: number };

function checkRadius(radius: number, scale: number) {
  if (!(radius * (scale === Infinity ? 1 : scale) <= 0.25)) throw unsupported();
}

function readFilters(items: Item[], box: Size): Map<Item, Filter> {
  const filters = new Map<Item, Filter>();
  for (const item of items) {
    if (item.kind !== "filter") continue;
    const whole = attribute(item, "primitiveUnits") === "objectBoundingBox" ? 1 : Math.max(box.width, box.height);
    let cost = filterCost;
    let radius = 0;
    for (const step of items.slice(item.index, item.end)) {
      if (!isFilterStep(step.kind)) continue;
      cost += stepCosts[step.kind];
      const radii = attribute(step, "stdDeviation")?.split(/[\s,]+/) ?? [];
      if (radii.length > 2) throw unsupported();
      radius = Math.max(radius, ...radii.map((one) => number(one) / whole));
    }
    checkRadius(radius, 1);
    filters.set(item, { cost, radius });
  }
  return filters;
}

type Drawing = { items: Item[]; box: Size; find: Find; tally: Tally };

function ownLoads({ items, box, find, tally }: Drawing): Load[] {
  const filters = readFilters(items, box);
  const known = new Map<Item, Edges | undefined>();
  const edgesOf = (item: Item) => {
    if (!known.has(item)) {
      tally.measured += 1;
      known.set(item, shapeEdges(item));
    }
    return known.get(item);
  };
  const isPlain = (clip: Item) =>
    clip.end - clip.index <= 2 && !items.slice(clip.index + 1, clip.end).some(({ isText, kind }) => isText || kind === "use");
  // What a use or a layer brings in may be scaled again by whatever refers to it.
  const outerScale = items
    .filter((item) => item.kind === "use" || layersOf(item, find).length > 0)
    .reduce((largest, { scale }) => Math.max(largest, scale), 1);

  return items.map((item) => {
    const load: Load = { work: 1, filter: 0, mask: 0, clipPath: 0, pattern: 0 };
    const scale = item.scale * outerScale;
    const shapes = shapesIn(item, find);
    const patterns = patternsOf(item, find).length * shapes;
    load.pattern = patterns;
    load.work += patterns * layerCost;
    if (item.isText) load.work += item.letters * letterCost;
    if (item.isDashed) load.work += shapes * dashCost;
    if (item.kind === "image") for (const link of linksOf(item)) load.work += imageCost(link);
    for (const [name, value] of item.attributes) {
      if (name === "d" || name === "points") load.work += outlineCost(value.length);
    }
    for (const { property, id } of item.references) {
      const target = find(id);
      const areaShare = (units: string) =>
        areaOf(target!, units, scale, box, () => sizeOfDrawn(items, item, edgesOf)) / largestArea;
      if (target?.kind === "filter" && property.endsWith("filter")) {
        const { cost, radius } = filters.get(target)!;
        checkRadius(radius, scale);
        load.filter += 1;
        load.work += cost * areaShare("filterUnits");
      } else if (target?.kind === "mask") {
        load.mask += 1;
        load.work += maskCost * areaShare("maskUnits");
      } else if (target?.kind === "clipPath") {
        load.clipPath += 1;
        load.work += isPlain(target) ? layerCost : layerCost * 2;
      }
    }
    return load;
  });
}

function shapesIn(item: Item, find: Find): number {
  if (item.end > item.index + 1) return 0;
  return Math.max(1, ...useTargets(item, find).map(({ index, end }) => end - index));
}

const keys = ["work", "filter", "mask", "clipPath", "pattern"] as const;

function add(sum: Load, load: Load, times = 1): Load {
  const result = { ...sum };
  for (const key of keys) result[key] += load[key] * times;
  return result;
}

export function checkCost(items: Item[], box: Size, tally: Tally) {
  const find = finder(items);
  checkDefinitions(items, find);
  checkNesting(items, find);
  const own = ownLoads({ items, box, find, tally });
  const repeats = items.map((item) => [
    ...[...useTargets(item, find), ...layersOf(item, find)].map((target) => ({ target, times: 1 })),
    ...patternsOf(item, find).map((target) => ({ target, times: shapesIn(item, find) })),
  ]);
  let loads = own;
  // A use can lead to a layer, whose content can hold one more use: three steps, and nothing deeper is allowed.
  for (let step = 0; step <= 3; step += 1) {
    const before: Load[] = [{ work: 0, filter: 0, mask: 0, clipPath: 0, pattern: 0 }];
    for (const load of loads) before.push(add(before.at(-1)!, load));
    const total = before.at(-1)!;
    if (total.work > mostWork) throw tooLarge();
    checkCounts(total);
    loads = own.map((load, index) =>
      repeats[index]!.reduce(
        (sum, { target, times }) => add(add(sum, before[target.end]!, times), before[target.index]!, -times),
        load,
      ),
    );
  }
}

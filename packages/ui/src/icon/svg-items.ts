import { PictureError } from "./picture-error";
import { readSheet, readStyle, type Declaration } from "./svg-css";
import { decode, type SvgElement, type SvgTree } from "./svg-parse";

const unsupported = () => new PictureError("unsupported");

const filterSteps = [
  "feGaussianBlur", "feOffset", "feBlend", "feColorMatrix", "feComponentTransfer",
  "feComposite", "feFlood", "feMerge", "feMergeNode", "feDropShadow",
] as const;
export type FilterStep = (typeof filterSteps)[number];
const channels = ["feFuncR", "feFuncG", "feFuncB", "feFuncA"];
const harmlessAnimations = ["opacity", "fill-opacity", "stroke-opacity", "stop-opacity", "stroke-dashoffset", "offset"];
const movingAnimations = ["animateTransform", "animateMotion"];
const reshapes = /transform|translate|rotate|scale|zoom|offset-|(?<![-\w])(?:x|y|r|d|cx|cy|rx|ry|width|height)\s*:/i;

const mattersForCost =
  /^(?:id|class|style|filter|mask|clip-path|fill|stroke|stroke-dasharray|stdDeviation|attributeName|transform|patternTransform|preserveAspectRatio|viewBox|x|y|r|cx|cy|rx|ry|d|points|width|height|\w+Units)$/;

type Reference = { property: string; id: string };
export type Item = SvgElement & {
  index: number;
  look: Declaration[];
  scale: number;
  references: Reference[];
  paints: string[];
  isDashed: boolean;
  isText: boolean;
};

export const attribute = (item: SvgElement, name: string) => item.attributes.find(([key]) => key === name)?.[1];
export const isFilterStep = (kind: string): kind is FilterStep => (filterSteps as readonly string[]).includes(kind);
export const number = (text: string | undefined) => (text !== undefined && /^[-+]?[\d.]{1,20}(?:e-?\d)?$/i.test(text) ? Number(text) : NaN);

function scaleOf(transform: string): number {
  let scale = 1;
  for (const step of transform.split(")")) {
    if (step.trim() === "") continue;
    const [name, list = ""] = step.replace(/^[\s,]+/, "").split("(");
    const values = list.trim().split(/[\s,]+/).map(Number);
    const [a = NaN, b = a, c = NaN, d = NaN] = values.map(Math.abs);
    if (name!.trim() === "scale") scale *= Math.max(a, b);
    else if (name!.trim() === "matrix") scale *= Math.max(a + c, b + d);
    else if (!["translate", "rotate"].includes(name!.trim())) return Infinity;
  }
  return Number.isNaN(scale) ? Infinity : scale;
}

function idIn(value: string): string | undefined {
  const end = value.indexOf(")");
  const inside = value.slice("url(".length, end).trim();
  const target = /^(?:"[^"]*"|'[^']*')$/.test(inside) ? inside.slice(1, -1).trim() : inside;
  if (end === -1 || /["'(%\s]/.test(target)) throw unsupported();
  return target.includes("#") ? target.slice(target.lastIndexOf("#") + 1) : undefined;
}

function referencesOf(look: Declaration[]): Reference[] {
  return look.flatMap(({ property, value }) => {
    const isLayer = property.endsWith("filter") || property === "clip-path" || (property.startsWith("mask") && property !== "mask-type");
    const isPaint = property === "fill" || property === "stroke";
    if ((!isLayer && !isPaint) || value === "" || value.toLowerCase() === "none") return [];
    if (isPaint && !/url\(/i.test(value)) return [];
    if (property === "backdrop-filter" || !value.toLowerCase().startsWith("url(")) throw unsupported();
    const rest = value.slice(value.indexOf(")") + 1).replace(/^\s*!important$/i, "");
    if (isLayer ? rest !== "" : /url\(/i.test(rest)) throw unsupported();
    const id = idIn(value);
    return id === undefined ? [] : [{ property, id }];
  });
}

export function readItems({ elements, css }: SvgTree): Item[] {
  const classes = readSheet(css);
  const items: Item[] = [];
  const movesByStyle = reshapes.test(css);
  elements.forEach((element, index) => {
    const { kind } = element;
    if (["marker", "font", "glyph"].includes(kind) || /^glyph|-glyph$/.test(kind)) throw unsupported();
    if (kind.startsWith("fe") && !isFilterStep(kind) && !channels.includes(kind)) throw unsupported();
    const attributes = element.attributes.map(([name, value]): [string, string] => {
      if (name === "xmlns" && (value.includes("1999/xhtml") || /&(?!\w+;$)/.test(value))) throw unsupported();
      if (name === "xml:id" || (name === "href" && value.slice(0, 64).includes("&"))) throw unsupported();
      return [name, mattersForCost.test(name) ? decode(value) : value];
    });
    const outer = items[element.parent];
    const item: Item = {
      ...element,
      attributes,
      index,
      look: [],
      scale: 1,
      references: [],
      paints: [],
      isDashed: false,
      isText: kind === "text" || (outer?.isText ?? false),
    };
    if (/^(?:animate|set)/.test(kind) && !movingAnimations.includes(kind)) {
      if (!harmlessAnimations.includes(attribute(item, "attributeName") ?? "")) throw unsupported();
    }

    item.look = attributes.flatMap(([name, value]) => {
      if (name === "style") return readStyle(value);
      if (name === "class") return [...new Set(value.split(/\s+/))].flatMap((one) => classes.get(one) ?? []);
      return /^(?:filter|mask|clip-path|fill|stroke|stroke-dasharray)$/.test(name) ? [{ property: name, value }] : [];
    });

    const isStretched =
      movesByStyle ||
      item.look.some(({ property }) => reshapes.test(`${property}:`)) ||
      attributes.some(([name, value]) => name.endsWith("ContentUnits") && value === "objectBoundingBox") ||
      (index > 0 ? attribute(item, "viewBox") !== undefined : /slice/.test(attribute(item, "preserveAspectRatio") ?? ""));
    const own = Math.max(...["transform", "patternTransform"].map((name) => scaleOf(attribute(item, name) ?? "")));
    item.scale = isStretched ? Infinity : own * (outer?.scale ?? 1);
    item.isDashed =
      (outer?.isDashed ?? false) ||
      item.look.some(({ property, value }) => property === "stroke-dasharray" && !/^(?:none|0)?$/.test(value));
    const references = referencesOf(item.look);
    const isPaint = ({ property }: Reference) => property === "fill" || property === "stroke";
    const paints = references.filter(isPaint).map(({ id }) => id);
    item.references = references.filter((reference) => !isPaint(reference));
    item.paints = paints.length > 0 ? paints : (outer?.paints ?? []);
    items.push(item);
  });
  if (elements.some(({ kind }) => movingAnimations.includes(kind))) for (const item of items) item.scale = Infinity;
  return items;
}


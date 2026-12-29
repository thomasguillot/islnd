import { islandShape, islndI } from "./coast";
import { islands } from "./islands";

const values: Record<string, Record<string, number | number[]>> = { islandShape, islndI };

export const fillShader = (source: string) =>
  source
    .replaceAll("${islands.length}", `${islands.length}`)
    .replace(/\$\{(\w+)\.(\w+)(?:\[(\d)\])?\}/g, (_, group: string, key: string, index?: string) => {
      const entry = values[group]![key]!;
      const value = Array.isArray(entry) ? entry[Number(index)]! : entry;
      return Number.isInteger(value) ? `${value}.` : `${value}`;
    });

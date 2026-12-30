import { tileSvg, type IconSpec } from "@islnd/ui/tile";

const trim = (svg: string) =>
  svg
    .replace(/viewBox="[^"]+"/, 'viewBox="-12.136 -12.136 124.272 124.272"')
    .replace(/ (width|height)="1024"/g, "")
    .replace(/>\s+</g, "><")
    .trim();

function turnLight(svg: string, degrees: number): string {
  const angle = (degrees * Math.PI) / 180;
  return svg
    .replace(/(<linearGradient id="tile"|<radialGradient id="glow")/g, `$1 gradientTransform="rotate(${-degrees} 50 50)"`)
    .replace(/translate\(0 2\.4\)/, `translate(${(2.4 * Math.sin(angle)).toFixed(2)} ${(2.4 * Math.cos(angle)).toFixed(2)})`);
}

export const svgUri = (svg: string) =>
  `data:image/svg+xml,${encodeURIComponent(svg)}`
    .replace(/%20/g, " ")
    .replace(/%3D/g, "=")
    .replace(/%22/g, "'")
    .replace(/%2F/g, "/")
    .replace(/%3A/g, ":");

export function iconUri(spec: IconSpec, set: "default" | "classic" = "classic", turn = 0): string {
  const svg = trim(tileSvg(spec, set, 1024));
  return svgUri(turn ? turnLight(svg, turn) : svg);
}

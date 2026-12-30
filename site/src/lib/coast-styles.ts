import { sampleOf, tileColors } from "@islnd/ui/palette";
import { footerWaterAt } from "./coast";
import { islands } from "./islands";

const rule = (selector: string, properties: Record<string, string>) =>
  `${selector}{${Object.entries(properties)
    .map(([name, value]) => `--${name}:${value}`)
    .join(";")}}`;

export function coastStyles(): string {
  return [
    ...islands.map(({ desktop: [x, y, size], phone: [phoneX, phoneY, phoneSize] = [0, 0, 0], turn }, index) => {
      const angle = (turn * Math.PI) / 180;
      return rule(`.island-${index}`, {
        x: `${x}%`,
        y: `${y}%`,
        "desktop-size": `${size}px`,
        "phone-x": `${phoneX}%`,
        "phone-y": `${phoneY}px`,
        "phone-size": `${phoneSize}px`,
        turn: `${turn}deg`,
        "shadow-x": Math.sin(angle).toFixed(3),
        "shadow-y": Math.cos(angle).toFixed(3),
      });
    }),
    rule(".ball", { x: "690px", y: `${footerWaterAt(690)}px`, "phone-x": "120px", "phone-y": `${footerWaterAt(120)}px` }),
    ...tileColors.map((color) => rule(`.colors .${color} i`, { color: sampleOf(color) })),
  ].join("\n");
}

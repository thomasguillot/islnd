import { expect, it } from "vitest";
import source from "../scripts/water.glsl?raw";
import { islndI } from "./coast";
import { islands } from "./islands";
import { fillShader } from "./shader";

const shader = fillShader(source);

it("has room for every island", () => {
  expect(shader).toContain(`uniform vec4 islands[${islands.length}];`);
  expect(shader).toContain(`uniform float islandTurns[${islands.length}];`);
});

it("takes the footer's i from the same points as the drawing", () => {
  for (const [x, y] of [islndI.foot, islndI.neck, islndI.dot]) expect(shader).toContain(`vec2(${x}, ${Number.isInteger(y) ? `${y}.` : y})`);
  expect(source).not.toContain("46.2");
});

it("leaves nothing to fill in", () => expect(shader).not.toContain("${"));

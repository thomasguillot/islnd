import { PNG } from "pngjs";
import { apca, toRgb } from "../../packages/ui/src/contrast.fixture.ts";

export const pixels = async (page) => PNG.sync.read(await page.screenshot());

export function* within(image, box, margin) {
  const bottom = Math.min(image.height, Math.ceil(box.bottom + margin));
  const right = Math.min(image.width, Math.ceil(box.right + margin));
  for (let y = Math.max(0, Math.floor(box.top - margin)); y < bottom; y++) {
    for (let x = Math.max(0, Math.floor(box.left - margin)); x < right; x++) {
      const at = (y * image.width + x) * 4;
      yield [image.data[at], image.data[at + 1], image.data[at + 2]];
    }
  }
}

/** The lowest contrast of a text with any pixel behind it. */
export function lowestContrast(image, color, boxes) {
  let lowest = Infinity;
  for (const box of boxes) for (const behind of within(image, box, 0)) lowest = Math.min(lowest, Math.abs(apca(toRgb(color), behind)));
  return lowest;
}

/** Chromium follows this Mac's own Reduce transparency. WebKit never tells a page about it. */
export async function setMedia(page, isStill, isSolid) {
  if (page.context().browser().browserType().name() !== "chromium") return;
  const session = await page.context().newCDPSession(page);
  const features = [
    { name: "prefers-reduced-motion", value: isStill ? "reduce" : "no-preference" },
    { name: "prefers-reduced-transparency", value: isSolid ? "reduce" : "no-preference" },
  ];
  await session.send("Emulation.setEmulatedMedia", { features });
}

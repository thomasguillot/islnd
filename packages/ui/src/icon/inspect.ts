import { drawBitmap } from "./canvas";
import { isSquare, readPicture } from "./picture";
import { asPictureError } from "./picture-error";
import type { PictureLook } from "./picture-tile";

const sampleSide = 64;

export async function inspectPicture(dataUrl: string): Promise<Required<PictureLook>> {
  return asPictureError(async () => {
    const picture = readPicture(dataUrl);
    const { canvas, context } = await drawBitmap(picture, sampleSide);
    const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
    const linear = (value: number) => (value / 255) ** 2.2;
    let clear = 0;
    let light = 0;
    for (let at = 0; at < data.length; at += 4) {
      const [red, green, blue, alpha] = data.subarray(at, at + 4) as unknown as [number, number, number, number];
      if (alpha < 128) clear += 1;
      else if (0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue) > 0.75) light += 1;
    }
    const all = data.length / 4;
    const isLogo = clear / all >= 0.1;
    return {
      fit: isSquare(picture) && !isLogo ? "fill" : "inset",
      tile: isLogo && light > (all - clear) * 0.6 ? "graphite" : "white",
    };
  });
}

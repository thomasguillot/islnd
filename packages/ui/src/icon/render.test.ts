import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PictureError } from "./picture-error";
import { png, toBytes } from "./pictures.fixture";
import { readPicture } from "./picture";
import { pictureFor, preparePicture } from "./prepare";
import { renderIcon } from "./render";

type Canvas = { width: number; height: number; draws: { source: string; box: number[] }[] };

let refuse: (source: string) => boolean;
let turned: boolean;
let canvases: Canvas[];
let pixel: (x: number, y: number) => [number, number, number, number];
let noisy: boolean;
let decoded: number;
let breakCanvas: "" | "context" | "draw" | "blob" | "read";

class FakeImage {
  src = "";
  naturalWidth = 0;
  naturalHeight = 0;
  async decode() {
    decoded += 1;
    if (refuse(this.src)) throw new DOMException("broken", "EncodingError");
    if (!this.src.startsWith("data:image/png")) return;
    const header = Buffer.from(toBytes(this.src));
    const size = [header.readUInt32BE(16), header.readUInt32BE(20)] as const;
    [this.naturalWidth, this.naturalHeight] = turned ? [size[1], size[0]] : size;
  }
}

class FakeCanvas implements Canvas {
  width = 0;
  height = 0;
  draws: Canvas["draws"] = [];

  getContext() {
    if (breakCanvas === "context") return null;
    return {
      drawImage: (image: FakeImage | FakeCanvas, ...box: number[]) => {
        if (breakCanvas === "draw") throw new DOMException("no", "InvalidStateError");
        this.draws.push({ source: image instanceof FakeCanvas ? "canvas" : decodeURIComponent(image.src), box });
      },
      getImageData: (_x: number, _y: number, width: number, height: number) => {
        if (breakCanvas === "read") throw new DOMException("no", "SecurityError");
        const data = Array.from({ length: width * height }, (_, at) =>
          pixel((at % width) / width, Math.floor(at / width) / height),
        );
        return { data: Uint8ClampedArray.from(data.flat()), width, height };
      },
    };
  }

  toDataURL() {
    const incompressible = this.height * (this.width * 4 + 1) + 4096;
    return png(this.width, this.height, noisy ? incompressible : undefined);
  }

  toBlob(done: (blob: Blob | null) => void) {
    done(breakCanvas === "blob" ? null : new Blob([`${this.width}x${this.height}`]));
  }
}

beforeEach(() => {
  refuse = () => false;
  turned = false;
  noisy = false;
  decoded = 0;
  breakCanvas = "";
  canvases = [];
  pixel = () => [90, 90, 200, 255];
  vi.stubGlobal("Image", FakeImage);
  vi.stubGlobal("document", {
    createElement: () => {
      const canvas = new FakeCanvas();
      canvases.push(canvas);
      return canvas;
    },
  });
});
afterEach(() => vi.unstubAllGlobals());

describe("renderIcon", () => {
  it("gives a PNG for every size of the set", async () => {
    const icons = await renderIcon({ kind: "letter", letter: "A", color: "red" }, "classic");
    expect(icons.map((icon) => icon.pixels)).toEqual([16, 32, 64, 128, 256, 512, 1024]);
    expect(new TextDecoder().decode(icons[2]!.png)).toBe("64x64");
    expect(await renderIcon({ kind: "letter", letter: "A", color: "red" }, "default")).toHaveLength(6);
    for (const [index, { pixels }] of icons.entries()) {
      const canvas = canvases[index]!;
      expect([canvas.width, canvas.height]).toEqual([pixels, pixels]);
      expect(canvas.draws).toHaveLength(1);
      expect(canvas.draws[0]!.box).toEqual([0, 0, pixels, pixels]);
      expect(canvas.draws[0]!.source).toContain(`width="${pixels}" height="${pixels}"`);
    }
  });

  it("says so when a picture doesn't decode", async () => {
    refuse = (source) => source.startsWith("data:image/png");
    const icon = renderIcon({ kind: "picture", dataUrl: png(10, 10) }, "default");
    await expect(icon).rejects.toThrow(PictureError);
    await expect(icon).rejects.toMatchObject({ code: "unreadable" });
  });

  it("refuses a picture that is too large before decoding it", async () => {
    const icon = renderIcon({ kind: "picture", dataUrl: png(10, 10, 7_000_000) }, "default");
    await expect(icon).rejects.toMatchObject({ code: "too-large" });
    expect(canvases).toEqual([]);
  });

  it("draws a picture once and makes every size from that bitmap", async () => {
    const original = png(2000, 1500);
    await renderIcon({ kind: "picture", dataUrl: original }, "classic");
    const [bitmap, ...sizes] = canvases;
    expect([bitmap!.width, bitmap!.height]).toEqual([1024, 768]);
    expect(bitmap!.draws).toHaveLength(1);
    expect(bitmap!.draws[0]).toEqual({ source: original, box: [0, 0, 1024, 768] });
    expect(sizes).toHaveLength(7);
    for (const { draws } of sizes) {
      expect(draws[0]!.source).toContain(png(1024, 768));
      expect(draws[0]!.source).not.toContain(original);
    }
  });

  it("takes the shape of a rotated photo from the decoder", async () => {
    turned = true;
    await renderIcon({ kind: "picture", dataUrl: png(900, 300) }, "default");
    const [bitmap, ...sizes] = canvases;
    expect([bitmap!.width, bitmap!.height]).toEqual([300, 900]);
    const [, width, height] = sizes[0]!.draws[0]!.source.match(/<image x="\S+" y="\S+" width="(\S+)" height="(\S+)"/)!;
    expect(Number(height) / Number(width)).toBeCloseTo(3, 1);
  });

  it("neither enlarges a small picture nor keeps more than 1024 px of a large one", async () => {
    for (const [picture, size] of [[png(100, 50), [100, 50]], [png(4000, 2000), [1024, 512]]] as const) {
      canvases = [];
      await renderIcon({ kind: "picture", dataUrl: picture }, "default");
      expect([canvases[0]!.width, canvases[0]!.height]).toEqual(size);
    }
  });

  it("reports drawing and canvas failures as a picture error", async () => {
    for (const failure of ["context", "draw", "blob"] as const) {
      breakCanvas = failure;
      await expect(renderIcon({ kind: "picture", dataUrl: png(9, 9) }, "default"), failure).rejects.toMatchObject({
        name: "PictureError",
        code: "unreadable",
      });
    }
  });
});

describe("preparePicture", () => {
  const corner = (x: number, y: number) => Math.min(x, 1 - x) + Math.min(y, 1 - y);
  const disc = (color: [number, number, number]) => (x: number, y: number) =>
    [...color, Math.hypot(x - 0.5, y - 0.5) > 0.4 ? 0 : 255] as [number, number, number, number];
  const look = async (dataUrl: string) => {
    const { fit, tile } = await preparePicture(dataUrl);
    return { fit, tile };
  };
  const sizeOf = async (dataUrl: string) => {
    const { width, height } = readPicture((await preparePicture(dataUrl)).dataUrl);
    return [width, height];
  };

  it("keeps at most 824 px of the longest side and never enlarges", async () => {
    expect(await sizeOf(png(2000, 1500))).toEqual([824, 618]);
    expect(await sizeOf(png(1500, 2000))).toEqual([618, 824]);
    expect(await sizeOf(png(100, 50))).toEqual([100, 50]);
  });

  it("decodes the original once and hands back a new PNG", async () => {
    const original = png(2000, 2000);
    const { dataUrl } = await preparePicture(original);
    expect(decoded).toBe(1);
    expect(dataUrl).toMatch(/^data:image\/png;base64,/);
    expect(dataUrl).not.toBe(original);
  });

  it("goes by the shape a rotated photo has once it is upright", async () => {
    turned = true;
    expect(await sizeOf(png(900, 300))).toEqual([275, 824]);
    expect(await look(png(900, 300))).toEqual({ fit: "inset", tile: "white" });
  });

  it("gives a picture that is accepted again, however noisy it is", async () => {
    noisy = true;
    const { dataUrl } = await preparePicture(png(4096, 4096));
    expect(dataUrl.length).toBeGreaterThan(3_600_000);
    expect(readPicture(dataUrl)).toMatchObject({ width: 824, height: 824 });
  });

  it("gives a picture that is accepted again, however long it is", async () => {
    for (const [width, height] of [[2000, 100], [100, 2000], [4096, 205], [1999, 100], [20, 1]] as const) {
      const [across = 0, down = 0] = await sizeOf(png(width, height));
      expect(Math.max(across / down, down / across)).toBeLessThanOrEqual(20);
    }
  });

  it("fills the tile with a solid square, even one with rounded corners", async () => {
    expect(await look(png(64, 64))).toEqual({ fit: "fill", tile: "white" });
    pixel = (x, y) => [90, 90, 200, corner(x, y) < 0.08 ? 0 : 255];
    expect(await look(png(64, 64))).toEqual({ fit: "fill", tile: "white" });
  });

  describe("with a tile of its own", () => {
    const square = (x: number, y: number) => Math.max(Math.abs(x - 0.5), Math.abs(y - 0.5)) < 0.4;
    const size = (dataUrl: string | null) => readPicture(dataUrl!).width;

    it("keeps the whole picture beside the tile, and fills ours with the tile", async () => {
      pixel = (x, y) => [90, 90, 200, square(x, y) ? 255 : 0];
      for (const side of [1024, 4096]) {
        canvases = [];
        const picture = await preparePicture(png(side, side));
        expect(picture).toMatchObject({ fit: "fill", canFill: true });
        expect([size(picture.dataUrl), size(picture.ownTile)]).toEqual([824, 800]);
        expect(size(pictureFor(picture, "fill"))).toBe(800);
        expect(pictureFor(picture, "inset")).toBe(picture.dataUrl);
        const whole = canvases.find((canvas) => canvas.width === 824)!;
        expect(whole.draws[0]!.box).toEqual([0, 0, 1024, 1024, 0, 0, 824, 824]);
        const [x, y, width, height] = canvases.find((canvas) => canvas.width === 800)!.draws[0]!.box;
        for (const [at, length] of [[x!, width!], [y!, height!]] as const) {
          expect(Math.abs(at + length / 2 - 512)).toBeLessThan(3);
        }
      }
    });

    it("shows the whole picture first when something lies beyond the tile, and offers to fill", async () => {
      pixel = (x, y) => [90, 90, 200, square(x, y) || (x > 0.7 && y > 0.7) ? 255 : 0];
      const picture = await preparePicture(png(1024, 1024));
      expect(picture).toMatchObject({ fit: "inset", canFill: true });
      expect(size(picture.ownTile)).toBe(800);
    });

    it("has nothing to cut from any other picture", async () => {
      const picture = await preparePicture(png(1024, 1024));
      expect(picture.ownTile).toBeNull();
      expect(pictureFor(picture, "fill")).toBe(picture.dataUrl);
    });
  });

  it("insets a logo with a clear background and anything not square", async () => {
    pixel = disc([90, 90, 200]);
    expect(await look(png(64, 64))).toEqual({ fit: "inset", tile: "white" });
    pixel = () => [255, 255, 255, 255];
    expect(await look(png(64, 32))).toEqual({ fit: "inset", tile: "white" });
  });

  it("asks for a graphite tile behind a clear picture that is mostly very light", async () => {
    for (const color of [[255, 255, 255], [236, 240, 228], [255, 240, 150]] as [number, number, number][]) {
      pixel = disc(color);
      expect(await look(png(64, 64))).toEqual({ fit: "inset", tile: "graphite" });
    }
    for (const color of [[255, 178, 36], [120, 200, 120], [0, 0, 0]] as [number, number, number][]) {
      pixel = disc(color);
      expect((await look(png(64, 64))).tile).toBe("white");
    }
    pixel = (x, y) => (x < 0.3 ? [20, 20, 20, 255] : disc([255, 255, 255])(x, y));
    expect((await look(png(64, 64))).tile).toBe("white");
    pixel = () => [255, 255, 255, 0];
    expect(await look(png(64, 64))).toEqual({ fit: "inset", tile: "white" });
  });

  it("raises the same typed error for a broken picture or canvas, with what caused it", async () => {
    breakCanvas = "read";
    await expect(preparePicture(png(64, 64))).rejects.toMatchObject({
      code: "unreadable",
      cause: { name: "SecurityError" },
    });
    refuse = () => true;
    await expect(preparePicture(png(64, 64))).rejects.toMatchObject({
      code: "unreadable",
      cause: { name: "EncodingError" },
    });
  });

  it("offers to fill the tile only when nothing would be cut off or lost", async () => {
    const canFill = async (dataUrl: string) => (await preparePicture(dataUrl)).canFill;
    expect(await canFill(png(64, 64))).toBe(true);
    expect(await canFill(png(100, 50))).toBe(false);
    pixel = disc([200, 30, 30]);
    expect(await canFill(png(64, 64))).toBe(true);
    pixel = disc([255, 255, 255]);
    expect(await canFill(png(64, 64))).toBe(false);
  });

  it("refuses a picture that is too large before decoding it", async () => {
    await expect(preparePicture(png(10, 10, 7_000_000))).rejects.toMatchObject({ code: "too-large" });
    expect(decoded).toBe(0);
  });
});

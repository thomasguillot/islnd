import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { inspectPicture } from "./inspect";
import { PictureError } from "./picture-error";
import { png, toBytes } from "./pictures.fixture";
import { renderIcon } from "./render";

type Canvas = { width: number; height: number; draws: { source: string; box: number[] }[] };

let refuse: (source: string) => boolean;
let turned: boolean;
let canvases: Canvas[];
let pixel: (x: number, y: number) => [number, number, number, number];
let breakCanvas: "" | "context" | "draw" | "blob" | "read";

class FakeImage {
  src = "";
  naturalWidth = 0;
  naturalHeight = 0;
  async decode() {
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
      drawImage: (image: FakeImage, ...box: number[]) => {
        if (breakCanvas === "draw") throw new DOMException("no", "InvalidStateError");
        this.draws.push({ source: decodeURIComponent(image.src), box });
      },
      getImageData: (_x: number, _y: number, width: number, height: number) => {
        if (breakCanvas === "read") throw new DOMException("no", "SecurityError");
        const data = Array.from({ length: width * height }, (_, at) =>
          pixel((at % width) / width, Math.floor(at / width) / height),
        );
        return { data: Uint8ClampedArray.from(data.flat()) };
      },
    };
  }

  toDataURL() {
    return png(this.width, this.height);
  }

  toBlob(done: (blob: Blob | null) => void) {
    done(breakCanvas === "blob" ? null : new Blob([`${this.width}x${this.height}`]));
  }
}

beforeEach(() => {
  refuse = () => false;
  turned = false;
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
    const icon = renderIcon({ kind: "picture", dataUrl: png(10, 10, 4_000_000) }, "default");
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

describe("inspectPicture", () => {
  const corner = (x: number, y: number) => Math.min(x, 1 - x) + Math.min(y, 1 - y);
  const disc = (color: [number, number, number]) => (x: number, y: number) =>
    [...color, Math.hypot(x - 0.5, y - 0.5) > 0.4 ? 0 : 255] as [number, number, number, number];

  it("fills the tile with a solid square, even one with rounded corners", async () => {
    expect(await inspectPicture(png(64, 64))).toEqual({ fit: "fill", tile: "white" });
    pixel = (x, y) => [90, 90, 200, corner(x, y) < 0.08 ? 0 : 255];
    expect(await inspectPicture(png(64, 64))).toEqual({ fit: "fill", tile: "white" });
  });

  it("insets a logo with a clear background and anything not square", async () => {
    pixel = disc([90, 90, 200]);
    expect(await inspectPicture(png(64, 64))).toEqual({ fit: "inset", tile: "white" });
    pixel = () => [255, 255, 255, 255];
    expect(await inspectPicture(png(64, 32))).toEqual({ fit: "inset", tile: "white" });
  });

  it("asks for a graphite tile behind a clear picture that is mostly very light", async () => {
    for (const color of [[255, 255, 255], [236, 240, 228], [255, 240, 150]] as [number, number, number][]) {
      pixel = disc(color);
      expect(await inspectPicture(png(64, 64))).toEqual({ fit: "inset", tile: "graphite" });
    }
    for (const color of [[255, 178, 36], [120, 200, 120], [0, 0, 0]] as [number, number, number][]) {
      pixel = disc(color);
      expect((await inspectPicture(png(64, 64))).tile).toBe("white");
    }
    pixel = (x, y) => (x < 0.3 ? [20, 20, 20, 255] : disc([255, 255, 255])(x, y));
    expect((await inspectPicture(png(64, 64))).tile).toBe("white");
    pixel = () => [255, 255, 255, 0];
    expect(await inspectPicture(png(64, 64))).toEqual({ fit: "inset", tile: "white" });
  });

  it("raises the same typed error for a broken picture or canvas", async () => {
    breakCanvas = "read";
    await expect(inspectPicture(png(64, 64))).rejects.toMatchObject({ code: "unreadable" });
    refuse = () => true;
    await expect(inspectPicture(png(64, 64))).rejects.toMatchObject({ code: "unreadable" });
  });
});

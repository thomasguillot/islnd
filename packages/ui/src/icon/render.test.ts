import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PictureError } from "./picture";
import { png } from "./pictures.fixture";
import { fitPicture, renderIcon } from "./render";

let refuse: (source: string) => boolean;
let drawn: string[];
let opacity: (x: number, y: number) => number;

class FakeImage {
  src = "";
  async decode() {
    if (refuse(this.src)) throw new DOMException("broken", "EncodingError");
  }
}

beforeEach(() => {
  refuse = () => false;
  drawn = [];
  opacity = () => 255;
  vi.stubGlobal("Image", FakeImage);
  vi.stubGlobal("document", {
    createElement: () => ({
      width: 0,
      height: 0,
      getContext: () => ({ drawImage: (image: FakeImage) => drawn.push(decodeURIComponent(image.src)),
        getImageData: (_x: number, _y: number, width: number, height: number) => ({
          data: Uint8ClampedArray.from({ length: width * height * 4 }, (_, at) =>
            opacity(((at >> 2) % width) / width, Math.floor((at >> 2) / width) / height),
          ),
        }),
      }),
      toBlob(done: (blob: Blob) => void) {
        done(new Blob([`${this.width}x${this.height}`]));
      },
    }),
  });
});
afterEach(() => vi.unstubAllGlobals());

describe("renderIcon", () => {
  it("gives a PNG for every size of the set", async () => {
    const icons = await renderIcon({ kind: "letter", letter: "A", color: "red" }, "classic");
    expect(icons.map((icon) => icon.pixels)).toEqual([16, 32, 64, 128, 256, 512, 1024]);
    expect(new TextDecoder().decode(icons[2]!.png)).toBe("64x64");
    expect(await renderIcon({ kind: "letter", letter: "A", color: "red" }, "default")).toHaveLength(6);
    expect(drawn[0]).toMatch(/^data:image\/svg\+xml[^]*width="16"/);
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
    expect(drawn).toEqual([]);
  });
});

describe("fitPicture", () => {
  const corner = (x: number, y: number) => Math.min(x, 1 - x) + Math.min(y, 1 - y);

  it("fills the tile with a solid square, even one with rounded corners", async () => {
    expect(await fitPicture(png(64, 64))).toBe("fill");
    opacity = (x, y) => (corner(x, y) < 0.08 ? 0 : 255);
    expect(await fitPicture(png(64, 64))).toBe("fill");
  });

  it("insets a logo with a clear background and anything not square", async () => {
    opacity = (x, y) => (Math.hypot(x - 0.5, y - 0.5) > 0.4 ? 0 : 255);
    expect(await fitPicture(png(64, 64))).toBe("inset");
    opacity = () => 255;
    expect(await fitPicture(png(64, 32))).toBe("inset");
  });

  it("raises the same typed error for a broken picture", async () => {
    refuse = () => true;
    await expect(fitPicture(png(64, 64))).rejects.toMatchObject({ code: "unreadable" });
  });
});

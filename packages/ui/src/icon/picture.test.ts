import { describe, expect, it } from "vitest";
import { readPicture } from "./picture";
import { PictureError } from "./picture-error";
import { bytesUrl, jpeg, png, svgUrl, toBytes, webp } from "./pictures.fixture";

const failure = (dataUrl: string) => {
  try {
    readPicture(dataUrl);
  } catch (error) {
    return error instanceof PictureError ? error.code : error;
  }
  return undefined;
};

describe("readPicture", () => {
  it("reads the size of each kind", () => {
    expect(readPicture(png(120, 80))).toMatchObject({ width: 120, height: 80 });
    expect(readPicture(jpeg(300, 200))).toMatchObject({ width: 300, height: 200 });
    for (const kind of ["VP8 ", "VP8L", "VP8X"] as const) {
      expect(readPicture(webp(kind, 640, 480))).toMatchObject({ width: 640, height: 480 });
    }
  });

  it("reads the shape of an SVG from its viewBox or size", () => {
    expect(readPicture(svgUrl('<svg viewBox="0 0 30 10"/>'))).toMatchObject({ width: 30, height: 10 });
    expect(readPicture(svgUrl("<svg width='48px' height='24' viewBox='0,0,5,5'/>"))).toMatchObject({ width: 48, height: 24 });
    expect(readPicture(svgUrl('<!-- <svg viewBox="0 0 9 1"> --><svg width="100%" height="100%" viewBox="0 0 2 1"/>'))).toMatchObject({ width: 2, height: 1 });
  });

  it("goes by the bytes, not by the label", () => {
    const mislabeled = png(10, 10).replace("image/png", "image/jpeg");
    expect(readPicture(mislabeled).dataUrl).toMatch(/^data:image\/png;base64,/);
  });

  it("accepts percent-encoded SVGs and returns plain base64", () => {
    const { dataUrl } = readPicture(`data:image/svg+xml;charset=utf-8,${encodeURIComponent('<svg viewBox="0 0 1 1"><text>é"\'</text></svg>')}`);
    expect(dataUrl).toMatch(/^data:image\/svg\+xml;base64,[A-Za-z0-9+/]+=*$/);
  });

  it("refuses what isn't a picture", () => {
    expect(failure("https://example.com/a.png")).toBe("unsupported");
    expect(failure("data:text/html;base64,PHN2Zz4=")).toBe("unsupported");
    expect(failure("data:image/gif;base64,R0lGODlhAQABAAAAACw=")).toBe("unsupported");
    expect(failure('data:image/png;base64,AAAA"/><script>')).toBe("unreadable");
    expect(failure("data:image/png;base64,AAAAAAAA")).toBe("unreadable");
    expect(failure("data:image/svg+xml,%E0%A4%A")).toBe("unreadable");
    expect(failure(svgUrl("<p>no</p>"))).toBe("unreadable");
    expect(failure(png(0, 10))).toBe("unreadable");
  });

  it("refuses pictures that were cut off", () => {
    const cut = (dataUrl: string, bytes: number) => {
      const [label, body] = dataUrl.split(",") as [string, string];
      return `${label},${Buffer.from(body, "base64").subarray(0, -bytes).toString("base64")}`;
    };
    expect(failure(cut(png(10, 10), 9))).toBe("unreadable");
    expect(failure(cut(webp("VP8X", 10, 10), 5))).toBe("unreadable");
  });

  it("refuses pictures over 3 MB or with too many pixels", () => {
    expect(failure(png(10, 10, 3 * 1024 * 1024 + 1))).toBe("too-large");
    expect(failure(png(10, 10, 3 * 1024 * 1024))).toBeUndefined();
    expect(failure(png(4097, 10))).toBe("too-large");
    expect(failure(png(4096, 4096))).toBeUndefined();
  });

  it("refuses extreme proportions and impossible boxes", () => {
    expect(failure(png(2000, 100))).toBeUndefined();
    expect(failure(png(2001, 100))).toBe("unsupported");
    expect(failure(svgUrl('<svg viewBox="0 0 1 21"/>'))).toBe("unsupported");
    for (const box of ["0 0 0 5", "0 0 -4 5", "0 0 5", "0 0 a b", "0 0 1e999 5", "NaN 0 5 5", ""]) {
      expect(failure(svgUrl(`<svg width="5" height="5" viewBox="${box}"/>`)), box).toBe("unreadable");
    }
  });

  it("answers hostile files at once, with a typed error", () => {
    const full = (piece: string, bytes: number) => piece.repeat(Math.floor(bytes / piece.length));
    for (const piece of ["<!--", "<svg ", "<", "<svg a='", "<!DOCTYPE [", "<?", "<![CDATA[", "<a>", "</a>", '<a b="', "&"]) {
      for (const bytes of [3 * 1024 * 1024, 1024 * 1024 - 100]) {
        const dataUrl = svgUrl(full(piece, bytes));
        const times = Array.from({ length: 3 }, () => {
          const start = performance.now();
          expect(["unreadable", "too-large"]).toContain(failure(dataUrl));
          return performance.now() - start;
        });
        expect(Math.min(...times), piece).toBeLessThan(100);
      }
    }
  });

  it("only ever raises its own error, whatever the bytes", () => {
    let seed = 7;
    const random = (below: number) => {
      seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
      return Math.floor((seed / 2 ** 32) * below);
    };
    const signature = Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 0, 73, 69, 78, 68, 0, 0, 0, 0);
    const samples: [string, Uint8Array][] = [
      ["png", signature],
      ["png", toBytes(png(9, 9))],
      ["jpeg", toBytes(jpeg(9, 9))],
      ["webp", toBytes(webp("VP8 ", 9, 9))],
      ["webp", toBytes(webp("VP8L", 9, 9))],
      ["webp", toBytes(webp("VP8X", 9, 9))],
      ["svg+xml", toBytes(svgUrl('<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "b">]><svg viewBox="0 0 9 9"><g id="a"/><use href="#a"/></svg>'))],
    ];
    const attempt = (type: string, bytes: Uint8Array) => {
      const outcome = failure(bytesUrl(type, bytes));
      expect([undefined, "unsupported", "unreadable", "too-large"], bytes.join()).toContain(outcome);
    };
    expect(failure(bytesUrl("png", signature))).toBe("unreadable");
    for (const [type, bytes] of samples) {
      for (let length = 0; length <= bytes.length; length += 1) attempt(type, bytes.slice(0, length));
      for (let round = 0; round < 1500; round += 1) {
        const changed = bytes.slice();
        for (let edit = 0; edit <= random(4); edit += 1) changed[random(changed.length)] = random(256);
        attempt(type, changed.slice(0, random(2) ? changed.length : random(changed.length)));
        const noise = Uint8Array.from({ length: random(80) }, () => random(256));
        attempt(type, Uint8Array.of(...bytes.slice(0, 12), ...noise));
      }
    }
  });
});

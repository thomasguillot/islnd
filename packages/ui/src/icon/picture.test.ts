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

  it("goes by the bytes, not by the label", () => {
    const mislabeled = png(10, 10).replace("image/png", "image/jpeg");
    expect(readPicture(mislabeled).dataUrl).toMatch(/^data:image\/png;base64,/);
  });

  it("refuses SVG, however it is labeled or encoded", () => {
    const markup = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"/>';
    expect(failure(svgUrl(markup))).toBe("unsupported");
    expect(failure(`data:image/svg+xml,${encodeURIComponent(markup)}`)).toBe("unsupported");
    expect(failure(svgUrl(markup).replace("svg+xml", "png"))).toBe("unsupported");
  });

  it("refuses what isn't a picture", () => {
    expect(failure("https://example.com/a.png")).toBe("unsupported");
    expect(failure("data:text/html;base64,PHN2Zz4=")).toBe("unsupported");
    expect(failure("data:image/gif;base64,R0lGODlhAQABAAAAACw=")).toBe("unsupported");
    expect(failure('data:image/png;base64,AAAA"/><script>')).toBe("unreadable");
    expect(failure("data:image/png;base64,AAAAAAAA")).toBe("unsupported");
    expect(failure("data:image/png;base64,AAAAA")).toBe("unreadable");
    expect(failure("data:image/png,AAAA")).toBe("unsupported");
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

  it("refuses pictures over 6 MB or with too many pixels", () => {
    expect(failure(png(10, 10, 6 * 1024 * 1024 + 1))).toBe("too-large");
    expect(failure(png(10, 10, 6 * 1024 * 1024))).toBeUndefined();
    expect(failure(png(4097, 10))).toBe("too-large");
    expect(failure(png(4096, 4096))).toBeUndefined();
  });

  it("refuses extreme proportions", () => {
    expect(failure(png(2000, 100))).toBeUndefined();
    expect(failure(png(2001, 100))).toBe("unsupported");
    expect(failure(png(100, 2001))).toBe("unsupported");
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

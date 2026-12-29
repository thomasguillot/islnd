import { describe, expect, it } from "vitest";
import { PictureError, readPicture } from "./picture";
import { jpeg, png, svgUrl, webp } from "./pictures.fixture";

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
    expect(readPicture(svgUrl("<svg/>"))).toMatchObject({ width: 1, height: 1 });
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
    expect(failure(png(40000, 40000))).toBe("too-large");
  });
});

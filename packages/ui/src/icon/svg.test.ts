import { describe, expect, it } from "vitest";
import { PictureError } from "./picture-error";
import { inspectSvg } from "./svg";

const failure = (markup: string) => {
  try {
    inspectSvg(markup);
  } catch (error) {
    return error instanceof PictureError ? error.code : error;
  }
  return undefined;
};
const svg = (body: string) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9">${body}</svg>`;

describe("inspectSvg", () => {
  it("accepts what drawing apps write", () => {
    const illustrator = `<?xml version="1.0" encoding="utf-8"?>
      <!-- Generator: "Adobe" > Illustrator -->
      <!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
        <!ENTITY ns_svg "http://www.w3.org/2000/svg">
      ]>
      <svg xmlns="&ns_svg;" width="30px" height='20px' viewBox="0 0 30 20">
        <style><![CDATA[ a > b { fill: red } </svg> ]]></style>
        <title>a > b</title><path d="M0 0" data-x="1 > 0"/>
        <defs><path id="p" d="M0 0"/></defs><use xlink:href="#p"/><use href="#p"/>
      </svg>`;
    expect(inspectSvg(illustrator)).toEqual({ width: 30, height: 20 });
    expect(inspectSvg('<s:svg xmlns:s="x" viewBox="0 0 3 2"></s:svg>')).toEqual({ width: 3, height: 2 });
  });

  it("refuses broken markup", () => {
    const box = 'viewBox="0 0 1 1"';
    for (const markup of ["", "text", "<p/>", `<svg ${box}>`, `<svg ${box}></p></svg>`, `<svg ${box} a></svg>`, `<svg ${box}/><svg ${box}/>`, `<svg ${box}><!-- </svg>`, '<?xml version="1.0" encoding="utf-16"?><svg/>']) {
      expect(failure(markup), markup).toBe("unreadable");
    }
  });

  it("refuses more than 20,000 elements, repeats included", () => {
    expect(failure(svg("<a/>".repeat(19_999)))).toBeUndefined();
    expect(failure(svg("<a/>".repeat(20_000)))).toBe("too-large");
    const group = `<g id="g">${"<a/>".repeat(999)}</g>`;
    expect(failure(svg(group + '<use href="#g"/>'.repeat(18)))).toBeUndefined();
    expect(failure(svg(group + '<use href="#g"/>'.repeat(19)))).toBe("too-large");
  });

  it("refuses a use that leads to another use", () => {
    const shape = '<path id="a"/>';
    for (const body of [
      `${shape}<g id="b"><use href="#a"/></g><use href="#b"/>`,
      `<use xlink:href="#b"/><g id="b"><g><use href="#a"/></g></g>${shape}`,
      `${shape}<use id="b" href="#a"/><use href=" #b "/>`,
      '<g id="b"><use href="#b"/></g>',
      `${shape}<path id="b"/><g id="b"><use href="#a"/></g><use href="#b"/>`,
      `${shape}<g id="b"><use href="#a"/></g><s:use href="#b"/>`,
    ]) {
      expect(failure(svg(body)), body).toBe("unsupported");
    }
    expect(failure(svg(`${shape}<mask id="m"><use href="#a"/></mask><use href="#a" mask="url(#m)"/>`))).toBeUndefined();
  });

  it("refuses markers, which repeat at every point of a path", () => {
    expect(failure(svg('<marker id="m"><path d="M0 0"/></marker>'))).toBe("unsupported");
  });

  it("refuses a drawing that gives no size at all", () => {
    expect(failure('<svg width="100%" height="100%"><path d="M0 0"/></svg>')).toBe("unsupported");
  });

  it("refuses ways to hide elements or references from the count", () => {
    for (const markup of [
      '<!DOCTYPE svg [<!ENTITY a "<g/>">]><svg viewBox="0 0 1 1">&a;</svg>',
      '<!DOCTYPE svg [<!ENTITY a "aa"><!ENTITY b "&a;&a;">]><svg>&b;</svg>',
      '<!DOCTYPE svg [<!ENTITY % a "b">]><svg/>',
      svg('<g id="b"/><use href="&#35;b"/>'),
      svg('<g id="b"/><use href="#%62"/>'),
      svg('<g id="&#98;"/>'),
      svg('<image href="data:image/svg+xml;base64,PHN2Zy8+"/>'),
      svg('<image href="&#100;ata:image/svg+xml,x"/>'),
      svg("<style>a{background:url(DATA:image/SVG+xml,x)}</style>"),
    ]) {
      expect(failure(markup), markup).toBe("unsupported");
    }
  });
});

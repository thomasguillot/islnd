import { describe, expect, it } from "vitest";
import { PictureError } from "./picture-error";
import { jpeg, png } from "./pictures.fixture";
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

  const failures = (bodies: string[], code: string | undefined) => {
    for (const body of bodies) expect(failure(svg(body)), body.slice(0, 200)).toBe(code);
  };
  const region = 'filterUnits="userSpaceOnUse" x="0" y="0" width="9" height="9"';

  it("allows the filters drawing apps export", () => {
    const figma = `<g filter="url(#f)"><path d="M0 0h9v9z"/></g><defs><filter id="f" ${region} color-interpolation-filters="sRGB">
      <feFlood flood-opacity="0" result="a"/><feColorMatrix in="SourceAlpha" values="0 0 0 0 0" result="b"/>
      <feOffset dy="1"/><feGaussianBlur stdDeviation="0.5"/><feComposite in2="b" operator="out"/>
      <feBlend in2="a"/><feBlend in="SourceGraphic"/></filter></defs>`;
    const drawn = `<filter id="f"><feGaussianBlur stdDeviation="1 2"/><feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge></filter>
      <path style="fill:red;filter:url(&quot;#f&quot;)"/>`;
    const others = `<filter id="f" ${region}><feDropShadow stdDeviation="1"/><feComponentTransfer><feFuncA type="linear"/></feComponentTransfer></filter>
      <path filter="url('#f')"/><path filter="none"/><path style="filter:none"/>`;
    failures([figma, drawn, others], undefined);
  });

  it("refuses every other filter", () => {
    const kinds = ["Turbulence", "DiffuseLighting", "SpecularLighting", "PointLight", "DisplacementMap", "Morphology", "ConvolveMatrix", "Image", "Tile", "Unknown"];
    failures(kinds.map((kind) => `<filter id="f"><fe${kind}/></filter>`), "unsupported");
    failures(['<filter id="f"><s:feTile/></filter>', '<filter id="f" href="#g"/>'], "unsupported");
    failures(['<path style="filter:blur(1px)"/>', '<path style="-webkit-backdrop-filter:blur(1px)"/>', '<path filter="drop-shadow(0 0 1px red)"/>'], "unsupported");
  });

  it("allows 20 filter steps and 20 filtered elements, repeats included", () => {
    const steps = (count: number) => `<filter id="f" ${region}>${"<feOffset/>".repeat(count)}</filter>`;
    const attribute = '<path filter="url(#f)"/>';
    const style = '<path style="FILTER : url(#f)"/>';
    failures([steps(20), steps(1) + attribute.repeat(20), steps(1) + (attribute + style).repeat(10)], undefined);
    failures([steps(21), steps(1) + attribute.repeat(21), steps(1) + (attribute + style).repeat(10) + style], "too-large");
    const repeated = (count: number) => `${steps(1)}<g id="a">${attribute}</g>${'<use href="#a"/>'.repeat(count)}`;
    failures([repeated(19)], undefined);
    failures([repeated(20)], "too-large");
  });

  it("refuses filters set through a style sheet", () => {
    failures(
      [
        "<style>.a{filter:url(#f)}</style>",
        "<style>.a{fill:red;-webkit-Filter : none}</style>",
        "<style><![CDATA[.a{fil/* */ter:none}]]></style>",
        "<style>.a{&#102;ilter:none}</style>",
        "<style>.a{\\66 ilter:none}</style>",
        "<style>@import url(x.css);</style>",
      ],
      "unsupported",
    );
    failures(["<style>.filter{fill:red}</style>"], undefined);
    expect(failure(`<?xml-stylesheet href="a.css"?>${svg("")}`)).toBe("unsupported");
  });

  it("refuses a blur wider than a quarter of the drawing", () => {
    const blur = (radius: string, units = "") => `<filter id="f" ${units}><feGaussianBlur stdDeviation="${radius}"/></filter>`;
    failures([blur("2.25"), blur("0.25", 'primitiveUnits="objectBoundingBox"'), "<filter id='f'><feDropShadow/></filter>"], undefined);
    failures([blur("2.26"), blur("1 3"), blur("1e9"), blur("x"), blur("&#57;"), blur("0.26", 'primitiveUnits="objectBoundingBox"')], "unsupported");
    failures([`<filter id="f"><feDropShadow stdDeviation="3"/></filter>`], "unsupported");
    failures([`${blur("1")}<g transform="scale(3)"><path filter="url(#f)"/></g>`], "unsupported");
  });

  it("charges a filter by the area it covers", () => {
    const shadow = (units: string) => `<filter id="f" ${units}><feDropShadow stdDeviation="0.5"/></filter>`;
    const drawn = '<path filter="url(#f)"/>';
    failures([shadow(region) + drawn.repeat(10), shadow("") + drawn], undefined);
    failures(
      [
        shadow("") + drawn.repeat(2),
        shadow(region.replace('width="9"', 'width="900"').replace('height="9"', 'height="900"')) + drawn.repeat(2),
        `${shadow(region)}<g transform="scale(2) matrix(2 0 0 2 0 0)">${drawn.repeat(4)}</g>`,
        `${shadow(region)}<g style="transform:scale(9)">${drawn.repeat(4)}</g>`,
        `${shadow(region)}<svg viewBox="0 0 1 1">${drawn.repeat(4)}</svg>`,
      ],
      "too-large",
    );
  });

  it("measures the shape a filter sits on when the filter follows it", () => {
    const filter = '<filter id="f"><feDropShadow stdDeviation="0.5"/><feDropShadow stdDeviation="0.5"/></filter>';
    const on = 'filter="url(#f)"';
    const shapes = [
      `<rect x="1" y="1" width="6" height="6" ${on}/>`,
      `<circle cx="4" cy="4" r="3" ${on}/>`,
      `<ellipse cx="4" cy="4" rx="3" ry="2" ${on}/>`,
      `<path d="M1 1h6v6z" ${on}/>`,
      `<g ${on}><path d="M1 1h6v6z"/><rect width="2" height="2"/></g>`,
    ];
    failures(shapes.map((shape) => filter + shape), undefined);
    failures(
      [
        `<rect width="90" height="90" ${on}/>`,
        `<rect width="6em" height="6" ${on}/>`,
        `<path d="M0 0h90v90z" ${on}/>`,
        `<text ${on}>a</text>`,
        `<rect width="6" height="6" style="WIDTH:900px" ${on}/>`,
        `<style>rect { width : 900px }</style><rect width="6" height="6" ${on}/>`,
        `<g ${on}><rect width="1" height="1"/><rect x="90" y="90" width="1" height="1"/></g>`,
        `<g ${on}><g transform="translate(90 90)"><rect width="1" height="1"/></g><rect width="1" height="1"/></g>`,
        `<g transform="scale(4)"><rect width="6" height="6" ${on}/></g>`,
        `<g ${on}><rect width="1" height="1"/><use href="#z"/></g>`,
        `<rect width="6" height="6" ${on}/><animateMotion path="M0 0h99"/>`,
      ].map((shape) => filter + shape),
      "too-large",
    );
  });

  it.each([
    ["mask", (id: number) => `<path mask="url(#m${id})"/>`],
    ["clipPath", (id: number) => `<path clip-path="url(#m${id})"/>`],
    ["pattern", (id: number) => `<path style="stroke:url( '#m${id}' )"/>`],
  ])("allows 50 of %s, none using another", (kind, user) => {
    const units = 'maskUnits="userSpaceOnUse" x="0" y="0" width="9" height="9"';
    const define = (id: number, body = "<path/>", attributes = "") => `<${kind} id="m${id}" ${units} ${attributes}>${body}</${kind}>`;
    const many = (count: number) => Array.from({ length: count }, (_, id) => define(id)).join("");
    failures([many(50), define(1) + user(1).repeat(50)], undefined);
    failures([many(51), define(1) + user(1).repeat(51)], "too-large");
    failures(
      [
        define(1) + define(2, user(1)),
        define(1) + define(2, "<path/>", user(1).slice(6, -2)),
        `${define(1)}<g id="a">${user(1)}</g>${define(2, '<use href="#a"/>')}`,
        `<clipPath id="c"/>${define(2, '<path clip-path="url(#c)"/>')}`,
        `<style>.a, .b { fill: red; clip-path: url("#c") }</style><clipPath id="c"/>${define(2, '<path class="x b"/>')}`,
        `<style>path{clip-path:url(#c)}</style><clipPath id="c"/>`,
        `<style>.a{x:"}.b{";clip-path:url(#c)}</style><clipPath id="c"/>${define(2, '<path class="a"/>')}`,
        `<style>.a{--x:url(#c)}</style><clipPath id="c"/>`,
        `<pattern id="p"/><g fill="url(#p)">${define(2)}</g>`,
        `<pattern id="p" href="#q"/>`,
        `<path id="d"/><path id="d"/><use href="#d"/>`,
        define(1, `<path mask="url(#m1)"/>`),
      ],
      "unsupported",
    );
    failures([`<style>.a{fill:none}.b{clip-path:url(#c)}</style><clipPath id="c"><path class="a"/></clipPath><path class="b"/>`], undefined);
  });

  it("charges the content of a mask each time it is used", () => {
    const mask = `<mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="9" height="9">${"<a/>".repeat(1000)}</mask>`;
    failures([mask + '<path mask="url(#m)"/>'.repeat(10)], undefined);
    failures([mask + '<path mask="url(#m)"/>'.repeat(20)], "too-large");
  });

  it("follows what children inherit", () => {
    const pattern = '<pattern id="p"><path/></pattern>';
    failures([`${pattern}<g fill="url(#p)">${"<path/>".repeat(50)}</g>`, `<g stroke-dasharray="1"><path/><path/></g>`], undefined);
    failures(
      [
        `${pattern}<g fill="url(#p)">${"<path/>".repeat(51)}</g>`,
        `${pattern}<g id="a">${"<path/>".repeat(51)}</g><use fill="url(#p)" href="#a"/>`,
        `<g stroke-dasharray="1">${"<path/>".repeat(4)}</g>`,
      ],
      "too-large",
    );
  });

  it("charges long outlines, dashes, text and embedded pictures", () => {
    failures([`<path d="M0 0${"L1 1".repeat(5000)}"/>`, `<path d="M0 0${"L1 1".repeat(200)}"/>`.repeat(200), '<path stroke-dasharray="none"/>'.repeat(100), '<path stroke-dasharray="1 2"/>'], undefined);
    failures([`<path d="M0 0${"L1 1".repeat(15000)}"/>`, `<polygon points="${"1 1 ".repeat(15000)}"/>`, '<path stroke-dasharray="1 2"/>'.repeat(5), `<text>${"a".repeat(20_000)}</text>`], "too-large");
    failures([`<metadata>${"a".repeat(200_000)}</metadata>`], undefined);
    const image = (dataUrl: string) => `<image href="${dataUrl.replace(/(.{70})/g, "$1\n")}"/>`;
    failures([image(png(64, 64)), image(jpeg(64, 64)), '<image href="https://example.com/a.png"/>'], undefined);
    failures([image(png(4097, 10)), image(png(4000, 4000)).repeat(20)], "too-large");
    failures([image("data:image/png;base64,AAAA")], "unreadable");
    failures([image("data:image/gif;base64,R0lGODlh")], "unsupported");
  });

  it("refuses what can't be weighed", () => {
    failures(
      [
        '<foreignObject><div xmlns="http://www.w3.org/1999/xhtml"/></foreignObject>',
        '<foreignObject><div xmlns="http://www.w3.org/1999/&#120;html"/></foreignObject>',
        '<set attributeName="filter" to="url(#f)"/>',
        '<animate attributeName="href" values="#a"/>',
        '<path style="clip-path:path(\'M0 0\')"/>',
        "<style>.a{text-shadow:0 0 1px red}</style>",
        '<font><glyph d="M0 0"/></font>',
      ],
      "unsupported",
    );
    failures(['<animate attributeName="opacity" values="0;1"/>', '<animateTransform attributeName="transform" type="rotate"/>'], undefined);
    expect(failure('<!DOCTYPE svg [<!ATTLIST g filter CDATA "url(#f)">]><svg viewBox="0 0 1 1"/>')).toBe("unsupported");
  });

  it("reads no character twice, however hostile the file", () => {
    for (const piece of ["<!--", "<svg ", "<", "<svg a='", "<!DOCTYPE [", "<?", "<![CDATA[", "<a>", "</a>", '<a b="', "&", "url(", "{", "/*", '"', "<style>", "a ", "a(", "url( ", "[)", "'"]) {
      for (const around of [(text: string) => text, svg, (text: string) => svg(`<style>${text}</style>`), (text: string) => svg(`<path transform="${text}" style="${text}"/>`)]) {
        const markup = around(piece.repeat(20_000));
        const tally = { characters: 0, elements: 0, measured: 0 };
        try {
          inspectSvg(markup, tally);
        } catch (error) {
          expect(error).toBeInstanceOf(PictureError);
        }
        expect(tally.characters, piece).toBeLessThanOrEqual(markup.length * 2);
        expect(tally.elements, piece).toBeLessThanOrEqual(20_001);
      }
    }
    const tally = { characters: 0, elements: 0, measured: 0 };
    const markup = svg("<a/>".repeat(1000));
    inspectSvg(markup, tally);
    expect(tally.elements).toBe(1001);
    expect(tally.characters).toBeGreaterThan(markup.length * 0.9);
  });

  it("stays quick when references, classes and spaces pile up", () => {
    const rules = `<style>${".a{mask:url(#m)}".repeat(21)}</style>`;
    const long = "1 ".repeat(200_000);
    failures([`<filter id="f"><feGaussianBlur stdDeviation="${long}"/></filter>`], "unsupported");
    failures([`<path style="${"a:b;".repeat(200_000)}"/>`], undefined);
    failures([rules, `<path mask="url(${" ".repeat(100_000)}"/>`, '<path filter="url( # f )"/>'], "unsupported");
  });

  it("measures each shape once, however many layers hold it", () => {
    const layers = 40;
    const path = `<path d="M0 0${"L1 1".repeat(5000)}"/>`;
    const nested = `<mask id="m"/>${'<g mask="url(#m)">'.repeat(layers)}${path}${"</g>".repeat(layers)}`;
    const tally = { characters: 0, elements: 0, measured: 0 };
    inspectSvg(svg(nested), tally);
    expect(tally.measured).toBe(1);
    const many = { characters: 0, elements: 0, measured: 0 };
    expect(() => inspectSvg(svg(`<mask id="m"/>${`<g mask="url(#m)">${path}`.repeat(51)}${"</g>".repeat(51)}`), many)).toThrow(PictureError);
    expect(many.measured).toBe(0);
  });

  it("isn't fooled by text that only looks like a comment, a rule or an attribute", () => {
    const clip = '<clipPath id="c"/><clipPath id="d"><path class="a"/></clipPath>';
    failures(
      [
        `<style>.a{x:"/*";clip-path:url(#c);y:"*/"}</style>${clip}`,
        `<style>.a{x:url(/*);clip-path:url(#c);y:url(*/)}</style>${clip}`,
        `<style>.a{x:url(}.z{);clip-path:url(#c)}</style>${clip}`,
        `<style>.a{x:f(}.z{);clip-path:url(#c)}</style>${clip}`,
        `<style>.a[x="}.z{"]{clip-path:url(#c)}</style>${clip}`,
        `<style>.a{x:)(}.z{);clip-path:url(#c)}</style>${clip}`,
        `<style>.a{x:[)}.z{];clip-path:url(#c)}</style>${clip}`,
        `<path style="mask:url(#a),url(#b)"/>`,
        `<path style="fill:url(#a) url(#b)"/>`,
        '<path xml:id="a"/>',
      ],
      "unsupported",
    );
    failures([`<style>@font-face{src:url(data:font/woff;base64,AA==)}.b{fill:url(#c) none}/* { */.a{fill:red}</style>`], undefined);
    failures([`<filter id="f"/><g x:transform="scale(1)" transform="scale(9)"><path filter="url(#f)"/><path filter="url(#f)"/><path filter="url(#f)"/><path filter="url(#f)"/></g>`], "too-large");
    failures(['<path d="M0 0" d="M1 1"/>'], "unreadable");
    expect(failure('<svg width="9" height="9" viewBox="0 0 0xfff 0xfff"/>')).toBe("unreadable");
  });

  it("charges a pattern for every shape a use brings in", () => {
    const pattern = `<pattern id="p">${"<path/>".repeat(1000)}</pattern><g id="a">${"<path/>".repeat(25)}</g>`;
    failures([`${pattern}<use href="#a"/>`], undefined);
    failures([`${pattern}<use href="#a" fill="url(#p)"/>`], "too-large");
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

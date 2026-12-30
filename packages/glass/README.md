# @islnd/glass

The glass that islnd's windows and pages are made of: the components of
[Liquid Glass UI](https://github.com/bilalgursen/liquid-glass) by Bilal Abdullah
Gürşen (MIT), with a thin layer of islnd's own size, tint and type on top.

- `kit/` holds files copied from the kit at commit `64e8148`, and only those that
  islnd uses. Their names and places are the kit's own.
- `src/` is what the rest of islnd imports. `src/kit.d.ts` says what it takes from
  the kit, so that islnd's stricter type checks end there.
- `glass.css` is the one stylesheet to import. It takes its colors from
  `@islnd/ui/tokens.css` and brings along `kit.css`, which Tailwind builds from the
  classes in `kit/`, and `kit-runtime.css` and `kit-popup.css`, the rules that the
  kit would otherwise add to the page while it runs.

The website takes less of it, to stay light: `@islnd/glass/page` has the few parts that
its page uses, and `page.css` their styles. Both are light only and need no
`followMac()`. A server writes the parts into the page first, without their style
attributes, which `page.css` stands in for.

`followMac()` has to run before the page is drawn. WebKit doesn't tell a page about
"Reduce transparency", so whoever knows passes it to `setReduceTransparency()`.

A page with a content security policy needs `<meta property="csp-nonce" />` in its
head. `@ui-sdk` then adds its few rules as constructed style sheets, which no policy
blocks.

## Changed in the copied files

`kit.patch` holds every change, and a test applies it to the author's files, which it
knows by the sums in `kit.sha256`.

- `glass-layer.tsx`: `GlassStyles` renders nothing, as the policy refuses `<style>`
  elements. With `backdrop`, glass on a sheet also sees the sheet itself, which is
  marked `data-glass-skip` for all other glass. Its rim mirrors nothing there, as the
  neighbors looked like dirt on it.
- `engine.ts`: color from beside a sheet reaches its rim only as far as the sheet lets
  color through.
- `engine.ts`: a button doesn't melt into one that scrolls in something else. That one may
  be scrolled out of sight, and left a hole in the button above it.
- `glass-lens.tsx`: the lens also shows the pictures of the options it passes, not only
  their words and inline icons. Its rim bends half as far, or those pictures would show a
  second time along it.
- `glass-popup.tsx`: no `<style>` element either. `CSS` and `CARD` are exported.
- `glass-button.tsx`, `glass-input.tsx`: `backdrop` is passed on to the glass, and
  the button's `optics` too.
- `controls/Switch.tsx`: `control` takes attributes for the switch itself, such as
  its `id` and what describes it.

## To update

Copy the files again and write their sums to `kit.sha256`. Then, in this folder:

```sh
patch --directory kit --strip=1 --input ../kit.patch
pnpm build:css
pnpm test --update
pnpm typecheck
```

The type check compares `src/kit.d.ts` with what the kit really exports.
When the patch had to change, write it anew with `diff -ru`.

`@ui-sdk/core` and `@ui-sdk/react` are betas. Keep both at the exact version that the
kit names.

# islnd website

The site at https://islnd.space.fast/, a front page and a help page, built with Astro as static files.

```sh
pnpm install
pnpm --filter @islnd/site dev       # http://127.0.0.1:4321
pnpm --filter @islnd/site build     # type check, then build into site/dist
pnpm --filter @islnd/site preview
pnpm --filter @islnd/site test
pnpm --filter @islnd/site lint
pnpm --filter @islnd/site check:glass   # builds, then checks how the glass takes over, its contrast and its stillness
pnpm --filter @islnd/site check:help    # builds, then checks the help page at six widths, also without JavaScript
pnpm --filter @islnd/site check:names   # builds, then checks that the names in the app windows fit from 320 to 1440 px
pnpm --filter @islnd/site check:narrow  # builds, then measures the hero at every width from 320 to 400 px
```

The checks need Playwright's Chromium and WebKit on the machine.

## Where things are

| Path | What it holds |
| --- | --- |
| `src/site.ts` | Title, description, address, what Mac islnd needs, the GitHub links and the indexing switch. |
| `src/pages/` | The front page, the help, the 404 page, `robots.txt`, `llms.txt` and `llms-full.txt`. |
| `src/lib/llms.ts` | The words of `llms.txt` and `llms-full.txt`, made from `src/site.ts` and `packages/help`. |
| `packages/help` | The questions and answers of the help, which islnd shows too. |
| `src/components/` | One Astro component per part of the page, with the styles beside them. |
| `src/lib/coast.ts` | Shapes and sizes of the islands and both shores. The still drawing and the shader both use them. |
| `src/lib/islands.ts` | Where each island sits. Desktop: left %, top %, size in px. Phone: left %, top px, size in px. |
| `src/lib/scenes.ts` | The pictures on the postcards in the made-up mail site, drawn as SVG. |
| `src/lib/mail.ts` | Who sent which postcard. |
| `src/lib/app.ts` | The rules behind the icon maker. Addresses and letters are read by `packages/ui`, as in the app. |
| `src/lib/shader.ts` | Fills the shapes and sizes into the shader. |
| `src/scripts/sea.ts` | Runs the water, the ball and the island a visitor makes. |
| `src/scripts/water.glsl` | The water. |
| `src/glass/` | The parts of the page that are made of the glass components in `packages/glass`. |
| `src/scripts/glass.ts` | Loads the glass when the page is idle and the part is near. |
| `src/scripts/maker.ts` | Keeps the icon, window and Dock in step with the fields. |

Icons are drawn by the app's own icon maker, from `packages/ui`.

## How the water works

The hero and the footer each have a canvas with a small WebGL 2 shader. For every pixel it works out how far the nearest coast is, then picks a flat color for that distance: sand, inner shallows, outer shallows, shelf, deep water. The footer's i also has land.

The coasts come from the same formulas in `water.glsl` and `coast.ts`, so the still drawing and the moving water match. If you change a shape or the waterline in one, change it in the other. The waterline is counted in pixels from the left edge. The wave that moves the shore is also written twice: in `water.glsl` for the water and as `waveAt` in `sea.ts` for the ball. The points of the footer's i and the number of islands are filled into the shader from `coast.ts` and `islands.ts`.

- Only the sea in view moves. It stops in a background tab.
- The hero runs at 20 frames a second and the footer at 15, to save power.
- With Reduce motion on, nothing moves. The setting applies at once.
- Without JavaScript or WebGL 2, the still drawing stays.
- With Reduce transparency on, the buttons use solid colors. Safari doesn't report this setting.

## How the glass works

The two buttons on the sea, the two fields and the Dock use the same components as islnd's own window, from `packages/glass`. They need React and WebGL 2, so they come last:

1. The build writes each part into the page as plain HTML (`htmlOf`). `buttons.css` and `maker.css` give it a look close to the glass, so the page is complete without a script.
2. Once the page has loaded and is idle, `glass.ts` loads React and the glass for the parts near the screen. Without WebGL 2 nothing more is loaded.
3. React takes over the HTML that is there. Nothing moves, and what was typed stays. On the buttons the plain look fades into the glass.

Astro's own `client:` directives aren't used, as they write inline scripts and styles, which the policy refuses.

The sea tells the clear button on every fifth frame that the water has moved, and only then does the glass look again. Drawing it 20 times a second would cost more than the sea itself.

The app windows on the page are pictures, so their top row is drawn in CSS, with the values of the real one in `runtime/ui`.

## Content security policy

`public/_headers` sends this header with every response on Spacefast. Another host needs it set there:

```
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
```

The build writes no inline scripts, style elements or style attributes, and `htmlOf` removes the ones that the glass components bring, so keep `inlineStylesheets` and `assetsInlineLimit` as they are in `astro.config.ts`. `data:` is needed for the icons, which are SVG images.

The site makes no requests to other servers, sets no cookies and has no analytics.

## Search engines

Indexing is blocked for now. To allow it, set `indexable` to `true` in `src/site.ts`. `llms.txt` and `llms-full.txt` are published either way, and `robots.txt` keeps crawlers away from them too while indexing is blocked.

## Pictures

`public/og.png` (1200 by 630) is a screenshot of the top of the front page in a 1200 by 630 window, with Reduce motion on. `public/apple-touch-icon.png` (180 by 180) is `public/islnd-icon.svg` on the deep water color, `#125f73`. Make them again after changing the hero or the icon.

## Licenses

The licenses for the fonts, the symbols, the glass and React are in `public/licenses`.

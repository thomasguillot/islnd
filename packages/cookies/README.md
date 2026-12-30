# @islnd/cookies

What rejects cookie banners in the apps islnd makes: DuckDuckGo's
[Autoconsent](https://github.com/duckduckgo/autoconsent) 19.6.0 (MPL-2.0), cut down to
what can only reject. `pnpm --dir packages/cookies build` writes it to
`runtime/cookies`, which is committed, so that Rust builds without Node. A test holds
the two against each other. Nothing is loaded while an app runs, so the rules change
only with islnd.

- `scripts/` picks the rules and builds the script.
- `src/` runs in the page, in a content world of its own that the page can't reach. It
  sends nothing to the app.
- `pnpm --dir packages/cookies check:banners` tries it on banners in WebKit, without a
  window. `scripts/check-app.sh cookies` does so in a made app, with pages that try to
  see or use it.

## Which rules

Of the library's 2,104 rules, 859 are used as they are and 287 without the ways in
them that don't reject. Left out are:

- 308 that hide a banner instead of answering it.
- 569 that only have a button to accept, to close or to say OK, or that save choices
  without turning them off first.
- 29 that need code in the page's own world, which a page could notice and answer
  falsely.
- 52 that were generated.

The library handles ten kinds of banners in code. OneTrust's and Sourcepoint's are used
as they are. `scripts/plain-rules.mjs` has 15 short rules for the other eight and for five
of the 29 above. They press the reject button if it is on screen, and do nothing else.

That makes 1,149 for pages and 14 for frames. Rules for a site are only read on that
site, and most others only once the page has an ID or class they ask for.

## What is pressed

For 361 of them the names in the rule don't say what a button does. There, the
button's own words have to say that it rejects, in one of the languages the library
knows. Whatever the rule, these are never pressed, and end the attempt:

- a button whose words say that it accepts, closes, or costs something
- a link to another page or a download, a form for another site, a field for files

Looking ends after 30 seconds and pressing after 45. The same address is
answered three times a minute at most, which is noted in its session storage, as a page
that loads again after each answer would never stop.

## Changed in the library

`scripts/build.mjs` replaces four of its modules while bundling: the code for the page's
world, the search for unknown banners, the words that search looks for, and the list of
banners handled in code. `src/reject.ts` wraps `click`, `elementSelector`,
`waitForMutation`, `restoreFocus` and `findCmp`.

# @islnd/cookies

What rejects cookie banners in the apps islnd makes. The script is islnd's own. Where
banners and their buttons are, it knows from the rules of DuckDuckGo's
[Autoconsent](https://github.com/duckduckgo/autoconsent) 19.6.0. Only their CSS selectors
are used, none of its code.

`pnpm --dir packages/cookies build` writes three files to `runtime/cookies`, which are
committed, so that Rust builds without Node. A test holds the two against each other.
Nothing is loaded while an app runs, so all of this changes only with islnd.

- `scripts/pick.mjs` takes the selectors from the library, and `scripts/more-rules.mjs`
  adds some by hand.
- `src/` runs in the page, in a content world of its own that the page can't reach. It
  sends nothing to the app.
- `pnpm --dir packages/cookies check:banners` tries it in WebKit, without a window, on
  banners and on pages that try to misuse it. `scripts/check-app.sh cookies
  cookies_hostile` does so in a made app.

## What it does

Every half second, for the first 30 seconds that a page is shown, it looks for a button whose words say that it rejects.
There rarely is one. If there is, and a rule knows it, the button is pressed once it has
been there for a second and a half. That is all for this page, even if the banner stays.
After three presses within a minute, it leaves the site alone for the rest of the visit, as
a page may load again after each. The site's session storage has a note of them. A page
with more than six buttons that say they reject is left alone at once. All of this has to
be true:

- It is a real button, or a link that goes nowhere. Never a label, a checkbox, or anything
  inside a label or a link to elsewhere.
- Its whole text is in the list in `src/words.ts`, for English, French, German, Spanish,
  Italian, Dutch, Portuguese, Polish, Swedish, Danish, Norwegian, Finnish and Czech. So are
  the names that only a screen reader reads. "Accept only necessary cookies" isn't, as no
  text that speaks of accepting, saving, paying or signing in is.
- It can be seen, and nothing lies on top of it. It may have to be scrolled to within its
  banner.
- The banner is set apart from the page: it floats, is an open dialog, is the first or last
  of several things in the page, or runs along its top edge.
- What is set apart speaks of cookies or trackers itself, not only in its buttons and links,
  and not of a price or a subscription. Consent or privacy will do where the rule is for one
  site, or knows the banner by an ID or a name that says cookies or consent.
- It isn't in an article, a feed or a list in the page's main part, where people read what
  others wrote.
- Nothing from the button up to the banner has an attribute that scripts take for an order,
  such as `data-method` or `hx-post`.

If the button would send a form, only the page's own handlers get to do so. A banner that
needs the browser to send its form stays. A form that goes on around the banner rules the
button out.

## Which rules

Of the library's 2,104 rules, 1,095 are used. The others hide a banner, were generated, or
have nothing to press that could reject at once. Rules that first open a banner's settings
are among them, as the script never does. 21 more were left out because they work at any
address and know their banner only by names that any app could have. Another 18 are written
by hand, for banners that the library handles in code or not at all.

## What a page can still do

A banner that a page only imitates is answered like a real one, if it meets all of the
above. That presses the imitation. If the page has given that button a job, the page does
it, so text by other people is only safe as long as a site doesn't let it carry such
buttons. Words that a style sheet adds to a button aren't seen. The press is a script's:
it opens no window and doesn't count as a click by the person, and the page can tell.

## License

`runtime/cookies/page-rules.js`, `runtime/cookies/frame-rules.js` and
`scripts/more-rules.mjs` hold selectors of Autoconsent and are under the
[Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/). The rest is MIT, like islnd.

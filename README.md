# islnd

islnd turns websites into standalone Mac apps. Each one has its own name, icon,
Dock presence and login, apart from your browser and from each other. Links stay
inside the app.

It runs on macOS 13 or later, on Apple silicon.

## Install

There is no download yet, so build it first, as described below. Then move
`islnd.app` to the Applications folder, either `/Applications` or the one in
your home folder. The apps it makes look for it only there, to refresh the block
lists while islnd is closed. Anywhere else, the lists are only refreshed while
islnd is open.

## Cookie banners

With "Reject cookie banners" on, a made app looks at each page for a cookie banner and
clicks the button in it that rejects, once. It is on for new apps, and off for those made
before there was such a switch. This happens on your Mac: nothing is sent anywhere, and
nothing about the sites is kept, except for a note in the site's own storage that a banner
was just answered.

It only clicks a button that says it rejects, in one of 13 languages, and that lies in a
banner about cookies. It never accepts, never opens a banner's settings, and leaves a
banner alone when saying no means paying. So a banner stays if islnd doesn't know it, if it
has no such button, or if it is on one of the sign-in pages islnd knows, such as Google's.
A page can tell that a script clicked. What islnd knows only changes with islnd. If a page
misbehaves, turn the switch off in the app's settings and load the page again.

## How it fits together

- `app/` is islnd.app, where you make and change apps (Tauri and React).
- `runtime/` is the program inside every app islnd makes. islnd.app carries a
  template of it and copies it for each new app.
- `crates/islnd-core` holds the logic both share, `crates/islnd-site` reads a
  website's name and icon, and `crates/islnd-make` is a command line tool that
  makes apps.
- `crates/islnd-filters` downloads EasyList and EasyPrivacy and turns them into
  WebKit's rules, which `crates/islnd-rules` compiles and opens.
- `packages/ui` holds the colors, type and icon artwork.
- `packages/glass` holds the glass buttons, switches, fields, menus and sheets.
- `packages/cookies` holds the script that rejects cookie banners, and picks what it
  knows about them from DuckDuckGo's Autoconsent. After a change there, run
  `pnpm --dir packages/cookies build`.
- `packages/help` holds the questions and answers that islnd and the website show.
- `site/` is the website, with a README of its own.

## What you need

- The Xcode command line tools.
- Rust, from [rustup.rs](https://rustup.rs). Homebrew's Rust works too, but needs
  the `rust-src` files, as its own license notice leaves out part of the standard
  library. They belong in `lib/rustlib/src/rust/library`, in the folder that
  `rustc --print sysroot` names.
- Node 22 or later and pnpm.
- `librsvg`, only to redraw the committed icons: `brew install librsvg`.

## Build

```sh
pnpm install
scripts/build-app.sh
```

This makes `target/release/islnd.app`, signed ad hoc, with the runtime template
and the license texts inside. It checks the signature, and stops if a file in the
repo or in the app holds the address of a private package registry, or if the app
holds a path of the Mac that built it. It does not install anything.

`scripts/build-app.sh --for-tests` makes `target/debug/islnd.app` with its own
bundle ID. It takes its folders from `ISLND_DATA`, `ISLND_APPS` and
`ISLND_TEMPLATE`, and must never ship. The same variables work with `islnd-make`.

A debug build with `ISLND_DATA` set doesn't download the block lists. To try
that, serve `easylist.txt` and `easyprivacy.txt` on this Mac and set
`ISLND_FILTERS` to their address, which has to start with `http://127.0.0.1`.

While islnd is closed, the apps it made start it to refresh the lists. A debug
build of the runtime only does so with the program in `ISLND_PROGRAM`.

To try the app's screens in a browser with made-up apps:

```sh
pnpm --dir app harness
```

## Test

```sh
pnpm test
pnpm typecheck
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

`scripts/check-app.sh` tries what only a real app can show: clicks and keys, tabs,
pop-ups, downloads, blocking, quitting, and coming back afterwards. It builds
the runtime for tests, makes a few apps in a temporary folder, has them use
themselves with pages they serve on this Mac, and removes everything at the end.
Your own apps and the clipboard aren't touched, but windows open and close for a
few minutes. Name parts to run only those, like
`scripts/check-app.sh ending hostile`; `--help` lists them.

One test, of the sandbox that draws pictures, needs a logged-in Mac.

`pnpm --dir packages/cookies check:banners` tries the script that rejects cookie
banners on pages of its own, in WebKit without a window.

`pnpm --dir app check:focus` checks where keyboard focus goes and that icons show
under the glass, in WebKit, which the other tests can't show. The website's own
checks are in [its README](site/README.md). All three need Playwright's browsers.
WebKit is installed once with:

```sh
pnpm --dir app exec playwright-core install webkit
```

## Errors

islnd and the apps it makes write errors to macOS's log, without the site, page or
file an error was about. To read those of the last day:

```sh
/usr/bin/log show --last 1d --predicate 'subsystem == "com.thomasguillot.islnd"'
```

## License

MIT, see [LICENSE](LICENSE). The app uses [Phosphor icons](https://phosphoricons.com)
(MIT) and [Google Sans Flex](https://github.com/googlefonts/googlesans-flex)
(SIL Open Font License), and the glass components of
[Liquid Glass UI](https://github.com/bilalgursen/liquid-glass) (MIT). The apps it
makes hold selectors of
[Autoconsent](https://github.com/duckduckgo/autoconsent) (MPL-2.0), picked as
[described here](packages/cookies/README.md). It downloads
[EasyList and EasyPrivacy](https://easylist.to) (GPL-3.0 or CC BY-SA 3.0). Help >
Licenses in islnd lists everything else it includes, with the notices.

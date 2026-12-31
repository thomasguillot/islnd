<img src="app/src-tauri/icons/icon.png" alt="" width="96" height="96">

# islnd

A Mac app that turns any website into an app of its own, with its own icon, window, and login.

**→ [Website](https://islnd.space.fast/)**, with a demo and a [help page](https://islnd.space.fast/help/).

**→ [Download](https://github.com/thomasguillot/islnd/releases/latest)** for a Mac with Apple
silicon and macOS 26 (Tahoe) or later.

---

## For users

### What it does

- **Any website, as an app.** Type an address, and islnd fills in a name and an icon. The app goes
  to your Applications folder, like any other.
- **Separate logins.** Every app keeps its login to itself, apart from your browser and from the
  other apps. Clear your browser and you're still signed in. Make two apps for the same site to use
  two accounts.
- **As many as you like.** No account, no subscription, no limit on how many.
- **Your icon.** The site's own, one of 1,512 symbols, a letter, or an image of yours.
- **Links stay inside.** A link to another website opens in the app, not in your browser. Tabs are a
  switch, app by app.
- **Ads and trackers blocked.** On for every app, with EasyList and EasyPrivacy. Turn it off for one
  app from the shield in its toolbar.
- **Cookie banners rejected.** islnd presses the button that rejects on the banners it knows, and
  never accepts.
- **Quiet.** Notifications and the unread count are off until you turn them on for an app.
- **Small.** The apps use the web engine that is already in macOS.

islnd has no tracking. It goes online to ask a site for its name and icon, to download the block
lists from easylist.to, and to [ask GitHub for updates](#updates).

### Install

[Download the DMG](https://github.com/thomasguillot/islnd/releases/latest) and drag **islnd** to
**Applications**. islnd isn't signed through the Apple Developer Program, so macOS blocks it the
first time:

1. Double-click **islnd**. When macOS says that it can't check it, click **Done**, *not* "Move to
   Trash".
2. Open **System Settings → Privacy & Security**, scroll to **Security**, and click **Open Anyway**
   next to islnd.
3. Enter your password and click **Open Anyway**. macOS only asks once.

You can also [build it yourself](#build).

Keep islnd in `/Applications` or the Applications folder in your home folder. The apps it makes look
for it only there, to open their settings and to refresh the block lists while islnd is closed.
Anywhere else, the lists are only refreshed while islnd is open.

### Using it

1. Open islnd and click **New app**, or **Other website** if it's your first.
2. Type the website's address, then click **Make app**.
3. Open the app from islnd or your Applications folder, and sign in.
4. To change an app, choose **Settings…** in its own menu, or behind the three dots beside its name
   in islnd.

The **?** in islnd's title bar opens the help.

### Updates

Shortly after you open it, and once a day at most, islnd asks GitHub whether there is a new version.
If there is one, it shows what changed in every version since yours, and you can skip that version,
leave it for later or install it. Nothing is downloaded or installed until you say so. If GitHub
doesn't answer, islnd says nothing and asks again an hour later at the earliest. The islnd menu
has **Check for Updates…** to ask at any time, and **Check for Updates Automatically** to turn
the daily one off.

GitHub sees your IP address and that islnd is asking. It isn't told which version you have, which
apps you made or which websites you use.

islnd only installs a download that was signed with its own key, for the version it says it is. If
anything goes wrong, the islnd you have stays. It can't replace itself on a disk image or in the
temporary copy that macOS runs a downloaded app from, so move it to the Applications folder first.
The new islnd updates the apps you made, and one that is open once you quit it. You stay signed in.

### Good to know

- **Logins aren't encrypted.** They are in your Library folder, with a separate place for each app.
  Another program running on your Mac could read them, so only install software you trust.
- **Passkeys don't work, and security keys may not either.** macOS only lets approved browsers use
  passkeys. Use a password or a code where the site offers one.
- **Browser extensions aren't supported.**

### Cookie banners

With **Reject cookie banners** on, a made app looks at each page for a cookie banner and clicks the
button in it that rejects, once. It is on for new apps, and off for those made before there was such
a switch. This happens on your Mac: nothing is sent anywhere, and nothing about the sites is kept,
except for a note in the site's own storage that a banner was just answered.

It only clicks a button that says it rejects, in one of 13 languages, and that lies in a
banner about cookies. It never accepts, never opens a banner's settings, and leaves a
banner alone when saying no means paying. So a banner stays if islnd doesn't know it, if it
has no such button, or if it is on one of the sign-in pages islnd knows, such as Google's.
A page can tell that a script clicked. What islnd knows only changes with islnd. If a page
misbehaves, turn the switch off in the app's settings and load the page again.

---

## For developers

### Requirements

- The Xcode command line tools.
- Rust, from [rustup.rs](https://rustup.rs), which reads the version and parts from
  `rust-toolchain.toml`. Homebrew's Rust works too, but needs the `rust-src` files,
  for the licenses of what the standard library is built from. They belong in
  `lib/rustlib/src/rust/library`, in the folder that `rustc --print sysroot` names.
- Node 22.23.4 or later and pnpm.
- `librsvg`, only to redraw the committed icons and the picture in the disk image:
  `brew install librsvg`.

### Build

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

It doesn't look for updates either, unless `ISLND_UPDATES` is an address on this
Mac that starts with `http://127.0.0.1` and ends with a slash. islnd then reads
`latest.json` and `releases` there, takes the download from `files/`, and checks it
with the public key in `ISLND_UPDATES_KEY`. A release build reads none of these
variables, and `scripts/build-app.sh` stops if it finds one in it.

While islnd is closed, the apps it made start it to refresh the lists. A debug
build of the runtime only does so with the program in `ISLND_PROGRAM`. Settings…
in an app's menu opens the `.app` around that program.

To try the app's screens in a browser with made-up apps:

```sh
pnpm --dir app harness
```

### Test

```sh
pnpm test
pnpm typecheck
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

`scripts/check-app.sh` tries what only a real app can show: clicks and keys, tabs,
pop-ups, downloads, blocking, opening islnd from an app's menu, quitting, and
coming back afterwards. It builds the runtime for tests, makes a few apps in a
temporary folder, has them use themselves with pages they serve on this Mac, and
removes everything at the end. Your own apps and the clipboard aren't touched, but
windows open and close for a few minutes. Name parts to run only those, like
`scripts/check-app.sh ending hostile`; `--help` lists them.

`scripts/check-update.sh` builds an old and a new islnd and lets the old one update
itself from a server on this Mac, once with a good download and then with ones it
has to refuse. No window opens.

One test, of the sandbox that draws pictures, needs a logged-in Mac.

`pnpm --dir packages/cookies check:banners` tries the script that rejects cookie
banners on pages of its own, in WebKit without a window.

`pnpm --dir app check:focus` checks where keyboard focus goes and that icons show
under the glass, in WebKit, which the other tests can't show. The website's own
checks are in [its README](site/README.md). All three need Playwright's browsers,
which are installed once with:

```sh
pnpm --dir app exec playwright-core install webkit chromium
```

### Release

islnd checks an update with the public key in `app/src-tauri/tauri.conf.json`. For
as long as that is a placeholder, islnd asks nobody for updates and says so when you
choose **Check for Updates…**. The key is made once, and stays outside the repo:

```sh
pnpm --dir app exec tauri signer generate -w ~/.tauri/islnd.key
```

What is in `islnd.key.pub` goes in `pubkey`. The private key and its password must
never be lost or shared: an installed islnd takes updates from nothing else.

Give the version a section with a date in [CHANGELOG.md](CHANGELOG.md), commit, and
run:

```sh
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/islnd.key)"
read -rs TAURI_SIGNING_PRIVATE_KEY_PASSWORD && export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
scripts/release.sh 1.0.0
```

It runs every check that opens no window, sets the version, and makes the disk
image, the signed update, `latest.json` and the release notes in
`target/release/islnd-1.0.0`. It publishes nothing, and ends with what is left to do.

`scripts/build-dmg.sh <islnd.app> <out>.dmg` makes only the disk image, from an app that
is already built. `node scripts/build-disk-picture.mjs` redraws the sea behind its icons.

### Errors

islnd and the apps it makes write errors to macOS's log, without the site, page or
file an error was about. To read those of the last day:

```sh
/usr/bin/log show --last 1d --predicate 'subsystem == "com.thomasguillot.islnd"'
```

### Architecture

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

## License

[MIT](LICENSE)

The app uses [Phosphor icons](https://phosphoricons.com)
(MIT) and [Google Sans Flex](https://github.com/googlefonts/googlesans-flex)
(SIL Open Font License), and the glass components of
[Liquid Glass UI](https://github.com/bilalgursen/liquid-glass) (MIT). The apps it
makes hold selectors of
[Autoconsent](https://github.com/duckduckgo/autoconsent) (MPL-2.0), picked as
[described here](packages/cookies/README.md). It downloads
[EasyList and EasyPrivacy](https://easylist.to) (GPL-3.0 or CC BY-SA 3.0). Help >
Licenses in islnd lists everything else it includes, with the notices.

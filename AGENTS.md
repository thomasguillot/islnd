# Working on islnd

For anyone who develops islnd, person or coding agent. [README.md](README.md) says what islnd does,
what you need, and how to build it.

islnd is a Mac app that turns websites into apps. It is two programs: islnd.app, where you make and
change apps, and the runtime, which is the program inside every app it makes. islnd 1.0 requires
macOS 26 (Tahoe) or later, on Apple silicon.

## Map

| Path | What it holds |
| --- | --- |
| `app/src` | islnd's window, in React. `bindings.ts` is its only way to the Rust side. |
| `app/src-tauri` | islnd's Rust side: commands, looking up sites, drawing icons, refreshing the block lists, updating islnd. |
| `app/harness` | The window in a browser, with made-up apps. |
| `runtime/src` | The program inside each made app: its window, tabs, blocking, downloads and notifications. |
| `runtime/ui` | The top row of a made app, in plain HTML, CSS and JavaScript. |
| `runtime/cookies` | Written by `packages/cookies`. Don't edit it. |
| `crates/islnd-core` | What both programs share: records, bundles, folders, locks, removal. No Tauri. |
| `crates/islnd-site` | Reads a website's name and icon. |
| `crates/islnd-filters`, `crates/islnd-rules` | Download the block lists and turn them into WebKit's rules, then compile and open those. |
| `crates/islnd-make` | A command line tool that makes apps. |
| `packages/ui` | Colors, type and icon artwork. |
| `packages/glass` | The glass controls. `kit/` and `kit*.css` are copied or generated: [read this first](packages/glass/README.md). |
| `packages/cookies` | The script that rejects cookie banners, and [its rules](packages/cookies/README.md). |
| `packages/help` | The questions and answers that islnd and the website show. |
| `site/` | The website, with [its own README](site/README.md). |
| `scripts/` | Building, license texts and checks. |

## Set up, run and test

```sh
pnpm install
pnpm --dir app harness      # the window in a browser, with made-up apps
scripts/build-app.sh        # target/release/islnd.app, which it doesn't install
```

`rust-toolchain.toml` has rustup install the right Rust. `pnpm --dir app start` opens the real
islnd with your real apps, unless `ISLND_DATA` names a test folder.

Before a commit, all of these pass:

```sh
pnpm test                   # also looks for what must not be in a public repo
pnpm typecheck
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

After a change to the website, also run `pnpm --filter @islnd/site lint` and
`pnpm --filter @islnd/site build`.

CI runs all of this and builds the app, but doesn't publish it. It leaves these to you:

- `pnpm --dir app check:focus`, after a change to islnd's window. It takes minutes and depends on
  timing, so a busy machine could fail it for no reason.
- `pnpm --dir packages/cookies check:banners`, after a change to the cookie script.
- The website's `check:` scripts, after a change to its layout or glass.
- `scripts/check-app.sh`, after a change to the runtime. **It opens and closes windows for a few
  minutes. Ask first, and never run it unasked on a screen someone is working at.** Name parts to run less: `scripts/check-app.sh tabs`.
- `scripts/check-update.sh`, after a change to how islnd updates itself. It builds two islnds for
  tests, and the old one replaces itself from a server on this Mac. It opens no window, but needs a
  logged-in Mac, as macOS opens the apps, and the packages from `pnpm install`.
- `cargo test -p islnd-app --test drawing -- --ignored`, after a change to how icons are drawn. It
  needs a logged-in Mac with nothing else to do.

The first three run in browsers without a window.

## Rules

**Apps**

- Every made app is separate from the browser and from the others. Its bundle ID holds an ID of its
  own, and macOS keeps its logins and site data under that. Nothing may share them.
- Only islnd makes and changes apps. A made app's Settings… leaves a note in islnd's data folder and
  opens islnd, which reads it. There is no `islnd://` link, as any website could open one.
- islnd writes the records and the block lists. A made app reads them, follows changes while it is
  open, and writes only its own state and that note. So the two never overwrite each other.
- Changing an app keeps its folder and swaps what is inside. The Dock and aliases know an app by
  its folder, and lose it when that is replaced.
- islnd never replaces or deletes a bundle that it can't tell is its own. A copy that someone made
  is theirs.
- islnd replaces itself only with a download that its own key signed for that version, and only on a
  macOS that can run it. If anything fails, the islnd that is there stays. An installed islnd keeps
  the checks it was built with, so a mistake in them can't be fixed later.
- Sites get no commands. Only the top row of a made app and islnd's own window do, each from the
  list in its `capabilities/`.
- Cookie banners are only ever rejected, never accepted, and a banner's settings are never opened.
  When in doubt, the banner stays.
- The log says what went wrong, never which site, page or file it was about. Anyone who can read
  the log sees it.

**Code**

- The runtime's calls into WebKit that Apple doesn't document live in `runtime/src/private.rs`. The
  program that draws icons has a few of its own in `app/src-tauri/src/drawing/helper.rs`. Look for
  the method before each call, and have a way to do without: macOS may drop it any time.
- A command or error code is listed in Rust and in `app/src/bindings.ts`. A test compares them.
- Comment only a line that would puzzle a good developer, and say why, not what. `unsafe` code says
  why it is safe. CSS has no comments.
- Test folders come from `ISLND_DATA`, `ISLND_APPS` and `ISLND_TEMPLATE`. islnd and the runtime
  only read them in a debug build, `islnd-make` in any. Tests use temporary folders and made-up apps, never the real ones. An app that a check
  builds has its own bundle ID, and the check removes its data.
- A debug build takes updates from `ISLND_UPDATES` on this Mac. A release build reads nothing of the
  kind, and `scripts/build-app.sh` stops if it finds an `ISLND_` variable in one.
- An app from `scripts/build-app.sh --for-tests` must never ship.

**Words**

- islnd is always lower case.
- The app's words are in `app/src/locales`, in US English, with `en-GB` beside it. A new text goes
  into both. Code, docs and commits are in US English.
- Help answers live once, in `packages/help`, for islnd and the website. Each has to be true for
  the code, so a change in what islnd does changes its answer too. They avoid words that British
  English spells another way.

**The repo**

- It is public. `pnpm check` finds private hosts, home folders, notes in `docs/`, dot folders, keys,
  tokens and comments in CSS.
- Conventional commits: `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `ci:`, `chore:`. Stage
  files by name.
- What users notice goes in `CHANGELOG.md`, as islnd shows it before an update. `scripts/release.sh`
  makes the files of a release and prints how to publish them. It never publishes, tags or pushes.
- What ships needs a license text. `scripts/licenses.mjs` gathers them, and the build stops when
  one is missing.

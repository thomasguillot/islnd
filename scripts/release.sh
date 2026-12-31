#!/bin/bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
conf=app/src-tauri/tauri.conf.json
versioned=("$conf" Cargo.toml Cargo.lock app/package.json)

fail() {
  echo "release: $1" >&2
  exit 1
}

version=${1:-}
if [ $# -ne 1 ] || ! [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  fail "Usage: release.sh <version>, like release.sh 1.2.0. It makes the files of a release and publishes nothing."
fi

for tool in cargo codesign git hdiutil node plutil pnpm shasum tar; do
  command -v "$tool" >/dev/null 2>&1 || fail "$tool is missing."
done

[ -z "$(git status --porcelain)" ] || fail "There are changes that aren't committed."

case $(plutil -extract plugins.updater.pubkey raw -o - "$conf") in
  PLACEHOLDER*)
    fail "$conf has no public key yet, so no islnd could check an update. Make the key once:
  pnpm --dir app exec tauri signer generate -w ~/.tauri/islnd.key
Then put what is in ~/.tauri/islnd.key.pub in \"pubkey\" and commit that. Keep the private key and its
password safe: without them, the islnds that are installed can never be updated again."
    ;;
esac

if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] || [ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD+set}" ]; then
  fail "The key to sign with isn't there. Run:
  export TAURI_SIGNING_PRIVATE_KEY=\"\$(cat ~/.tauri/islnd.key)\"
  read -rs TAURI_SIGNING_PRIVATE_KEY_PASSWORD && export TAURI_SIGNING_PRIVATE_KEY_PASSWORD"
fi
# Only the signer needs them, not the tests or the build.
key=$TAURI_SIGNING_PRIVATE_KEY
password=$TAURI_SIGNING_PRIVATE_KEY_PASSWORD
unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD

heading=$(grep -F "## $version (" CHANGELOG.md || true)
[ -n "$heading" ] || fail "CHANGELOG.md has no section for $version."
[[ $heading =~ \([0-9]{4}-[0-9]{2}-[0-9]{2}\)$ ]] || fail "CHANGELOG.md has no date for $version yet."
changes=$(awk -v heading="$heading" '$0 == heading { on = 1; next } /^## / { on = 0 } on' CHANGELOG.md)
[ -n "${changes//[[:space:]]/}" ] || fail "CHANGELOG.md says nothing about $version."

# What the built app says is what counts, but by then the tests and the build have run.
planned=$(sed -nE 's/.*<key>LSMinimumSystemVersion<\/key><string>([0-9.]+)<\/string>.*/\1/p' scripts/build-app.sh)
[ -n "$planned" ] || fail "scripts/build-app.sh doesn't say which macOS islnd requires."
promised=$(grep -oE 'Requires macOS [0-9.]*[0-9]' <<<"$changes" | sed 's/.* //' || true)
if [ -n "$promised" ] && [ "$promised" != "${planned%.0}" ]; then
  fail "CHANGELOG.md says that islnd requires macOS $promised, but the app requires $planned."
fi

pnpm test
pnpm typecheck
pnpm --dir app check:focus
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/check-update.sh

out=target/release/islnd-$version
stage=$(mktemp -d "${TMPDIR:-/tmp}/release.XXXXXX")
mounted=
finish() {
  status=$?
  trap '' INT TERM HUP
  [ -z "$mounted" ] || hdiutil detach -quiet -force "$mounted" || true
  rm -rf "$stage"
  if [ "$status" -ne 0 ]; then
    git checkout --quiet -- "${versioned[@]}"
    rm -rf "$out"
    echo "release: Nothing was made, and the version is as before." >&2
  fi
}
trap finish EXIT
# Otherwise bash ends as if all went well, and the version stays changed.
trap 'exit 130' INT TERM HUP

node -e '
  const { readFileSync, writeFileSync } = require("node:fs");
  const [version, ...files] = process.argv.slice(1);
  for (const file of files) {
    const line = file.endsWith(".toml") ? /^version = "[^"]*"$/m : /^  "version": "[^"]*"/m;
    const text = readFileSync(file, "utf8");
    if (!line.test(text)) throw new Error(`${file} has no version`);
    writeFileSync(file, text.replace(line, (old) => old.replace(/"[^"]*"$/, `"${version}"`)));
  }
' "$version" "$conf" Cargo.toml app/package.json
cargo update --quiet --workspace --offline

rm -rf "$out"
mkdir -p "$out" "$stage/disk" "$stage/check" "$stage/at"
app=$stage/disk/islnd.app
scripts/build-app.sh "$app"

plist=$app/Contents/Info.plist
minimum=$(plutil -extract LSMinimumSystemVersion raw -o - "$plist")
[ "$(plutil -extract CFBundleShortVersionString raw -o - "$plist")" = "$version" ] || fail "The app doesn't have version $version."
[ "$minimum" = "$planned" ] || fail "The app requires macOS $minimum, not $planned."

archive=$out/islnd.app.tar.gz
COPYFILE_DISABLE=1 tar --no-xattrs -czf "$archive" -C "$stage/disk" islnd.app
TAURI_SIGNING_PRIVATE_KEY=$key TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$password \
  pnpm --dir app exec tauri signer sign --app-version "$version" "$root/$archive" >/dev/null
node scripts/signature.mjs "$archive" "$version"
tar -xzf "$archive" -C "$stage/check"
codesign --verify --deep --strict "$stage/check/islnd.app"

ln -s /Applications "$stage/disk/Applications"
disk=$out/islnd-$version.dmg
hdiutil create -quiet -volname islnd -srcfolder "$stage/disk" -format UDZO "$disk"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$stage/at" "$disk"
mounted=$stage/at
codesign --verify --deep --strict "$stage/at/islnd.app"
hdiutil detach -quiet "$mounted"
mounted=

case ${minimum%%.*} in
  13) name=" (Ventura)" ;;
  14) name=" (Sonoma)" ;;
  15) name=" (Sequoia)" ;;
  26) name=" (Tahoe)" ;;
  *) name= ;;
esac

{
  sed -e '/./,$!d' <<<"$changes"
  cat <<EOF

## Install (unsigned app)

islnd isn't signed through the Apple Developer Program, so macOS blocks it the first time:

1. Open the DMG and drag **islnd** to **Applications**.
2. Double-click **islnd**. When macOS says that it can't check it, click **Done**, *not* "Move to Trash".
3. Open **System Settings → Privacy & Security**, scroll to **Security**, and click **Open Anyway** next to islnd.
4. Enter your password and click **Open Anyway**. macOS only asks once.

Already using islnd? It offers the update itself, or choose **Check for Updates…** in the islnd menu.

**Requires macOS ${minimum%.0}$name or later on a Mac with Apple silicon.**

**DMG SHA-256**
\`$(shasum -a 256 "$disk" | cut -d ' ' -f 1)\`
EOF
} >"$out/notes.md"

node -e '
  const { readFileSync, writeFileSync } = require("node:fs");
  const [out, version, minimumSystemVersion, notes] = process.argv.slice(1);
  const url = `https://github.com/thomasguillot/islnd/releases/download/v${version}/islnd.app.tar.gz`;
  const signature = readFileSync(`${out}/islnd.app.tar.gz.sig`, "utf8").trim();
  const latest = {
    version,
    notes: notes.trim(),
    pub_date: new Date().toISOString(),
    minimumSystemVersion,
    platforms: { "darwin-aarch64": { signature, url } },
  };
  writeFileSync(`${out}/latest.json`, `${JSON.stringify(latest, null, 2)}\n`);
' "$out" "$version" "$minimum" "$changes"

cat <<EOF

islnd $version is in $out. Nothing is published, committed or tagged.

1. Try $disk, and read $out/notes.md.
2. Commit the new version: ${versioned[*]}
3. Tag that commit v$version, and push both.
4. Then run:

gh release create v$version \\
  $disk \\
  $archive \\
  $archive.sig \\
  $out/latest.json \\
  --verify-tag \\
  --title "islnd $version" \\
  --notes-file $out/notes.md

As soon as it is public, every islnd offers it to its owner.
EOF

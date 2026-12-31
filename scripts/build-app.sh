#!/bin/bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
id=com.thomasguillot.islnd

fail() {
  echo "build-app: $1" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || fail "$1 is missing. $2"
}

usage="Usage: build-app.sh [<out>.app] [--for-tests]"
out=
for_tests=
while [ $# -gt 0 ]; do
  case $1 in
    --for-tests) for_tests=1 ;;
    -*) fail "$usage" ;;
    *)
      if [ -z "$1" ] || [ -n "$out" ]; then fail "$usage"; fi
      out=$1
      ;;
  esac
  shift
done

profile=release
if [ -n "$for_tests" ]; then
  # A debug build takes test folders from the environment, and its own ID keeps it apart.
  profile=debug
  id=$id.test
  echo "build-app: WARNING: --for-tests makes an app for tests only. It must never ship." >&2
fi
out=${out:-$root/target/$profile/islnd.app}
while [ "$out" != / ] && [ "${out%/}" != "$out" ]; do out=${out%/}; done

case $out in
  *.app) ;;
  *) fail "$usage" ;;
esac
if [ -e "$out" ] || [ -L "$out" ]; then
  found=$(plutil -extract CFBundleIdentifier raw -o - "$out/Contents/Info.plist" 2>/dev/null || true)
  if [ -L "$out" ] || { [ "$found" != com.thomasguillot.islnd ] && [ "$found" != com.thomasguillot.islnd.test ]; }; then
    fail "$out exists and isn't an islnd app, so it's left alone."
  fi
fi

for file in \
  assets/islnd.icns assets/islnd-classic.icns \
  assets/presets/gmail.icns assets/presets/gmail-classic.icns \
  assets/presets/docs.icns assets/presets/docs-classic.icns \
  LICENSE packages/ui/licenses/phosphor.txt packages/ui/licenses/google-sans-flex.txt \
  packages/glass/LICENSE packages/glass/licenses/moerat-liquid-glass.txt \
  packages/glass/licenses/glisse.txt packages/glass/licenses/liquid-glass-studio.txt \
  scripts/build-template.sh scripts/licenses.mjs scripts/check-registry.mjs scripts/check-paths.mjs; do
  [ -f "$root/$file" ] || fail "$root/$file is missing."
done
[ -d "$root/app/node_modules" ] || fail "The packages aren't installed. Run: pnpm install"

need cargo "Install it from https://rustup.rs."
need node "Install it from https://nodejs.org."
need pnpm "Install it with: npm install --global pnpm"
need npm "It comes with Node."
need git "It comes with the Xcode command line tools."
need codesign "It comes with macOS."
need plutil "It comes with macOS."
need rustc "Install it from https://rustup.rs."
node "$root/scripts/licenses.mjs" --check-rust || fail "Nothing was built."

# Panic messages and C code carry the paths they were built from, so these are renamed. The
# later of two that both fit wins.
rustflags=()
cflags=
for pair in "$HOME=/home" "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$(rustc --print sysroot)=/rust" "$root=/islnd"; do
  rustflags+=("--remap-path-prefix=$pair")
  cflags+=" $(printf '%q' "-ffile-prefix-map=$pair")"
done
CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f' && echo "${rustflags[*]}")
export CARGO_ENCODED_RUSTFLAGS CFLAGS="$cflags" CC_SHELL_ESCAPED_FLAGS=1

pnpm --dir "$root/app" build

if [ -n "$for_tests" ]; then
  (cd "$root" && cargo build -p islnd-app -p islnd-runtime)
else
  (cd "$root" && cargo build --release -p islnd-app)
fi
target=$(cd "$root" && cargo metadata --no-deps --format-version 1 | plutil -extract target_directory raw -o - -)
program=$target/$profile/islnd
[ -x "$program" ] || fail "$program is missing after the build."

version=$(plutil -extract version raw -o - "$root/app/src-tauri/tauri.conf.json")

mkdir -p "$(dirname "$out")"
stage=$(mktemp -d "$(dirname "$out")/.build-app.XXXXXX")

finish() {
  if [ -d "$stage/old" ] && [ ! -e "$out" ]; then
    mv "$stage/old" "$out" || {
      echo "build-app: the previous app is at $stage/old" >&2
      return
    }
  fi
  rm -rf "$stage"
}
trap finish EXIT

app=$stage/new.app
resources=$app/Contents/Resources
mkdir -p "$app/Contents/MacOS" "$resources"
cp "$program" "$app/Contents/MacOS/islnd"

if [ -n "$for_tests" ]; then
  "$root/scripts/build-template.sh" "$resources/template" --runtime "$target/debug/islnd-runtime"
else
  "$root/scripts/build-template.sh" "$resources/template"
fi

cp "$root/assets/islnd.icns" "$root/assets/islnd-classic.icns" "$resources/"
# From macOS 26 the system adds its own glass edge.
icon=islnd
[ "$(sw_vers -productVersion | cut -d. -f1)" -ge 26 ] || icon=islnd-classic

node "$root/scripts/licenses.mjs" --about "$resources/About.txt"
[ -s "$resources/template/THIRD-PARTY-LICENSES.txt" ] || fail "The template has no license texts."

cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDisplayName</key><string>islnd</string>
  <key>CFBundleExecutable</key><string>islnd</string>
  <key>CFBundleIconFile</key><string>$icon</string>
  <key>CFBundleIdentifier</key><string>$id</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>islnd</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright © 2026 Thomas Guillot. MIT-licensed.</string>
</dict>
</plist>
PLIST
plutil -lint -s "$app/Contents/Info.plist" || fail "The Info.plist isn't valid."

xattr -cr "$app"
node "$root/scripts/check-registry.mjs" "$app" "$root/app/dist" || fail "Nothing was built."

# A debug build is full of them and never leaves this Mac.
if [ -z "$for_tests" ]; then
  node "$root/scripts/check-paths.mjs" "$app" "$root/app/dist" || fail "Nothing was built."
  # The environment can send a test build elsewhere for its data, its lists and its updates.
  if grep -qa 'ISLND_[A-Z]' "$app/Contents/MacOS/islnd" "$resources/template/islnd-runtime"; then
    fail "The app takes something from the environment, as only a test build may. Nothing was built."
  fi
fi

# From the inside out: a bundle's signature seals what is already signed.
codesign --force --sign - --options runtime --identifier com.thomasguillot.islnd.runtime "$resources/template/islnd-runtime"
codesign --force --sign - --options runtime "$app"
codesign --verify --strict "$resources/template/islnd-runtime"
codesign --verify --deep --strict "$app" || fail "The signature doesn't hold."

if [ -e "$out" ]; then
  mv "$out" "$stage/old"
fi
mv "$app" "$out"
echo "$out"

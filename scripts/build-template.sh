#!/bin/bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)

fail() {
  echo "build-template: $1" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || fail "$1 is missing. $2"
}

usage="Usage: build-template.sh [<out>] [--runtime <path>]"
out=
runtime=
while [ $# -gt 0 ]; do
  case $1 in
    --runtime)
      if [ $# -lt 2 ] || [ -z "$2" ]; then fail "$usage"; fi
      runtime=$2
      shift 2
      ;;
    -*) fail "$usage" ;;
    *)
      if [ -z "$1" ] || [ -n "$out" ]; then fail "$usage"; fi
      out=$1
      shift
      ;;
  esac
done
out=${out:-$root/target/release/template}
while [ "$out" != / ] && [ "${out%/}" != "$out" ]; do out=${out%/}; done

need cargo "Install it from https://rustup.rs."
need plutil "It comes with macOS."
need node "Install it from https://nodejs.org."

case $(basename "$out") in
  . | .. | /) fail "$out can't be replaced. Give the folder by name." ;;
esac
if [ -e "$out" ] || [ -L "$out" ]; then
  if [ -L "$out" ] || [ ! -f "$out/version" ] || [ ! -f "$out/islnd-runtime" ]; then
    fail "$out exists and isn't a template, so it's left alone."
  fi
fi

if [ -n "$runtime" ]; then
  echo "build-template: WARNING: --runtime is for tests only. A debug build accepts a test data folder and must never ship, so don't ship this template." >&2
  if [ ! -f "$runtime" ] || [ ! -x "$runtime" ]; then
    fail "$runtime isn't a program."
  fi
fi

metadata() {
  cargo metadata --no-deps --format-version 1 --manifest-path "$root/Cargo.toml"
}

field() {
  plutil -extract "$1" raw -o - - <<<"$info" 2>/dev/null
}

info=$(metadata)

# The runtime's own version wins; the library has the workspace's.
version=
index=0
while name=$(field "packages.$index.name"); do
  case $name in
    islnd-runtime) version=$(field "packages.$index.version") ;;
    islnd-core) version=${version:-$(field "packages.$index.version")} ;;
  esac
  index=$((index + 1))
done
[ -n "$version" ] || fail "cargo metadata gave no version."

if [ -z "$runtime" ]; then
  target=$(field target_directory) || fail "cargo metadata gave no target folder."
  (cd "$root" && cargo build --release -p islnd-runtime)
  runtime="$target/release/islnd-runtime"
fi

parent=$(dirname "$out")
mkdir -p "$parent"
stage=$(mktemp -d "$parent/.build-template.XXXXXX")

finish() {
  if [ -d "$stage/old" ] && [ ! -e "$out" ]; then
    mv "$stage/old" "$out" || {
      echo "build-template: the previous template is at $stage/old" >&2
      return
    }
  fi
  rm -rf "$stage"
}
trap finish EXIT

mkdir -p "$stage/new/presets"
cp "$runtime" "$stage/new/islnd-runtime"
chmod 755 "$stage/new/islnd-runtime"
cp "$root/assets/presets/"*.icns "$stage/new/presets/"
printf '%s\n' "$version" >"$stage/new/version"
# Signing changes the program, so an app can't be compared with the template by its contents.
shasum -a 256 <"$runtime" | cut -d ' ' -f 1 >"$stage/new/runtime-hash"
# Every app made from the template carries these.
node "$root/scripts/licenses.mjs" "$stage/new/THIRD-PARTY-LICENSES.txt"

if [ -e "$out" ]; then
  mv "$out" "$stage/old"
fi
mv "$stage/new" "$out"
echo "$out"

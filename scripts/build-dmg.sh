#!/bin/bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)

fail() {
  echo "build-dmg: $1" >&2
  exit 1
}

usage="Usage: build-dmg.sh <islnd.app> <out>.dmg"
[ $# -eq 2 ] || fail "$usage"
app=$1
out=$2
[ "${out%.dmg}" != "$out" ] || fail "$usage"
[ "$(plutil -extract CFBundleIdentifier raw -o - "$app/Contents/Info.plist" 2>/dev/null)" = com.thomasguillot.islnd ] ||
  fail "$app isn't islnd."
[ ! -e "$out" ] || fail "$out exists, so it's left alone."
for file in assets/disk.tiff assets/islnd.icns; do
  [ -f "$root/$file" ] || fail "$root/$file is missing."
done
for tool in codesign ditto hdiutil node plutil xattr; do
  command -v "$tool" >/dev/null 2>&1 || fail "$tool is missing."
done

stage=$(mktemp -d "${TMPDIR:-/tmp}/build-dmg.XXXXXX")
at=$stage/at
mounted=
finish() {
  status=$?
  trap '' INT TERM HUP
  [ -z "$mounted" ] || hdiutil detach -quiet -force "$at" || true
  rm -rf "$stage"
  if [ "$status" -ne 0 ]; then rm -f "$out"; fi
}
trap finish EXIT
trap 'exit 130' INT TERM HUP

mount() {
  mounted=1
  hdiutil attach -quiet -nobrowse -noautoopen -noautofsck -mountpoint "$at" "$@"
}

unmount() {
  # Spotlight or a virus scanner may still be reading.
  for _ in 1 2 3 4 5; do
    if hdiutil detach -quiet "$at"; then
      mounted=
      return
    fi
    sleep 1
  done
  fail "The disk image can't be ejected."
}

mkdir -p "$stage/disk" "$at" "$(dirname "$out")"
ditto --noextattr --noqtn --norsrc "$app" "$stage/disk/islnd.app"
ln -s /Applications "$stage/disk/Applications"
cp -X "$root/assets/disk.tiff" "$stage/disk/.background.tiff"
cp -X "$root/assets/islnd.icns" "$stage/disk/.VolumeIcon.icns"

hdiutil create -quiet -volname islnd -srcfolder "$stage/disk" -fs HFS+ -format UDRW "$stage/draft.dmg"
mount -readwrite "$stage/draft.dmg"
node "$root/scripts/disk-window.mjs" "$at"
# The flag for a volume with its own icon.
xattr -wx com.apple.FinderInfo 0000000000000000040000000000000000000000000000000000000000000000 "$at"
rm -rf "$at/.fseventsd" "$at/.Trashes"
unmount

hdiutil convert -quiet "$stage/draft.dmg" -format UDZO -imagekey zlib-level=9 -o "$out"
mount -readonly "$out"
codesign --verify --deep --strict "$at/islnd.app"
node "$root/scripts/check-paths.mjs" "$at"
unmount
echo "$out"

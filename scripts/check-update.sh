#!/bin/bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
id=com.thomasguillot.islnd.check-update
new=99.0.0

fail() {
  echo "check-update: $1" >&2
  exit 1
}

[ $# -eq 0 ] || fail "Usage: check-update.sh"

work=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/check-update.XXXXXX")" && pwd -P)
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
server=

finish() {
  trap - EXIT
  set +e
  [ -z "$server" ] || kill "$server" 2>/dev/null
  pkill -f "^$work/"
  sleep 1
  local app
  for app in "$work"/*.app "$work"/*/apps/*.app; do
    [ ! -d "$app" ] || "$lsregister" -u "$app" >/dev/null 2>&1
  done
  defaults delete "$id" >/dev/null 2>&1
  rm -rf ~/Library/{WebKit,HTTPStorages,Caches}/"$id" ~/Library/Preferences/"$id.plist" \
    ~/Library/"Saved Application State/$id.savedState"
  rm -rf "$work"
}
trap finish EXIT
trap 'exit 130' INT TERM HUP

signer() {
  (cd "$root/app" && pnpm exec tauri signer "$@")
}

# An app with an ID of its own that never shows in the Dock, whatever happens.
seal() {
  local plist=$1/Contents/Info.plist
  plutil -replace CFBundleIdentifier -string "$id" "$plist"
  plutil -replace LSUIElement -bool true "$plist"
  plutil -replace CFBundleShortVersionString -string "$2" "$plist"
  codesign --force --sign - --options runtime "$1" 2>/dev/null
}

echo "Building the old islnd and the new one"
"$root/scripts/build-app.sh" "$work/old.app" --for-tests >"$work/build.log" 2>&1 || fail "$(tail -20 "$work/build.log")"
TAURI_CONFIG="{\"version\":\"$new\"}" "$root/scripts/build-app.sh" "$work/new.app" --for-tests >"$work/build.log" 2>&1 ||
  fail "$(tail -20 "$work/build.log")"
(cd "$root" && cargo build --quiet -p islnd-make)
make=$(cd "$root" && cargo metadata --no-deps --format-version 1 | plutil -extract target_directory raw -o - -)/debug/islnd-make
old=$(plutil -extract CFBundleShortVersionString raw -o - "$work/old.app/Contents/Info.plist")
printf '%s\n' "$new" >"$work/new.app/Contents/Resources/template/version"
seal "$work/old.app" "$old"
seal "$work/new.app" "$new"

mkdir "$work/pack" "$work/files"
mv "$work/new.app" "$work/pack/islnd.app"
COPYFILE_DISABLE=1 tar --no-xattrs -czf "$work/files/good" -C "$work/pack" islnd.app
cp "$work/files/good" "$work/files/tampered"
printf 'x' | dd of="$work/files/tampered" bs=1 seek=100000 conv=notrunc 2>/dev/null

for key in right wrong; do
  signer generate --ci -p "" -w "$work/$key.key" >/dev/null
done
sign() {
  signer sign -f "$work/$1.key" -p "" --app-version "$2" "$work/files/good" >/dev/null
  cat "$work/files/good.sig"
}
right=$(sign right "$new")
wrong=$(sign wrong "$new")
outdated=$(sign right 0.0.1)

node -e '
  const [files, port, right, wrong, outdated, version] = process.argv.slice(1);
  const { readFileSync, writeFileSync } = require("node:fs");
  const cases = {
    good: [version, right, "good"],
    tampered: [version, right, "tampered"],
    wrong: [version, wrong, "good"],
    outdated: [version, outdated, "good"],
    older: ["0.0.1", outdated, "good"],
    interrupted: [version, right, "good"],
  };
  const server = require("node:http").createServer((request, answer) => {
    const [, name, what] = request.url.split("/");
    const [announced, signature, file] = cases[name];
    if (what === "latest.json") {
      const url = `http://127.0.0.1:${server.address().port}/${name}/files/islnd.app.tar.gz`;
      return answer.end(JSON.stringify({ version: announced, notes: "", minimumSystemVersion: "26.0", platforms: { "darwin-aarch64": { url, signature } } }));
    }
    if (what === "releases") return answer.end("[]");
    const bytes = readFileSync(`${files}/${file}`);
    answer.setHeader("Content-Length", bytes.length);
    if (name !== "interrupted") return answer.end(bytes);
    answer.write(bytes.subarray(0, bytes.length / 2), () => setTimeout(() => request.socket.destroy(), 200));
  });
  server.listen(0, "127.0.0.1", () => writeFileSync(port, String(server.address().port)));
' "$work/files" "$work/port" "$right" "$wrong" "$outdated" "$new" &
server=$!
for _ in $(seq 50); do
  [ -s "$work/port" ] && break
  sleep 0.1
done
port=$(cat "$work/port")

version_of() { plutil -extract CFBundleShortVersionString raw -o - "$1/Contents/Info.plist"; }

ticks='ticked [Some(false), Some(true)],'
failed=0
result() {
  if [ "$2" = "$3" ]; then
    echo "ok   $1"
  else
    echo "FAIL $1: $2, not $3"
    failed=1
  fi
}

# Waits for the last line of the report to look like it does at the end.
wait_for() {
  for _ in $(seq 300); do
    if [ -f "$1" ] && tail -1 "$1" | grep -qE "$2"; then return; fi
    sleep 0.1
  done
}

for name in good tampered wrong outdated older interrupted; do
  here=$work/$name
  mkdir -p "$here/apps" "$here/data"
  cp -R "$work/old.app" "$here/apps/islnd.app"
  if [ "$name" = good ]; then
    ISLND_DATA="$here/data" ISLND_APPS="$here/made" ISLND_TEMPLATE="$here/apps/islnd.app/Contents/Resources/template" \
      "$make" create --preset gmail --name Example >"$here/make.log" 2>&1 || fail "$(cat "$here/make.log")"
    made=$(find "$here/made" -maxdepth 1 -name '*.app')
    before=$(version_of "$made")
  fi
  open -n -g --env ISLND_DATA="$here/data" --env ISLND_APPS="$here/made" --env ISLND_UPDATES="http://127.0.0.1:$port/$name/" \
    --env ISLND_UPDATES_KEY="$(cat "$work/right.key.pub")" --env ISLND_UPDATES_REPORT="$here/report" "$here/apps/islnd.app"
  wait_for "$here/report" '^(current|failed)'
  said=$(sed -E 's/^opened ([^ ]+) .*/opened \1/; s/^(failed [A-Za-z]+).*/\1/' "$here/report" | tr '\n' ',')
  installed=$old
  case $name in
    good)
      wanted="opened $old,${ticks}installed,opened $new,${ticks}current,"
      installed=$new
      ;;
    older) wanted="opened $old,${ticks}current," ;;
    interrupted) wanted="opened $old,${ticks}failed UpdateDownloadFailed," ;;
    *) wanted="opened $old,${ticks}failed UpdateNotTrusted," ;;
  esac
  result "$name: what islnd did" "$said" "$wanted"
  result "$name: the islnd that is there" "$(version_of "$here/apps/islnd.app")" "$installed"
  codesign --verify --deep --strict "$here/apps/islnd.app" 2>/dev/null && whole=whole || whole=broken
  result "$name: its signature" "$whole" whole
  result "$name: what else is there" "$(ls -A "$here/apps")" islnd.app
  running=$(sed -nE 's/^opened [^ ]+ //p' "$here/report")
  open=0
  for process in $running; do
    if kill -0 "$process" 2>/dev/null; then open=$((open + 1)); fi
  done
  result "$name: how many islnds are open" "$open" 1
  if [ "$name" = good ]; then
    for _ in $(seq 100); do
      [ "$(version_of "$made")" = "$before" ] || break
      sleep 0.1
    done
    result "$name: the app it made is updated" "$(version_of "$made")" "$new"
  fi
  # shellcheck disable=SC2086
  kill $running 2>/dev/null || true
done
exit $failed

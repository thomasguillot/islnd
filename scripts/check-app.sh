#!/bin/bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)

fail() {
  echo "check-app: $1" >&2
  exit 1
}

# Each lane has an app of its own and runs beside the others.
lanes=(
  "quitting restored dialogs shortcuts fullscreen page certificate"
  "blocking still_off cut damaged_middle damaged_end later_middle later_end later_blocked signing_in_blocking crashes crashes_and_history downloads"
  "notifications refused unread windows popups signing_in settings settings_item hiding still"
)
# A page that another window covers waits with its cookie banner.
alone=(cookies cookies_hostile ending hostile)
limit=${ISLND_CHECK_LIMIT:-400}

# The part whose data this one goes on with.
start_of() {
  case $1 in
    restored) echo quitting ;;
    refused) echo notifications ;;
    still_off | cut | damaged_* | later_*) echo blocking ;;
  esac
}

usage="Usage: check-app.sh [<part>...]
Parts: ${lanes[*]} ${alone[*]}"
all=" ${lanes[*]} ${alone[*]} "
wanted=" "
for part in "$@"; do
  if [ "$part" = --help ]; then
    echo "$usage"
    exit
  fi
  case $part in *[!a-z_]* | '') fail "$usage" ;; esac
  [[ $all == *" $part "* ]] || fail "$usage"
  wanted+="$(start_of "$part") $part "
done
[ $# -gt 0 ] || wanted=$all

chosen() {
  local part
  for part in "$@"; do
    if [[ $wanted == *" $part "* ]]; then echo "$part"; fi
  done
}

for tool in cargo node openssl plutil; do
  command -v "$tool" >/dev/null 2>&1 || fail "$tool is missing."
done

(cd "$root" && cargo build --quiet -p islnd-runtime -p islnd-make)
built=$(cd "$root" && cargo metadata --no-deps --format-version 1 | plutil -extract target_directory raw -o - -)/debug

lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
work=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/check-app.XXXXXX")" && pwd -P)
tls=

# Site data goes to the Library whatever the folders are, under the ID of each app made here.
finish() {
  trap - EXIT
  set +e
  trap '' INT TERM
  # shellcheck disable=SC2046
  kill $(jobs -p) 2>/dev/null
  pkill -f "^$work/"
  [ -z "$tls" ] || kill "$tls" 2>/dev/null
  sleep 1
  local record id app
  for app in "$work"/*/islnd.app "$work"/*/apps/*.app; do
    [ ! -d "$app" ] || "$lsregister" -u "$app" >/dev/null 2>&1
  done
  for record in "$work"/*/data/apps/*.json; do
    [ -e "$record" ] || continue
    id=com.thomasguillot.islnd.site.$(basename "$record" .json)
    # Otherwise macOS writes the settings it still holds again.
    defaults delete "$id" >/dev/null 2>&1
    rm -rf ~/Library/{WebKit,HTTPStorages,Caches,"Application Support"}/"$id" \
      ~/Library/HTTPStorages/"$id.binarycookies" ~/Library/Preferences/"$id.plist" \
      ~/Library/"Saved Application State/$id.savedState"
  done
  rm -rf "$work"
}
trap finish EXIT
trap 'exit 130' INT TERM

"$root/scripts/build-template.sh" "$work/template" --runtime "$built/islnd-runtime" >/dev/null 2>"$work/template.log" ||
  fail "$(cat "$work/template.log")"

free_port() {
  node -e 'const s = require("net").createServer().listen(0, "127.0.0.1", () => { console.log(s.address().port); s.close(); })'
}

if [[ $wanted == *" certificate "* ]]; then
  openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost \
    -keyout "$work/key.pem" -out "$work/cert.pem" 2>/dev/null
  ISLND_CHECK_TLS=$(free_port)
  export ISLND_CHECK_TLS
  node -e '
    const [key, cert, port] = process.argv.slice(1);
    const read = require("fs").readFileSync;
    require("https").createServer({ key: read(key), cert: read(cert) }, (_, answer) => answer.end("Seen")).listen(port, "127.0.0.1");
  ' "$work/key.pem" "$work/cert.pem" "$ISLND_CHECK_TLS" &
  tls=$!
fi

stand_in_list() {
  cat <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>com.thomasguillot.islnd.check</string>
  <key>CFBundleExecutable</key><string>islnd</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSUIElement</key><true/>
  <key>LSArchitecturePriority</key><array><string>arm64</string></array>
</dict>
</plist>
EOF
}

# Runs parts one after another in one app. Says "failed" in a file if one didn't pass.
run() {
  local lane=$work/$1 part log process waited ended islnd
  shift
  islnd=$lane/islnd.app/Contents/MacOS/islnd
  mkdir -p "$lane/data" "$lane/apps" "$(dirname "$islnd")"
  # Stands in for islnd, which an app starts to refresh the lists and opens for its settings.
  cat >"$islnd" <<'EOF'
#!/bin/sh
if [ -e "${0%/islnd.app/*}/data/settings-wanted" ]; then note="a note"; else note="no note"; fi
echo "parent $PPID, $note" >>"$0.opened"
echo "$@" >>"$0.calls"
EOF
  chmod +x "$islnd"
  stand_in_list >"$lane/islnd.app/Contents/Info.plist"
  export ISLND_DATA=$lane/data ISLND_APPS=$lane/apps ISLND_TEMPLATE=$work/template
  export ISLND_DOWNLOADS=$lane/downloads ISLND_PROGRAM=$islnd
  "$built/islnd-make" create --url "http://127.0.0.1:$(free_port)" --name "Islnd Check" \
    --icon "$root/assets/islnd.icns" >/dev/null || {
    touch "$work/failed"
    return
  }
  for part in "$@"; do
    log=$lane/$part.log
    [ -n "$(start_of "$part")" ] || rm -rf "$lane/data/state" "$lane/data/filters"
    rm -rf "$lane/downloads" "$islnd.calls" "$islnd.opened"
    mkdir -p "$lane/downloads"
    touch "$log"
    ISLND_CHECK=$log ISLND_CHECK_ONLY=$part \
      "$lane/apps/Islnd Check.app/Contents/MacOS/islnd-runtime" >/dev/null 2>"$log.err" &
    process=$!
    waited=0
    while kill -0 "$process" 2>/dev/null && [ "$waited" -lt "$limit" ]; do
      sleep 1
      waited=$((waited + 1))
    done
    ended="ended by itself"
    if kill -9 "$process" 2>/dev/null; then ended="stopped after $limit seconds"; fi
    wait "$process" 2>/dev/null || ended="ended with an error: $ended"
    if [ "$ended" = "ended by itself" ] && ! grep -q '^FAIL' "$log" &&
      grep -qE '^(PASS the run finished|EXPECT the app quits now)' "$log"; then
      echo "ok      $part, $(grep -c ^PASS "$log") passed"
    else
      touch "$work/failed"
      {
        echo "FAILED  $part, $(grep -c ^PASS "$log") passed, $ended"
        grep '^FAIL' "$log" || tail -2 "$log"
        tail -5 "$log.err"
      } | sed '2,$s/^/        /'
    fi
  done
}

for index in "${!lanes[@]}"; do
  # shellcheck disable=SC2046,SC2086
  set -- $(chosen ${lanes[$index]})
  [ $# -eq 0 ] || run "$index" "$@" &
done
if [ -n "$tls" ]; then disown "$tls"; fi
wait
for part in $(chosen "${alone[@]}"); do
  run "$part" "$part"
done

[ ! -e "$work/failed" ] || fail "Not everything passed."

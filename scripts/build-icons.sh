#!/bin/bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
sources="$root/packages/ui/icons"
librsvg=2.63.4 # made the committed icons

need() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "build-icons: $1 is missing. $2" >&2
    exit 1
  }
}

need iconutil "It comes with macOS."
need rsvg-convert "Install it with: brew install librsvg"

found=$(rsvg-convert --version | awk 'NR == 1 { print $NF }')
if [ "$found" != "$librsvg" ]; then
  echo "build-icons: note: the committed icons were made with librsvg $librsvg, this is $found. They may come out different." >&2
fi

# macOS clears its own temporary folder, so nothing is deleted here.
work=$(mktemp -d)

# Tile widths on Apple's icon grid. macOS draws tiles of exactly these widths
# without resampling them, so edges stay sharp.
tile_width() {
  case $1 in
    16) echo 14 ;;
    32) echo 28 ;;
    64) echo 52 ;;
    128) echo 104 ;;
    256) echo 206 ;;
    512) echo 412 ;;
    1024) echo 824 ;;
  esac
}

render() {
  local name=$1 set=$2 pixels=$3 out=$4
  local source="$sources/$name/$set.svg"
  if [ "$pixels" -le 32 ]; then
    source="$sources/$name/$set-$pixels.svg"
  fi
  [ -f "$source" ] || {
    echo "build-icons: $source is missing." >&2
    exit 1
  }
  local width offset
  width=$(awk -v t="$(tile_width "$pixels")" 'BEGIN { printf "%.4f", t * 1.24272 }')
  offset=$(awk -v p="$pixels" -v w="$width" 'BEGIN { printf "%.4f", (p - w) / 2 }')
  rsvg-convert --width="$width" --height="$width" \
    --page-width="$pixels" --page-height="$pixels" \
    --left="$offset" --top="$offset" "$source" --output "$out"
}

build() {
  local name=$1 set=$2 out="$work/icons/$3"
  local iconset="$work/$name-$set.iconset"
  mkdir -p "$iconset" "$(dirname "$out")"
  local points
  for points in 16 32 128 256 512; do
    # macOS 27 puts a gray plate behind the 16 and 32 pixel 1x entries, whatever
    # they contain. Without them it scales down the 2x entries, with no plate.
    if [ "$set" = classic ] || [ "$points" -gt 32 ]; then
      render "$name" "$set" "$points" "$iconset/icon_${points}x${points}.png"
    fi
    render "$name" "$set" $((points * 2)) "$iconset/icon_${points}x${points}@2x.png"
  done
  iconutil --convert icns --output "$out" "$iconset"
}

icons=()
for name in gmail docs; do
  icons+=("assets/presets/$name.icns" "assets/presets/$name-classic.icns")
  build "$name" default "assets/presets/$name.icns"
  build "$name" classic "assets/presets/$name-classic.icns"
done
icons+=(assets/islnd.icns assets/islnd-classic.icns)
build islnd default assets/islnd.icns
build islnd classic assets/islnd-classic.icns

for icon in "${icons[@]}"; do
  mkdir -p "$(dirname "$root/$icon")"
  cp "$work/icons/$icon" "$root/$icon"
  echo "$icon"
done

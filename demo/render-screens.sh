#!/bin/bash
# Renders saved pages at four widths into shots/.
# Each page is drawn inside a frame of the exact width, because headless Chrome opens windows at 500 px or wider.
# Stops if a page scrolls sideways.
set -euo pipefail

here="$(cd "$1" && pwd)"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
work="$(mktemp -d "$here/.render.XXXXXX")"
trap 'rm -rf "$work"' EXIT

cat > "$work/frame.html" <<'FRAME'
<!doctype html><meta charset="utf-8">
<style>html,body{margin:0}iframe{display:block;border:0;margin:0 auto}</style>
<body><script>
const q = new URLSearchParams(location.search);
const frame = document.createElement('iframe');
frame.style.width = q.get('w') + 'px';
frame.style.height = q.get('h') + 'px';
frame.src = q.get('src');
frame.onload = () => {
  const page = frame.contentDocument.documentElement;
  document.title = page.scrollWidth + ' ' + page.scrollHeight;
};
document.body.append(frame);
</script>
FRAME

run() {
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check \
    --disable-background-networking --disable-component-update --disable-sync \
    --user-data-dir="$work/profile" --allow-file-access-from-files --virtual-time-budget=4000 "$@" 2>/dev/null
}

frame_url() { # page, width, height
  local src
  src=$(python3 -I -B -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=""))' "file://$here/$1")
  echo "file://$work/frame.html?w=$2&h=$3&src=$src"
}

size_of() { # page, width -> "scrollWidth scrollHeight"
  run --window-size=2200,1200 --dump-dom "$(frame_url "$1" "$2" 400)" | sed -n 's/.*<title>\([0-9]* [0-9]*\)<\/title>.*/\1/p'
}

shot() { # page, width, out
  local size width height window
  size=$(size_of "$1" "$2"); width=${size% *}; height=${size#* }
  if [[ ! "$width" =~ ^[0-9]+$ || ! "$height" =~ ^[0-9]+$ ]]; then
    echo "FAIL $1 at $2 px could not be measured"; exit 1
  fi
  if [ "$width" -gt "$2" ]; then echo "FAIL $1 at $2 px scrolls sideways ($width px)"; exit 1; fi
  window=$(( $2 < 500 ? 500 : $2 ))
  run --force-device-scale-factor=2 --window-size="$window,$height" --screenshot="$3" "$(frame_url "$1" "$2" "$height")" >/dev/null
  if [ "$window" != "$2" ]; then sips -c $(( height * 2 )) $(( $2 * 2 )) "$3" >/dev/null; fi
  echo "$1 at $2 px: $height px tall"
}

mkdir -p "$here/shots"
renders=0
for file in "$here"/*.html; do
  test -f "$file"
  page="$(basename "$file")"
  for width in 320 390 768 1280; do
    shot "$page" "$width" "$here/shots/${page%.html}-$width.png"
    renders=$((renders + 1))
  done
done
echo "$renders renders, none scrolls sideways"

#!/usr/bin/env bash
# Renders the Microsoft Store listing art from the logo sources in assets/logo with resvg (see export-logo.sh), into
# assets/store. Sizes are Partner Center's (learn.microsoft.com/windows/apps/publish/publish-your-app/msix/
# screenshots-and-images): Xbox wants the title in the top two-thirds of poster, box and titled hero art, and no title
# on super hero or promotional square art. Branded key art (584x800) is retired for Xbox and not made.
# The logo and the images this writes are all rights reserved, not AGPL: see assets/logo/NOTICE and TRADEMARK.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LOGO="$ROOT/assets/logo"
OUT="$ROOT/assets/store"
FONTS="$ROOT/assets/app/Fonts"
command -v resvg >/dev/null || { echo "resvg not found (cargo install resvg --locked)" >&2; exit 1; }
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"

body() { sed -n '/<svg/,/<\/svg>/p' "$1" | sed '1s/.*<svg[^>]*>//; $s/<\/svg>.*//'; }
SYMBOL="$(body "$LOGO/bale-symbol.svg")"
GOLD="#E3B54B"
WORD='font-family="Inter Variable" font-weight="900"'
# The app's plate colour (manifest BackgroundColor), lit from behind the bale with a warm glow.
defs() { # glow centre x, y (0-1), radius (0-1)
  cat <<EOF
<defs>
  <radialGradient id="glow" cx="$1" cy="$2" r="$3">
    <stop offset="0" stop-color="#5a4417"/><stop offset="0.45" stop-color="#2b2213"/><stop offset="1" stop-color="#17150f"/>
  </radialGradient>
</defs>
EOF
}
# The visible bale spans x 9-91, y 15-85 of its 100-unit box: centre it on (cx, cy) at width w.
bale() { # cx, cy, visible width
  local s; s=$(echo "$3/82" | bc -l)
  printf '<g transform="translate(%s,%s) scale(%s)">%s</g>' \
    "$(echo "$1-50*$s" | bc -l)" "$(echo "$2-50*$s" | bc -l)" "$s" "$SYMBOL"
}
# "BALE" in Inter Black with the app's 0.34 em tracking, centred on cx with its baseline at y. Tracking also follows
# the last letter, so the text is shifted right by half of it to look centred.
word() { # cx, baseline y, font size
  printf '<text x="%s" y="%s" text-anchor="middle" %s font-size="%s" letter-spacing="%s" fill="%s">BALE</text>' \
    "$(echo "$1+$3*0.17" | bc -l)" "$2" "$WORD" "$3" "$(echo "$3*0.34" | bc -l)" "$GOLD"
}
art() { # name, width, height, glow cx, cy, r, content
  printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %s %s">%s<rect width="100%%" height="100%%" fill="url(#glow)"/>%s</svg>\n' \
    "$2" "$3" "$(defs "$4" "$5" "$6")" "$7" > "$WORK/$1.svg"
  resvg --use-fonts-dir "$FONTS" "$WORK/$1.svg" "$OUT/$1.png"
}

# 2:3 poster and 1:1 box art: bale over the wordmark, both in the top two-thirds.
art poster-1440x2160 1440 2160 0.5 0.33 0.55 "$(bale 720 640 760)$(word 720 1300 190)"
art box-2160x2160 2160 2160 0.5 0.36 0.5 "$(bale 1080 700 900)$(word 1080 1420 230)"
# 1:1 app tile icon: the bale alone, as the tiles show it.
art tile-300x300 300 300 0.5 0.45 0.6 "$(bale 150 146 210)"
# 16:9 titled hero art: the README lockup's arrangement, centred in the top two-thirds.
art titled-hero-1920x1080 1920 1080 0.5 0.4 0.5 "$(bale 640 430 420)$(word 1155 520 150)"
# 16:9 super hero art: no title and nothing in the bottom third; the Store lays text over the left.
art super-hero-3840x2160 3840 2160 0.7 0.4 0.42 "$(bale 2690 860 1100)"
# 1:1 featured promotional square: no title.
art promo-square-1080x1080 1080 1080 0.5 0.42 0.55 "$(bale 540 470 640)"
echo "Wrote $(ls "$OUT"/*.png | wc -l) images to assets/store."

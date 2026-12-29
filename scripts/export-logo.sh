#!/usr/bin/env bash
# Renders Bale's package images from the logo sources in assets/logo with resvg
# (https://github.com/linebender/resvg; `cargo install resvg --locked`).
#
#   scripts/export-logo.sh            writes assets/app/*.scale-*.png and *.targetsize-*.png,
#                                     and assets/logo/bale-lockup.svg (README; letters as outlines, via usvg from the same project)
#
# Sources: bale-symbol.svg (32 px and up), bale-symbol-small.svg (16-24 px), and the wordmark as the app's top bar draws
# it: "BALE" in Inter Black, letter spacing 0.34 em (CharacterSpacing="340"), from assets/app/Fonts. Tiles are transparent; the manifest's BackgroundColor (#17150f) plates them.
# The generated PNGs are committed, so CI and Windows builds do not need resvg.
# The logo and the images this writes are all rights reserved, not AGPL: see assets/logo/NOTICE and TRADEMARK.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LOGO="$ROOT/assets/logo"
OUT="$ROOT/assets/app"
FONTS="$ROOT/assets/app/Fonts"
command -v resvg >/dev/null || { echo "resvg not found (cargo install resvg --locked)" >&2; exit 1; }
command -v usvg >/dev/null || { echo "usvg not found (cargo install usvg --locked)" >&2; exit 1; }
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# The symbol's shapes, without the <svg> wrapper, to place inside lockups.
body() { sed -n '/<svg/,/<\/svg>/p' "$1" | sed '1s/.*<svg[^>]*>//; $s/<\/svg>.*//'; }
SYMBOL="$(body "$LOGO/bale-symbol.svg")"
SMALL="$(body "$LOGO/bale-symbol-small.svg")"
GOLD="#E3B54B"
WORD='font-family="Inter Variable" font-weight="900"'
# Positions below centre the visible bale (x 9-91, y 15-85 of its 100-unit box) and "BALE" measured in Inter Black with
# 0.34 em tracking (30 px: 109.8 wide, caps 22; 40 px: 146.5, caps 29; 64 px: 234.3, caps 47).

# Square symbol at a given share of the canvas (tiles leave room around it, as Windows' tile guidance does).
square() { # name, inner (0-1), body
  printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><g transform="translate(%s,%s) scale(%s)">%s</g></svg>\n' \
    "$(echo "50-50*$2" | bc -l)" "$(echo "50-50*$2" | bc -l)" "$2" "$3" > "$WORK/$1.svg"
}
square icon 1 "$SYMBOL"
square icon-small 1 "$SMALL"
square tile 0.66 "$SYMBOL"
square store 1 "$SYMBOL"
# Wide tile and splash screen: symbol and wordmark side by side (310x150 / 620x300).
cat > "$WORK/wide.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 310 150"><g transform="translate(47.1,30) scale(0.9)">$SYMBOL</g><text x="145" y="86" $WORD font-size="30" letter-spacing="10.2" fill="$GOLD">BALE</text></svg>
EOF
cat > "$WORK/splash.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 620 300"><g transform="translate(86.8,60) scale(1.8)">$SYMBOL</g><text x="282.6" y="173.5" $WORD font-size="64" letter-spacing="21.76" fill="$GOLD">BALE</text></svg>
EOF
# Large tile: symbol above the wordmark.
cat > "$WORK/large.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 310 310"><g transform="translate(70,42.5) scale(1.7)">$SYMBOL</g><text x="81.75" y="242" $WORD font-size="40" letter-spacing="13.6" fill="$GOLD">BALE</text></svg>
EOF

render() { # source, width, height, output
  resvg --use-fonts-dir "$FONTS" --width "$2" --height "$3" "$WORK/$1.svg" "$OUT/$4"
}
scales=(100 125 150 200 400)
px() { echo $(( ($1 * $2 + 50) / 100 )); }   # base size x scale %, rounded
for s in "${scales[@]}"; do
  render icon "$(px 44 "$s")" "$(px 44 "$s")" "Square44x44Logo.scale-$s.png"
  render tile "$(px 71 "$s")" "$(px 71 "$s")" "Square71x71Logo.scale-$s.png"
  render tile "$(px 150 "$s")" "$(px 150 "$s")" "Square150x150Logo.scale-$s.png"
  render large "$(px 310 "$s")" "$(px 310 "$s")" "Square310x310Logo.scale-$s.png"
  render wide "$(px 310 "$s")" "$(px 150 "$s")" "Wide310x150Logo.scale-$s.png"
  render store "$(px 50 "$s")" "$(px 50 "$s")" "StoreLogo.scale-$s.png"
  render splash "$(px 620 "$s")" "$(px 300 "$s")" "SplashScreen.scale-$s.png"
done
# App-list icon at fixed pixel sizes: the end face below 32 px, the full bale from 32 px.
for t in 16 24 32 48 256; do
  src=icon; [[ $t -lt 32 ]] && src=icon-small
  render "$src" "$t" "$t" "Square44x44Logo.targetsize-$t.png"
  render "$src" "$t" "$t" "Square44x44Logo.targetsize-${t}_altform-unplated.png"
done
# README lockup: the wide tile's layout trimmed to the artwork, letters outlined so GitHub needs no Inter.
cat > "$WORK/lockup.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="51 39 212 72"><g transform="translate(47.1,30) scale(0.9)">$SYMBOL</g><text x="145" y="86" $WORD font-size="30" letter-spacing="10.2" fill="$GOLD">BALE</text></svg>
EOF
usvg --use-fonts-dir "$FONTS" "$WORK/lockup.svg" "$LOGO/bale-lockup.svg"
echo "Wrote $(ls "$OUT"/*.scale-*.png "$OUT"/*.targetsize-*.png | wc -l) images to assets/app."

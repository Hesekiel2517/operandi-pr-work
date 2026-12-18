#!/bin/sh
# Render the icon studio's icons with Cycles (tools/icon-studio/README.md).
#
#   scripts/render-icons.sh                 every icon in tools/icon-studio/icons
#   scripts/render-icons.sh <icon.opscene>  just these
#
# Each icon is rendered straight at 16, 20, 24 and 32 px and at 2× each,
# into development/icon-studio/<slug>/, with a contact sheet at
# development/icon-studio/contact-sheet.png. Extra options go to the
# renderer: --samples <n>, --no-outline, --out <folder>.
#
#   scripts/render-icons.sh --install
#
# also copies every render into
# crates/operandi-app/assets/rendered-icons/<set>/<slug>-<pixels>.png. The
# app draws only the ones listed in crates/operandi-app/assets/
# rendered-icons/icons.txt: install first, then add an
# icon's lines there (the build needs the files to exist).
#
# Needs the Cycles libraries (scripts/build-cycles.sh once).
set -eu
cd "$(dirname "$0")/.."
CARGO_BIN="${CARGO_BIN:-cargo}"
STUDIO=tools/icon-studio/studio.opscene
OUT=development/icon-studio

INPUTS=""
OPTIONS=""
INSTALL=0
while [ $# -gt 0 ]; do
    case "$1" in
        --out) OUT=$2; shift 2 ;;
        --samples) OPTIONS="$OPTIONS --samples $2"; shift 2 ;;
        --install) INSTALL=1; shift ;;
        --*) OPTIONS="$OPTIONS $1"; shift ;;
        *) INPUTS="$INPUTS $1"; shift ;;
    esac
done
[ -n "$INPUTS" ] || INPUTS=tools/icon-studio/icons

# The same optimized, incremental profile as QA builds (bundle-dev.sh).
# The studio is its own developer-tool crate (crates/operandi-icon-studio).
"$CARGO_BIN" build --locked --profile qa -p operandi-icon-studio --features cycles
BIN=target/qa/operandi-icon-studio
rm -rf "$OUT"
# Keep the approved satin lighting and silhouettes on a full reinstall.
# The studio takes one lighting scene per invocation.
STANDARD=""
SATIN=""
for input in $INPUTS; do
    if [ -d "$input" ]; then
        set -- "$input"/*.opscene
    else
        set -- "$input"
    fi
    for scene do
        case "${scene##*/}" in
            item-list-*.opscene|copy.opscene|cut.opscene|dimensions.opscene|ground-align.opscene|item-merge.opscene|\
            item-unmerge.opscene|paste.opscene|paste-tool.opscene|protractor.opscene|quick-align.opscene|ruler.opscene|\
            curve.opscene|curve-bezier.opscene|curve-bspline.opscene|draw-patch.opscene|\
            pen.opscene|prim-arc.opscene|prim-tube.opscene|sketch.opscene|solid-sketch.opscene|topology-pen.opscene|\
            move-tool.opscene|rotate-tool.opscene|scale-tool.opscene|transform-tool.opscene|\
            prim-capsule.opscene|prim-cone.opscene|prim-cube.opscene|prim-cylinder.opscene|\
            prim-ellipsoid.opscene|prim-plane.opscene|prim-sphere.opscene|prim-torus.opscene|text.opscene)
                SATIN="$SATIN $scene" ;;
            *) STANDARD="$STANDARD $scene" ;;
        esac
    done
done
if [ -n "$SATIN" ]; then
    # shellcheck disable=SC2086
    "$BIN" render $SATIN --studio tools/icon-studio/satin-silver.opscene --out "$OUT" --no-outline $OPTIONS
    if [ -n "$STANDARD" ]; then
        mv "$OUT/contact-sheet.png" "$OUT/contact-sheet-satin.png"
    fi
fi
if [ -n "$STANDARD" ]; then
    # shellcheck disable=SC2086
    "$BIN" render $STANDARD --studio "$STUDIO" --out "$OUT" $OPTIONS
fi

[ "$INSTALL" = 1 ] || exit 0
ASSETS=crates/operandi-app/assets/rendered-icons
SLUGS=$(for d in "$OUT"/*/; do basename "$d"; done)
for set in dark-outline light-outline; do
    mkdir -p "$ASSETS/$set"
    for slug in $SLUGS; do
        from="$OUT/$slug/$set"
        if [ -d "$OUT/$slug/no-outline" ]; then from="$OUT/$slug/no-outline"; fi
        case "$slug" in
            item-list-*)
                cp "$from/$slug-14.png" "$ASSETS/$set/$slug-14.png"
                cp "$from/$slug-14@2x.png" "$ASSETS/$set/$slug-28.png" ;;
        esac
        cp "$from/$slug-16.png" "$ASSETS/$set/$slug-16.png"
        cp "$from/$slug-20.png" "$ASSETS/$set/$slug-20.png"
        cp "$from/$slug-24.png" "$ASSETS/$set/$slug-24.png"
        cp "$from/$slug-32.png" "$ASSETS/$set/$slug-32.png"
        cp "$from/$slug-20@2x.png" "$ASSETS/$set/$slug-40.png"
        cp "$from/$slug-24@2x.png" "$ASSETS/$set/$slug-48.png"
        cp "$from/$slug-32@2x.png" "$ASSETS/$set/$slug-64.png"
        cp "$from/$slug-32@4x.png" "$ASSETS/$set/$slug-128.png"
    done
done
echo "Installed $(echo $SLUGS | wc -w | tr -d ' ') rendered icons into $ASSETS"

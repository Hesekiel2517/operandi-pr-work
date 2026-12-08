#!/bin/sh
# Builds operandi-hydra, the Hydra renderer kit's helper (kits/hydra), and
# lays the kit out in development/hydra/kit/hydra, ready to run, test or
# bundle into the app.
#
#   scripts/build-hydra-helper.sh
#
# OpenUSD comes prebuilt from Blender's library pack, the same download
# scripts/build-cycles.sh makes (development/cycles/src/lib/<platform>).
# A worktree without its own download uses the main checkout's.
# OPERANDI_LIBRARY_PACK=<folder> points somewhere else. The helper shares
# the OpenUSD libraries scripts/build-usd.sh gathers (development/usd/
# install/lib), which this builds once when they're missing.
# OPERANDI_HYDRA_OUT changes the build and kit folder (default
# development/hydra), so the older-Linux container's build
# (scripts/build-release-container.sh) sits beside the normal one.
#
# The kit folder holds:
#   bin/macos-aarch64/operandi-hydra   the helper
#   usd-plugins/                       Storm's and Hio's plugin descriptions
#   materialx/libraries/               MaterialX's standard library
#   lib -> development/usd/install/lib (a link: the app bundle uses its own
#                                       Frameworks copy instead)
#
# On Linux (x86_64) the helper is bin/linux-x86_64/operandi-hydra and lib/
# is a real folder: libusd_ms.so and every library it loads in turn,
# copied from the pack (their own search path is $ORIGIN), plus OpenUSD's
# plugin descriptions in lib/usd. Nothing comes from Operandi's GPL USD
# bridge.
#
# On Windows (x64, from Git Bash, with Visual Studio's C++ build tools) the
# helper is bin/windows-x86_64/operandi-hydra.exe, with usd_ms.dll and
# every DLL it loads in turn beside it (Windows finds DLLs next to the
# program), copied from the pack by scripts/gather-cycles-libs.py, and
# OpenUSD's plugin descriptions in usd/ there too.
set -eu
cd "$(dirname "$0")/.."
HERE="$PWD"
# Git Bash on Windows: CMake needs C:/... paths, not /c/...
command -v cygpath >/dev/null 2>&1 && HERE="$(cygpath -m "$PWD")"
case "$(uname)" in
    Darwin)
        PLATFORM=macos_$(uname -m | sed 's/x86_64/x64/')
        KIT_PLATFORM=macos-$(uname -m | sed 's/arm64/aarch64/')
        ;;
    Linux)
        [ "$(uname -m)" = x86_64 ] || { echo "build-hydra-helper.sh: Linux needs x86_64 (Blender's pack)"; exit 1; }
        PLATFORM=linux_x64
        KIT_PLATFORM=linux-x86_64
        ;;
    MINGW* | MSYS* | CYGWIN*)
        PLATFORM=windows_x64
        KIT_PLATFORM=windows-x86_64
        if ! command -v cmake >/dev/null 2>&1; then
            # Visual Studio Build Tools ship CMake but don't put it on the PATH.
            VSWHERE="/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe"
            if [ -x "$VSWHERE" ]; then
                VS="$(cygpath -u "$("$VSWHERE" -latest -products '*' -property installationPath | tr -d '\r')")"
                PATH="$VS/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin:$PATH"
            fi
        fi
        ;;
    *) echo "build-hydra-helper.sh supports macOS, Linux and Windows"; exit 1 ;;
esac

PACK="${OPERANDI_LIBRARY_PACK:-}"
if [ -z "$PACK" ]; then
    for root in "$PWD" "$(cd "$(git rev-parse --git-common-dir)/.." && pwd)"; do
        if [ -d "$root/development/cycles/src/lib/$PLATFORM/usd" ]; then
            PACK="$root/development/cycles/src/lib/$PLATFORM"
            break
        fi
    done
fi
[ -n "$PACK" ] && [ -d "$PACK/usd" ] || {
    echo "Blender's library pack wasn't found: run scripts/build-cycles.sh once, or set OPERANDI_LIBRARY_PACK"
    exit 1
}
if [ "$(uname)" = Darwin ]; then
    [ -f development/usd/install/lib/libusd_ms.dylib ] || scripts/build-usd.sh
fi

ROOT="$HERE/${OPERANDI_HYDRA_OUT:-development/hydra}"
BUILD="$ROOT/build"
KIT="$ROOT/kit/hydra"
GENERATOR=""
command -v ninja >/dev/null 2>&1 && GENERATOR="-G Ninja"
# On Windows, Ninja only finds the compiler inside a Visual Studio developer
# prompt; otherwise CMake's default Visual Studio generator finds it itself.
[ "$KIT_PLATFORM" = windows-x86_64 ] && [ -z "${VCINSTALLDIR:-}" ] && GENERATOR=""
case "$KIT_PLATFORM" in windows-*) PACK="$(cygpath -m "$PACK")" ;; esac
# shellcheck disable=SC2086
cmake -S kits/hydra/helper -B "$BUILD" $GENERATOR \
    -DCMAKE_BUILD_TYPE=Release \
    -DLIBRARY_PACK="$PACK"
cmake --build "$BUILD" --config Release --target operandi-hydra

rm -rf "$KIT"
mkdir -p "$KIT/bin/$KIT_PLATFORM" "$KIT/materialx"
if [ "$KIT_PLATFORM" = windows-x86_64 ]; then
    # Visual Studio's generator builds into Release/; Ninja into the folder.
    EXE="$BUILD/Release/operandi-hydra.exe"
    [ -f "$EXE" ] || EXE="$BUILD/operandi-hydra.exe"
    BIN="$KIT/bin/$KIT_PLATFORM"
    cp "$EXE" "$BIN/operandi-hydra.exe"
    # usd_ms.dll and what it loads in turn (MaterialX, OpenImageIO, TBB,
    # Python's DLL...), found in the pack. System DLLs (KERNEL32, OpenGL,
    # the C runtime...) stay the system's.
    PYTHON=python3
    "$PYTHON" -c "" >/dev/null 2>&1 || PYTHON=python
    "$PYTHON" scripts/gather-cycles-libs.py "$BIN/operandi-hydra.exe" "$PACK" "$BIN"
    # OpenUSD's own plugin descriptions (file formats, schemas): usd_ms
    # finds them in usd/ next to itself.
    cp -R "$PACK/usd/lib/usd" "$BIN/usd"
    cp -R "$PACK/usd/plugin/usd" "$KIT/usd-plugins"
    cp -R "$PACK/materialx/libraries" "$KIT/materialx/libraries"
elif [ "$(uname)" = Darwin ]; then
    cp "$BUILD/operandi-hydra" "$KIT/bin/$KIT_PLATFORM/operandi-hydra"
    # The build folder's search paths point into the pack; the kit's own say
    # "the app's Frameworks" or "lib/ beside bin/".
    for rpath in $(otool -l "$KIT/bin/$KIT_PLATFORM/operandi-hydra" | awk '/LC_RPATH/{getline; getline; print $2}'); do
        install_name_tool -delete_rpath "$rpath" "$KIT/bin/$KIT_PLATFORM/operandi-hydra" 2>/dev/null || true
    done
    install_name_tool -add_rpath "@executable_path/../../../../../Frameworks" "$KIT/bin/$KIT_PLATFORM/operandi-hydra"
    install_name_tool -add_rpath "@executable_path/../../lib" "$KIT/bin/$KIT_PLATFORM/operandi-hydra"
    strip -x "$KIT/bin/$KIT_PLATFORM/operandi-hydra"
    codesign --force --sign - "$KIT/bin/$KIT_PLATFORM/operandi-hydra" 2>/dev/null || true
    cp -R "$PACK/usd/plugin/usd" "$KIT/usd-plugins"
    cp -R "$PACK/materialx/libraries" "$KIT/materialx/libraries"
    ln -s "$HERE/development/usd/install/lib" "$KIT/lib"
else
    cp "$BUILD/operandi-hydra" "$KIT/bin/$KIT_PLATFORM/operandi-hydra"
    # The kit's own search path only: lib/ beside bin/.
    patchelf --set-rpath '$ORIGIN/../../lib' "$KIT/bin/$KIT_PLATFORM/operandi-hydra" 2>/dev/null ||
        { echo "patchelf is needed (e.g. apt install patchelf)"; exit 1; }
    strip --strip-unneeded "$KIT/bin/$KIT_PLATFORM/operandi-hydra"
    # libusd_ms and what it loads in turn, found in the pack. System
    # libraries (libc, libGL, libX11, libvulkan...) stay the system's.
    mkdir -p "$KIT/lib"
    SEARCH=$(find "$PACK" -name '*.so*' -path '*/lib/*' -exec dirname {} \; | sort -u | tr '\n' ':')
    pending="$PACK/usd/lib/libusd_ms.so"
    cp -L "$pending" "$KIT/lib/"
    pending="$KIT/lib/libusd_ms.so"
    while [ -n "$pending" ]; do
        next=""
        for lib in $pending; do
            for dep in $(LD_LIBRARY_PATH="$SEARCH" ldd "$lib" | awk -v pack="$PACK" 'index($3, pack) == 1 {print $1 "=" $3}'); do
                name=${dep%%=*}
                [ -e "$KIT/lib/$name" ] && continue
                cp -L "${dep#*=}" "$KIT/lib/$name"
                next="$next $KIT/lib/$name"
            done
        done
        pending="$next"
    done
    # Every copy finds its neighbours, whatever search path it was built with.
    for lib in "$KIT"/lib/*.so*; do
        chmod u+w "$lib"
        patchelf --set-rpath '$ORIGIN' "$lib"
    done
    strip --strip-unneeded "$KIT"/lib/*.so* 2>/dev/null || true
    # OpenUSD's own plugin descriptions (file formats, schemas): libusd_ms
    # finds them in usd/ next to itself.
    cp -R "$PACK/usd/lib/usd" "$KIT/lib/usd"
    cp -R "$PACK/usd/plugin/usd" "$KIT/usd-plugins"
    cp -R "$PACK/materialx/libraries" "$KIT/materialx/libraries"
fi
[ -f kits/hydra/kit.toml ] && cp kits/hydra/kit.toml "$KIT/kit.toml"
cp kits/hydra/LICENSE "$KIT/LICENSE"
echo "Built $KIT"

#!/bin/sh
# Fetches the CPython that Python scripting embeds and the app bundle
# carries (docs/DEPENDENCIES.md, "Python scripting"): a relocatable
# "install_only" build from python-build-standalone, pinned and checked
# below, unpacked into development/python/python
# (git-ignored).
#
# Afterwards build with it:
#   PYO3_CONFIG_FILE=$PWD/development/python/pyo3-config.txt \
#   OPERANDI_PYTHON_BUILD_HOME=$PWD/development/python/python \
#   cargo build -p operandi-app --features python
# On Windows use cygpath -am for these paths before passing them to Cargo.
# The release and QA build scripts set these variables themselves.
#
# On macOS, the library's install name is set to its absolute path here, so
# development builds and tests find it where it is; the app bundle copies
# it into Contents/Frameworks and points the binary there
# (scripts/macos-app-bundle.sh).
set -eu
cd "$(dirname "$0")/.."
# The pinned release: python-build-standalone tag and CPython version.
PBS_TAG="${OPERANDI_PBS_TAG:-20261110}"
PY_VERSION="${OPERANDI_PY_VERSION:-3.13.18}"
case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) TRIPLE=aarch64-apple-darwin ;;
    Darwin-x86_64) TRIPLE=x86_64-apple-darwin ;;
    Linux-x86_64) TRIPLE=x86_64-unknown-linux-gnu ;;
    Linux-aarch64) TRIPLE=aarch64-unknown-linux-gnu ;;
    MINGW*-x86_64 | MSYS*-x86_64 | CYGWIN*-x86_64) TRIPLE=x86_64-pc-windows-msvc ;;
    *) echo "fetch-python: no pinned build for $(uname -s) $(uname -m)" >&2; exit 1 ;;
esac
NAME="cpython-$PY_VERSION+$PBS_TAG-$TRIPLE-install_only.tar.gz"
BASE="https://github.com/astral-sh/python-build-standalone/releases/download/$PBS_TAG"
DEST=development/python
mkdir -p "$DEST"
# The default archives' digests are from the 20261110 release's SHA256SUMS.
# Verify cached tarballs too, without contacting GitHub.
case "$NAME" in
    cpython-3.13.18+20261110-aarch64-apple-darwin-install_only.tar.gz)
        WANT=1afd3983237c2a10277345f235be730e9cb49a123e0574ed252dbf3a841a24e4 ;;
    cpython-3.13.18+20261110-x86_64-apple-darwin-install_only.tar.gz)
        WANT=a46bcdeecd28ba253522b321dcb3806da1b0ff581479fc1d27e9613e3ac44764 ;;
    cpython-3.13.18+20261110-x86_64-unknown-linux-gnu-install_only.tar.gz)
        WANT=50c774f6674740739f791c05a9177ed03e2fe02abebda9bca3512eb7309b37cc ;;
    cpython-3.13.18+20261110-aarch64-unknown-linux-gnu-install_only.tar.gz)
        WANT=d25a65036d5e149db902fa52ad65878d0c00e9301360ec197832f99063087e9e ;;
    cpython-3.13.18+20261110-x86_64-pc-windows-msvc-install_only.tar.gz)
        WANT=7e93813bd362c6413f30788b248590e2f169df2d17dcac81aafbcc7a6eeb542c ;;
    *)
        curl --fail --location --proto '=https' -o "$DEST/SHA256SUMS" "$BASE/SHA256SUMS"
        WANT=$(awk -v name="$NAME" '$2 == name {print $1}' "$DEST/SHA256SUMS") ;;
esac
ARCHIVE="$DEST/$NAME"
DOWNLOAD="$ARCHIVE"
if [ ! -f "$ARCHIVE" ]; then
    DOWNLOAD="$ARCHIVE.part"
    curl --fail --location --proto '=https' -o "$DOWNLOAD" "$BASE/$NAME"
fi
if command -v sha256sum >/dev/null 2>&1; then
    HASH=$(sha256sum "$DOWNLOAD")
else
    HASH=$(shasum -a 256 "$DOWNLOAD")
fi
GOT=${HASH%% *}
if [ -z "$WANT" ] || [ "$WANT" != "$GOT" ]; then
    echo "fetch-python: checksum mismatch for $NAME (want ${WANT:-none}, got $GOT)" >&2
    exit 1
fi
[ "$DOWNLOAD" = "$ARCHIVE" ] || mv "$DOWNLOAD" "$ARCHIVE"
rm -f "$DEST/RELEASE" "$DEST/pyo3-config.txt"
rm -rf "$DEST/python"
tar -xzf "$ARCHIVE" -C "$DEST"
PY="$(cd "$DEST/python" && pwd -P)"
case "$TRIPLE" in
    *-windows-msvc) PY_EXE="$PY/python.exe" ;;
    *) PY_EXE="$PY/bin/python3" ;;
esac
VERSION=$("$PY_EXE" -IB -c 'import platform; print(platform.python_version())')
VERSION=$(printf '%s' "$VERSION" | tr -d '\r')
[ "$VERSION" = "$PY_VERSION" ] || { echo "fetch-python: expected Python $PY_VERSION, got $VERSION" >&2; exit 1; }
MINOR=${VERSION%.*}
LIB_NAME=python$MINOR
LIB_DIR="$PY/lib"
CONFIG_EXE="$PY_EXE"
case "$TRIPLE" in
    *-windows-msvc)
        LIB_NAME=python$(printf '%s' "$MINOR" | tr -d '.')
        [ -s "$PY/libs/$LIB_NAME.lib" ] || { echo "fetch-python: missing libs/$LIB_NAME.lib" >&2; exit 1; }
        LIB_DIR=$(cygpath -am "$PY/libs")
        CONFIG_EXE=$(cygpath -am "$PY_EXE")
        ;;
esac
if [ "$(uname -s)" = Darwin ]; then
    LIB="$PY/lib/libpython$MINOR.dylib"
    install_name_tool -id "$LIB" "$LIB"
    codesign --force --sign - "$LIB"
fi
# PyO3's build config: the standalone build's own sysconfig names the
# folder it was built in (/install/lib), so point PyO3 at this copy.
cat > "$DEST/pyo3-config.txt" <<CONFIG
implementation=CPython
version=$MINOR
shared=true
abi3=false
lib_name=$LIB_NAME
lib_dir=$LIB_DIR
executable=$CONFIG_EXE
pointer_width=64
build_flags=
suppress_build_script_link_lines=false
CONFIG
printf '%s\n%s\n' "$NAME" "$WANT" > "$DEST/RELEASE"
echo "Python $VERSION in $PY"

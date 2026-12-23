#!/bin/sh
# Builds what the NeDO kit needs on this computer, before
# scripts/package-kit.sh zips it (one package per platform):
#
#   bin/<os>-<arch>/libnedo_core_<arch>.<ext>   the solver's C kernel
#   bin/python/cp313/numpy/                     NumPy for Operandi's Python
#
# The kernel is optional (without it the kit solves in NumPy, about ten
# times slower); NumPy is not. Needs a C compiler (Xcode Command Line Tools
# on macOS, gcc on Linux, MinGW-w64 gcc on Windows) and python3 with pip
# to fetch the NumPy wheel.
#
#   NEDO_PY=3.13       the Python of the Operandi it is for (fetch-python.sh)
#   NEDO_NUMPY=2.3.5   the NumPy release
set -eu
cd "$(dirname "$0")"
PY="${NEDO_PY:-3.13}"
NUMPY="${NEDO_NUMPY:-2.3.5}"
TAG="cp$(echo "$PY" | tr -d .)"
SRC=python/nedo/core/native/nedo_core.c

case "$(uname -s)" in
    Darwin) OS=macos; EXT=dylib ;;
    Linux) OS=linux; EXT=so ;;
    MINGW*|MSYS*|CYGWIN*) OS=windows; EXT=dll ;;
    *) echo "build-kit: no build for $(uname -s)" >&2; exit 1 ;;
esac
case "$(uname -m)" in
    arm64|aarch64) ARCH=aarch64 ;;
    x86_64|amd64|AMD64) ARCH=x86_64 ;;
    *) echo "build-kit: no build for $(uname -m)" >&2; exit 1 ;;
esac
BIN="bin/$OS-$ARCH"
LIB="$BIN/libnedo_core_$ARCH.$EXT"
mkdir -p "$BIN"

case "$OS" in
    macos)
        # Accelerate (BLAS) and GCD threads; no OpenMP.
        clang -O3 -ffast-math -fblocks -shared -fPIC "$SRC" -o "$LIB" -framework Accelerate -lm ;;
    linux)
        cc -O3 -ffast-math -fopenmp -shared -fPIC "$SRC" -o "$LIB" -lm \
            || cc -O3 -ffast-math -shared -fPIC "$SRC" -o "$LIB" -lm ;;
    windows)
        gcc -O3 -ffast-math -fopenmp -shared -static "$SRC" -o "$LIB"
        # The AVX2 build, picked when the processor has it.
        gcc -O3 -ffast-math -mavx2 -mfma -fopenmp -shared -static "$SRC" -o "$BIN/libnedo_core_${ARCH}_avx2.dll" ;;
esac
echo "build-kit: $LIB"

case "$OS-$ARCH" in
    macos-aarch64) PLAT=macosx_14_0_arm64 ;;
    linux-x86_64) PLAT=manylinux_2_28_x86_64 ;;
    windows-x86_64) PLAT=win_amd64 ;;
    *) echo "build-kit: no NumPy wheel for $OS-$ARCH" >&2; exit 1 ;;
esac
WHEELS=$(mktemp -d)
trap 'rm -rf "$WHEELS"' EXIT
python3 -m pip download "numpy==$NUMPY" --only-binary=:all: --no-deps \
    --python-version "$PY" --platform "$PLAT" -d "$WHEELS" >/dev/null
VENDOR="bin/python/$TAG"
rm -rf "$VENDOR"
mkdir -p "$VENDOR"
python3 -I -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' \
    "$(ls "$WHEELS"/numpy-*.whl)" "$VENDOR"
echo "build-kit: NumPy $NUMPY in $VENDOR"
# Bytecode from running the tests here isn't part of the kit.
find python tests -name __pycache__ -type d -prune -exec rm -rf {} +

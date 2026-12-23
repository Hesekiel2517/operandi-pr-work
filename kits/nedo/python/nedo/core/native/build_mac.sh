#!/bin/sh
# Build the NeDO kernel for macOS (Apple Silicon or Intel). Needs Xcode Command Line Tools:
#   xcode-select --install
# Uses Apple Accelerate (BLAS) + GCD for threads. No OpenMP needed.
cd "$(dirname "$0")"
ARCH=$(uname -m)
clang -O3 -ffast-math -fblocks -shared -fPIC nedo_core.c -o "libnedo_core_${ARCH}.dylib" \
      -framework Accelerate -lm && echo "Built libnedo_core_${ARCH}.dylib"

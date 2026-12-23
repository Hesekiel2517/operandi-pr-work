#!/bin/sh
# Build the NeDO kernel for Linux. Needs gcc (or clang) with OpenMP, e.g.
#   Rocky/RHEL: sudo dnf install gcc      Ubuntu: sudo apt install build-essential
cd "$(dirname "$0")"
ARCH=$(uname -m)
cc -O3 -ffast-math -fopenmp -shared -fPIC nedo_core.c -o "libnedo_core_${ARCH}.so" -lm \
  && echo "Built libnedo_core_${ARCH}.so (OpenMP)" \
  || { cc -O3 -ffast-math -shared -fPIC nedo_core.c -o "libnedo_core_${ARCH}.so" -lm && echo "Built single-threaded libnedo_core_${ARCH}.so"; }

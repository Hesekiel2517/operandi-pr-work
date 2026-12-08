#!/bin/sh
set -eu
test -n "${OPERANDI_HUGE_MATERIALS_FILE:?Set to the private OBJ on this machine}"
export CARGO_BUILD_BUILD_DIR="$PWD/development/compile"
export OPERANDI_HUGE_SLIDER_DRAG=1 OPERANDI_HUGE_ONLY=materials
export OPERANDI_HUGE_OUT="$PWD/development/${1:-slider-baseline}"
# Scale only reduces the unused generated OBJ in the stage 0 setup.
scripts/huge-scene-test.sh --scenes b --scale .001 --repeat "${2:-1}"
python3 development/timing/check-budget.py "$OPERANDI_HUGE_OUT/b-1.log"

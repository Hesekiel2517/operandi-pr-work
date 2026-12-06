#!/usr/bin/env python3
"""Huge-scene limits may only go down (guardrails G3, Jason 2026-12-06).

Compares crates/operandi-app/src/tools/huge_scene_limits.txt with the same
file at --base. A limit that went up or disappeared fails the check, naming
it; new limits and lower ones pass. A limit goes up only with Jason's OK:
the pull request then carries the "raise-limits" label (--allow-raise).

    python3 scripts/huge-scene-limits-check.py --base origin/main
"""
import argparse
import subprocess
import sys

PATH = "crates/operandi-app/src/tools/huge_scene_limits.txt"


def parse(text):
    limits = {}
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        fields = line.split()
        if len(fields) != 5:
            sys.exit(f"{PATH}: a line needs five fields: {line!r}")
        limits[tuple(fields[:4])] = float(fields[4])
    return limits


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--base", required=True)
    p.add_argument("--allow-raise", action="store_true")
    args = p.parse_args()
    shown = subprocess.run(
        ["git", "show", f"{args.base}:{PATH}"], capture_output=True, text=True
    )
    before = parse(shown.stdout) if shown.returncode == 0 else {}
    with open(PATH, encoding="utf-8") as f:
        after = parse(f.read())
    problems = []
    for key, most in sorted(before.items()):
        name = " ".join(key)
        if key not in after:
            problems.append(f"{name}: removed (was {most})")
        elif after[key] > most:
            problems.append(f"{name}: raised from {most} to {after[key]}")
    if problems and not args.allow_raise:
        print("Huge-scene limits may only go down (docs/HUGE_SCENE_TEST.md):")
        for line in problems:
            print(f"  {line}")
        print('Raising one needs Jason\'s OK and the "raise-limits" label.')
        return 1
    for line in problems:
        print(f"allowed by the raise-limits label: {line}")
    print(f"huge-scene limits: {len(after)} limits, none raised without OK.")
    return 0


if __name__ == "__main__":
    sys.exit(main())

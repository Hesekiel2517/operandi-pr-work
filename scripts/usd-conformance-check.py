#!/usr/bin/env python3
"""Checks USD files the way other tools will see them (issue #226).

    python3 scripts/usd-conformance-check.py fixtures/usd/conformance/*.usda

Needs OpenUSD's Python (`pip install usd-core`). For each file it runs:

1. OpenUSD's validation framework (the validators `usdchecker` runs; the
   USDZ packaging rules only for .usdz files);
2. the older UsdUtils.ComplianceChecker (what `usdchecker` ran before the
   validation framework), when this OpenUSD still has it;
3. Operandi's extent rule: every Boundable prim has an authored `extent`
   that matches the one OpenUSD computes, at every time sample.

Errors fail (exit 1); warnings are listed. Cloud CI runs this over the
committed sample exports in fixtures/usd/conformance (docs/USD_CONFORMANCE.md);
the Mac's `cargo test -p operandi-usd --features usd conformance` runs the
same validators through Operandi's own bridge.
"""
import sys

from pxr import Gf, Sdr, Usd, UsdGeom, UsdUtils, UsdValidation

# pip's usd-core is built without MaterialX, so its shader registry
# doesn't know MaterialX's ND_ nodes and ShaderSdrCompliance would fail
# every MaterialX shader. Then those findings are listed, not failed; the
# Mac's conformance test checks them with an OpenUSD that has MaterialX.
HAS_MATERIALX = Sdr.Registry().GetShaderNodeByIdentifier("ND_image_color3") is not None


def framework(path, stage):
    usdz = path.lower().endswith(".usdz")
    registry = UsdValidation.ValidationRegistry()
    chosen = [
        m.name
        for m in registry.GetAllValidatorMetadata()
        if not m.isSuite and (usdz or "UsdzValidators" not in m.GetKeywords())
    ]
    context = UsdValidation.ValidationContext(registry.GetOrLoadValidatorsByName(chosen))
    errors, warnings = [], []
    for e in context.Validate(stage):
        if e.HasNoError():
            continue
        name = e.GetValidator().GetMetadata().name if e.GetValidator() else "?"
        text = f"[{name}] {e.GetMessage()}"
        materialx_unknown = (
            not HAS_MATERIALX
            and name.endswith("ShaderSdrCompliance")
            and "'ND_" in e.GetMessage()
        )
        if materialx_unknown:
            warnings.append(f"{text} (skipped: this OpenUSD has no MaterialX)")
        elif e.GetType() == UsdValidation.ValidationErrorType.Error:
            errors.append(text)
        elif e.GetType() == UsdValidation.ValidationErrorType.Warn:
            warnings.append(text)
    return errors, warnings


def compliance(path):
    # Gone from recent OpenUSD, where the validation framework replaced it.
    if not hasattr(UsdUtils, "ComplianceChecker"):
        return [], []
    checker = UsdUtils.ComplianceChecker(
        arkit=False, skipARKitRootLayerCheck=False, rootPackageOnly=False,
        skipVariants=False, verbose=False)
    checker.CheckCompliance(path)
    errors = [f"[ComplianceChecker] {e}" for e in checker.GetErrors()]
    errors += [f"[ComplianceChecker] {e}" for e in checker.GetFailedChecks()]
    warnings = [f"[ComplianceChecker] {w}" for w in checker.GetWarnings()]
    return errors, warnings


def close(a, b):
    return all(Gf.IsClose(a[i][j], b[i][j], 1e-4 * max(1.0, abs(b[i][j])))
               for i in range(2) for j in range(3))


def extents(stage):
    """Every Boundable prim has an authored extent matching OpenUSD's own."""
    errors = []
    for prim in stage.Traverse(Usd.TraverseInstanceProxies(Usd.PrimAllPrimsPredicate)):
        if not prim.IsA(UsdGeom.Boundable) or prim.IsInPrototype():
            continue
        attr = UsdGeom.Boundable(prim).GetExtentAttr()
        if not attr.HasAuthoredValue():
            errors.append(f"[extent] {prim.GetPath()} ({prim.GetTypeName()}) has no extent")
            continue
        times = attr.GetTimeSamples() or [Usd.TimeCode.Default()]
        for t in times:
            have = attr.Get(t)
            want = UsdGeom.Boundable.ComputeExtentFromPlugins(UsdGeom.Boundable(prim), t)
            if want is not None and not close(have, want):
                errors.append(f"[extent] {prim.GetPath()} at {t}: {list(have)} but OpenUSD computes {list(want)}")
    return errors


def main(paths):
    failed = False
    for path in paths:
        stage = Usd.Stage.Open(path)
        if not stage:
            print(f"{path}: error: OpenUSD can't open it")
            failed = True
            continue
        errors, warnings = framework(path, stage)
        e2, w2 = compliance(path)
        errors += e2 + extents(stage)
        warnings += w2
        for w in warnings:
            print(f"{path}: warning: {w}")
        for e in errors:
            print(f"{path}: error: {e}")
        failed = failed or bool(errors)
        print(f"{path}: {len(errors)} error(s), {len(warnings)} warning(s)")
    print(f"OpenUSD {'.'.join(map(str, Usd.GetVersion()))}")
    return 1 if failed else 0


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(2)
    sys.exit(main(sys.argv[1:]))

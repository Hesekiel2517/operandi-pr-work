"""Opens USD files in Blender and compares what it builds with the files
(issue #226, docs/USD_CONFORMANCE.md).

    Blender -b --factory-startup -P scripts/usd-conformance-blender.py -- fixtures/usd/conformance/*.usda

For each file it lists, from the USD itself (Blender's own OpenUSD): every
visible mesh, curves, camera, light, point instancer, skeleton and native
instance with its world position, and the materials bound to each mesh;
then imports the file with Blender's default USD options (into a scene
with a World, as Blender starts) and checks Blender made an object of the
matching type at each position, the same materials, image textures where
the USD has them, a World for a dome light, and animation where the file
is animated. Prints one line per check; exits 1 when one fails.
"""
import sys
from collections import Counter

import bpy
from pxr import Usd, UsdGeom, UsdLux, UsdShade

BLENDER_TYPE = {
    "Mesh": "MESH",
    "BasisCurves": "CURVES",
    "NurbsCurves": "CURVES",
    "Camera": "CAMERA",
    "PointInstancer": "POINTCLOUD",
    "Skeleton": "ARMATURE",
}


def position(stage, cache, prim):
    """The prim's world position in Blender's Z-up axes, rounded."""
    t = cache.GetLocalToWorldTransform(prim).ExtractTranslation()
    scale = UsdGeom.GetStageMetersPerUnit(stage)
    x, y, z = (v * scale for v in t)
    if UsdGeom.GetStageUpAxis(stage) == UsdGeom.Tokens.y:
        x, y, z = x, -z, y
    return tuple(round(v + 0.0, 3) + 0.0 for v in (x, y, z))


def expected(path):
    stage = Usd.Stage.Open(path)
    # Where Blender's import leaves the scene: the first frame.
    time = Usd.TimeCode(stage.GetStartTimeCode()) if stage.HasAuthoredTimeCodeRange() else Usd.TimeCode.Default()
    cache = UsdGeom.XformCache(time)
    objects, materials, textured, dome = [], {}, set(), False
    for prim in stage.Traverse():
        if UsdGeom.Imageable(prim) and UsdGeom.Imageable(prim).ComputeVisibility() == "invisible":
            continue
        kind = prim.GetTypeName()
        if prim.IsInstance():
            objects.append(("COLLECTION", position(stage, cache, prim)))
            continue
        if kind == "DomeLight":
            dome = True
            continue
        if prim.HasAPI(UsdLux.LightAPI) and prim.IsA(UsdGeom.Xformable) and kind not in BLENDER_TYPE:
            objects.append(("LIGHT", position(stage, cache, prim)))
            continue
        if kind in BLENDER_TYPE:
            objects.append((BLENDER_TYPE[kind], position(stage, cache, prim)))
        if kind == "Mesh":
            names = set()
            for p in [prim] + [c for c in prim.GetChildren() if c.GetTypeName() == "GeomSubset"]:
                m, _ = UsdShade.MaterialBindingAPI(p).ComputeBoundMaterial()
                if m:
                    names.add(m.GetPrim().GetName())
                    if any(
                        s.GetPrim().GetAttribute("info:id").Get() in ("UsdUVTexture", "ND_image_color3")
                        for s in [UsdShade.Shader(d) for d in Usd.PrimRange(m.GetPrim())]
                        if s
                    ):
                        textured.add(m.GetPrim().GetName())
            materials[position(stage, cache, prim)] = names
    animated = stage.HasAuthoredTimeCodeRange()
    return objects, materials, textured, dome, animated


def imported(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.world = bpy.data.worlds.new("World")
    bpy.ops.wm.usd_import(filepath=path)
    bpy.context.scene.frame_set(bpy.context.scene.frame_start)
    prototypes = {o.instance_collection for o in bpy.data.objects if o.instance_collection}
    objects, materials, textured = [], {}, set()
    for o in bpy.data.objects:
        t = tuple(round(v + 0.0, 3) + 0.0 for v in o.matrix_world.translation)
        if o.type == "EMPTY" and o.instance_type == "COLLECTION":
            # Blender nests the instance's own empty inside the prim's.
            if o.parent is None or o.parent.instance_type != "COLLECTION":
                objects.append(("COLLECTION", t))
        elif o.type in ("MESH", "CURVES", "CAMERA", "LIGHT", "POINTCLOUD", "ARMATURE"):
            # Instance prototypes: objects in collections that only
            # collection instances show.
            if o.users_collection and all(c in prototypes for c in o.users_collection):
                continue
            objects.append((o.type, t))
        if o.type == "MESH":
            materials.setdefault(t, set()).update(m.name for m in o.data.materials if m)
            for m in o.data.materials:
                if m and m.node_tree and any(n.bl_idname == "ShaderNodeTexImage" and n.image for n in m.node_tree.nodes):
                    textured.add(m.name)
    world = bpy.context.scene.world
    dome = bool(world and world.node_tree and any(n.bl_idname == "ShaderNodeTexEnvironment" for n in world.node_tree.nodes))
    animated = any(
        (o.animation_data and o.animation_data.action) or any(c.type == "TRANSFORM_CACHE" for c in o.constraints)
        for o in bpy.data.objects
    ) or any(o.type == "ARMATURE" and o.animation_data for o in bpy.data.objects)
    return objects, materials, textured, dome, animated


def main(paths):
    failed = False
    for path in paths:
        name = path.rsplit("/", 1)[-1]
        e_obj, e_mat, e_tex, e_dome, e_anim = expected(path)
        b_obj, b_mat, b_tex, b_dome, b_anim = imported(path)
        missing = Counter(e_obj) - Counter(b_obj)
        extra = Counter(b_obj) - Counter(e_obj)
        checks = [
            ("objects (type and place)", not missing and not extra,
             f"missing {dict(missing)}; extra {dict(extra)}"),
            ("materials", all(b_mat.get(p, set()) >= m for p, m in e_mat.items()),
             f"USD {e_mat}; Blender {b_mat}"),
            ("image textures", e_tex <= b_tex, f"USD {sorted(e_tex)}; Blender {sorted(b_tex)}"),
            ("dome light as World", e_dome == b_dome, f"USD {e_dome}; Blender {b_dome}"),
            ("animation", e_anim == b_anim, f"USD {e_anim}; Blender {b_anim}"),
        ]
        print(f"{name}: {len(e_obj)} object(s) in the USD, {len(b_obj)} in Blender")
        for label, ok, detail in checks:
            print(f"  {'ok  ' if ok else 'FAIL'} {label}" + ("" if ok else f": {detail}"))
            failed = failed or not ok
    print(f"Blender {bpy.app.version_string}, OpenUSD {'.'.join(map(str, Usd.GetVersion()))}")
    return 1 if failed else 0


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if not args:
        print(__doc__)
        sys.exit(2)
    sys.exit(main(args))

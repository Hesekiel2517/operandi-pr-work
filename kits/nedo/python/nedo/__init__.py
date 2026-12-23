"""NeDO cloth for Operandi: the kit's Python part (kit API 2).

Operandi's own code for the kit (GPL-3.0-or-later). The solver in `core/`
comes from nedo-blender (GPL-3.0-or-later), which ports NeDO (Apache-2.0);
see the kit's NOTICE.md.

Commands (kit.toml [[python.command]]) read the NeDO panel themselves, so
the panel's buttons need no arguments.
"""
from __future__ import annotations

import os
import sys

_KIT = {"folder": None}
PANEL = "nedo.main"
CACHE_OP = "nedo.cache.item"


def _vendor():
    """NumPy comes with the kit (bin/python/<python tag>, put there by the
    kit's build-kit.sh: bin/ keeps the dot folders a wheel may have)."""
    kit = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    path = os.path.join(kit, "bin", "python", "cp%d%d" % sys.version_info[:2])
    if os.path.isdir(path) and path not in sys.path:
        sys.path.insert(0, path)


_vendor()


def start(kit):
    _KIT["folder"] = kit.folder
    try:
        import numpy  # noqa: F401
    except ImportError:
        _status("NumPy is missing: this kit build has no bin/python (run build-kit.sh)")
        return
    from .core.native_bridge import get_native_backend
    native = get_native_backend()
    _status("Ready (%s)" % ("native kernel" if native is not None else "NumPy solver"))


def stop():
    from . import cache
    cache.forget()


# -- panel -------------------------------------------------------------------

def _status(text):
    import operandi
    try:
        operandi.panel_set(PANEL, "status", text)
    except Exception:
        print("[NeDO] " + text)


def _panel():
    import operandi
    return operandi.panel_get(PANEL)


PRESETS = {
    # NeDO's own units; provisional starting points, not measured fabrics.
    "Default": {"density": 0.2, "stretch": 10.0, "area": 20.0, "bend": 1.0e-3},
    "Light": {"density": 0.1, "stretch": 6.0, "area": 12.0, "bend": 3.0e-4},
    "Heavy": {"density": 0.4, "stretch": 30.0, "area": 60.0, "bend": 4.0e-3},
}
PRESET_NAMES = list(PRESETS)


def _material(p):
    return {
        "density": float(p.get("density", 0.2)),
        "stretch": float(p.get("stretch", 10.0)),
        "area": float(p.get("area", 20.0)),
        "bend": float(p.get("bend", 1.0e-3)),
        "friction": float(p.get("friction", 0.6)),
        "self_friction": float(p.get("friction", 0.6)),
        "stitch": float(p.get("stitch", 10.0)),
        "pressure": float(p.get("pressure", 0.0)),
        "pressure_scale": float(p.get("pressureScale", 1.0)),
        "pressure_group": str(p.get("pressureGroup", "") or ""),
    }


def _soft_material(p):
    return {
        "density": float(p.get("softDensity", 1000.0)),
        "young": float(p.get("young", 1.0e5)),
        "poisson": float(p.get("poisson", 0.4)),
        "friction": float(p.get("friction", 0.6)),
        "resolution": int(p.get("resolution", 12)),
    }


# -- commands ----------------------------------------------------------------

WEIGHTS_PAGE = "https://github.com/zhojyu/nedo/tree/main/checkpoints"
WEIGHTS_NOTE = ("NeDO's weights are Apache-2.0, but they were trained on SMPL bodies, "
                "AMASS-derived motions and HOOD / ContourCraft garments, whose terms are for "
                "non-commercial research: whether you may use them commercially is unclear.")


def openPanel():
    import operandi
    operandi.run("operandi.panel.popover", panel="kit.nedo.main")


def getWeights():
    """Opens NeDO's checkpoints page. Kit API 2 reaches no outside host, so
    the kit doesn't download them itself: save a .pt there and pick it."""
    import webbrowser
    webbrowser.open(WEIGHTS_PAGE)
    print("[NeDO] " + WEIGHTS_NOTE)
    _status("Download a .pt from the page, then pick it under Network Weights. "
            "Commercial use is unclear (see the Script Console).")


def preset():
    """Fills the material values from the chosen preset."""
    import operandi
    p = _panel()
    choice = p.get("preset", 0)
    name = PRESET_NAMES[int(choice)] if not isinstance(choice, str) else choice
    for key, value in PRESETS.get(name, PRESETS["Default"]).items():
        operandi.panel_set(PANEL, key, value)
    _status("Preset %s" % name)


def cloth():
    """Makes the selected meshes NeDO cloth, with the panel's material."""
    from . import host
    meshes = host.selected_meshes()
    if not meshes:
        raise RuntimeError("Select the meshes to make cloth")
    mat = _material(_panel())
    for it in meshes:
        host.set_role(it["id"], dict(mat, role="cloth"))
    _status("%d cloth" % len(meshes))


def soft():
    """Makes the selected closed meshes NeDO soft bodies: a cage of
    tetrahedra fills each, and the mesh follows it."""
    from . import host
    from .colliders import is_closed
    from .session import triangulate
    import operandi
    meshes = host.selected_meshes()
    if not meshes:
        raise RuntimeError("Select the closed meshes to make soft bodies")
    for it in meshes:
        if not is_closed(triangulate(operandi.mesh_get(it["id"])["polygons"])):
            raise RuntimeError("%s isn't closed: a soft body needs a closed mesh" % it["name"])
    mat = _soft_material(_panel())
    for it in meshes:
        host.set_role(it["id"], dict(mat, role="soft"))
    _status("%d soft bod%s" % (len(meshes), "y" if len(meshes) == 1 else "ies"))


def collider():
    """Makes the selected meshes NeDO colliders, with the panel's thickness."""
    from . import host
    meshes = host.selected_meshes()
    if not meshes:
        raise RuntimeError("Select the meshes to make colliders")
    p = _panel()
    thickness = float(p.get("thickness", 0.0))
    deformable = bool(p.get("deformable", False))
    for it in meshes:
        host.set_role(it["id"], {"role": "collider", "thickness": thickness, "deformable": deformable})
    _status("%d collider(s)" % len(meshes))


def clearRole():
    from . import host
    meshes = host.selected_meshes()
    for it in meshes:
        host.set_role(it["id"], None)
    _status("Cleared %d" % len(meshes))


def pin():
    """Pins the selected points of the selected cloth (weight map nedo_pin)."""
    _pin_weight(1.0)


def unpin():
    _pin_weight(0.0)


def _pin_weight(value):
    import operandi
    from . import host
    from .session import PIN_MAP
    meshes = host.selected_meshes()
    if len(meshes) != 1:
        raise RuntimeError("Select one mesh, and its points to pin")
    item = meshes[0]["id"]
    n = len(operandi.mesh_get(item)["points"])
    before = _pinned_count(item, PIN_MAP)
    operandi.run("operandi.weight.adjust", item=item, map=PIN_MAP, weight=value, additive=False)
    after = _pinned_count(item, PIN_MAP)
    # Without selected points the command takes every point: that is
    # never what Pin means, so take it back.
    if value > 0.0 and after == n and before < n and n > 1:
        operandi.undo()
        raise RuntimeError("Select the points to pin first (Vertex mode)")
    _status("%d of %d points pinned" % (after, n))


def _pinned_count(item, name):
    import operandi
    try:
        values = operandi.query("operandi.weight.query", item=item, map=name).get("values") or {}
    except Exception:
        return 0
    return sum(1 for v in values.values() if float(v) > 0.5)


def bake():
    """Simulates the frame range and plays it back with a NeDO Cache step on
    every cloth."""
    import operandi
    from . import cache, host
    from .session import Material, Session, Settings, SoftMaterial, load_network

    p = _panel()
    weights = (p.get("weights") or "").strip()
    if not weights:
        raise RuntimeError("Pick the network weights (.npz or .pt) under Network Weights first")
    tagged = host.tagged()
    cloths = [(it["id"], Material.from_dict(d)) for it, r, d in tagged if r == "cloth"]
    softs = [(it["id"], SoftMaterial.from_dict(d)) for it, r, d in tagged if r == "soft"]
    colliders = [(it["id"], float(d.get("thickness", 0.0)), bool(d.get("deformable", False))) for it, r, d in tagged
                 if r == "collider" and it.get("visible", True)]
    if not cloths and not softs:
        raise RuntimeError("No NeDO cloth or soft body in the scene: select meshes and click Cloth or Soft Body")
    if p.get("sceneRange", True):
        a = operandi.query("operandi.anim.query")
        start, end = int(round(a["start"])), int(round(a["end"]))
    else:
        start, end = int(p.get("start", 0)), int(p.get("end", 120))
    if end <= start:
        raise RuntimeError("The end frame must be after the start frame")

    settings = Settings(
        substeps=int(p.get("substeps", 4)),
        iterations=int(p.get("iterations", 5)),
        gravity=float(p.get("gravity", 9.81)),
        self_collision=bool(p.get("selfCollision", True)),
    )
    # Remove our own playback first: the cloth starts from its own mesh.
    moving = [c for c, _ in cloths] + [s for s, _ in softs]
    _remove_cache_ops(moving)
    h = host.OperandiHost(moving, start, end)
    session = Session(h, load_network(weights), cloths, colliders, settings, softs=softs)
    frames = session.run(start, end)
    folder = _cache_folder()
    written = 0
    for item, positions in frames.items():
        path = os.path.join(folder, "item%d.npz" % item)
        cache.write(path, positions, start, h.fps(), item)
        _add_cache_op(item, path)
        written += 1
    fps = (end - start) / session.seconds if session.seconds > 0 else 0.0
    _status("Baked %d frames of %d mesh(es), %.1f fps (%s)" % (end - start, written, fps, session.backend()))


def clearBake():
    from . import host
    ids = [it["id"] for it, r, _d in host.tagged() if r in ("cloth", "soft")]
    n = _remove_cache_ops(ids)
    _status("Removed %d cache step(s)" % n)


def _cache_folder():
    import operandi
    proj = None
    try:
        proj = operandi.project_paths()
    except Exception:
        proj = None
    scene = None
    try:
        scene = (operandi.scene_file() or {}).get("name")
    except Exception:
        scene = None
    name = os.path.splitext(scene)[0] if scene else "untitled"
    if proj and proj.get("folders", {}).get("cache"):
        return os.path.join(proj["folders"]["cache"], "NeDO", name)
    base = os.path.join(os.path.expanduser("~"), ".cache") if sys.platform != "win32" else os.environ.get("LOCALAPPDATA", os.path.expanduser("~"))
    return os.path.join(base, "Operandi", "NeDO", name)


def _ops(item):
    import operandi
    return operandi.item_get(item).get("mesh_stack") or []


def _add_cache_op(item, path):
    import operandi
    ops = [o for o in _ops(item) if o.get("type") == CACHE_OP]
    if not ops:
        operandi.select_items([item])
        operandi.run("meshop.create", type=CACHE_OP)
        ops = [o for o in _ops(item) if o.get("type") == CACHE_OP]
    if not ops:
        raise RuntimeError("Could not add the NeDO Cache step")
    operandi.meshop_set(ops[-1]["op"], {"cache": path})


def _remove_cache_ops(items):
    import operandi
    n = 0
    for item in items:
        for o in _ops(item):
            if o.get("type") == CACHE_OP:
                operandi.run("item.delete", item=o["op"])
                n += 1
    return n


# -- mesh operation ------------------------------------------------------------

def cache_step(mesh, values, time):
    """The NeDO Cache step: the baked points at the scene time."""
    from . import cache
    path = (values.get("cache") or "").strip()
    if not path:
        return {"points": mesh["points"], "polygons": mesh["polygons"]}
    pts = cache.sample(path, float(time))
    if len(pts) != len(mesh["points"]):
        raise ValueError("The cache has %d points, the mesh %d: bake again" % (len(pts), len(mesh["points"])))
    return {"points": [tuple(map(float, p)) for p in pts], "polygons": mesh["polygons"]}

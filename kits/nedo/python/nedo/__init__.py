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


def _rigid_material(p):
    return {
        "density": float(p.get("rigidDensity", 500.0)),
        "friction": float(p.get("rigidFriction", 0.5)),
    }


MOTOR_MODES = ["off", "position", "speed", "oscillate"]


def _joint_settings(p, kind):
    """Limits and motor of a joint from the panel: degrees for a hinge, metres for a slider and a distance."""
    import math
    angular = kind == "hinge"
    unit = math.radians if angular else float
    out = {"lower": None, "upper": None, "motor": "off", "target": 0.0, "speed": 0.0, "amplitude": 0.0,
           "period": float(p.get("motorPeriod", 2.0)), "stiffness": float(p.get("motorStiffness", 0.0)),
           "damping": float(p.get("motorDamping", 0.0))}
    if kind == "distance":
        out["lower"] = float(p.get("distanceMin", 0.0))
        top = float(p.get("distanceMax", 0.0))
        out["upper"] = top if top > 0.0 else None
        return out
    if bool(p.get("limits", False)) and kind in ("hinge", "slider"):
        out["lower"] = unit(float(p.get("lower", -45.0 if angular else -0.1)))
        out["upper"] = unit(float(p.get("upper", 45.0 if angular else 0.1)))
    if kind in ("hinge", "slider"):
        choice = p.get("motor", 0)
        mode = choice if isinstance(choice, str) else MOTOR_MODES[int(choice)]
        out["motor"] = mode.lower()
        out["target"] = unit(float(p.get("motorTarget", 0.0)))
        out["speed"] = unit(float(p.get("motorSpeed", 0.0)))
        out["amplitude"] = unit(float(p.get("motorAmplitude", 0.0)))
    return out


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
RIGID_WEIGHTS_PAGE = ("https://github.com/AnkaChan/newton-neural/tree/ankac/nedo-rebuild/"
                      "newton_neural/_src/nedo/weights")
RIGID_WEIGHTS_NOTE = ("NeDO rigid's weights (nedo_rigid.pt of newton-neural) are Apache-2.0 and marked "
                      "experimental by their authors. They were trained on synthetic joint chains and on "
                      "states recorded from Newton's example scenes; that recording is not published.")
WEIGHTS_NOTE = ("NeDO's weights are Apache-2.0, but they were trained on SMPL bodies, "
                "AMASS-derived motions and HOOD / ContourCraft garments, whose terms are for "
                "non-commercial research: whether you may use them commercially is unclear.")


def openPanel():
    import operandi
    operandi.run("operandi.panel.popover", panel="kit.nedo.main")
    # the first time a scene's panel opens, its saved settings come back
    scene = _scene_name()
    if _KIT.get("scene") != scene:
        _KIT["scene"] = scene
        try:
            loadSettings(quiet=True)
        except Exception:
            pass


SETTINGS_TAG = "NEDO_SETTINGS"   # the panel's values, saved on the scene's NeDO items at each bake
_NOT_SAVED = {"status"}


def _scene_name():
    import operandi
    try:
        return (operandi.scene_file() or {}).get("name") or ""
    except Exception:
        return ""


def saveSettings():
    """Saves the panel's values in the scene (on every NeDO item), so they come back with it."""
    import json
    import operandi
    from . import host
    values = {k: v for k, v in _panel().items() if k not in _NOT_SAVED}
    items = [it for it, _r, _d in host.tagged()]
    if not items:
        raise RuntimeError("No NeDO item in the scene to keep the settings on")
    text = json.dumps(values, sort_keys=True)
    for it in items:
        operandi.set_tag(it["id"], SETTINGS_TAG, text)
    return len(items)


def loadSettings(quiet=False):
    """Puts the settings saved in the scene back into the panel."""
    import json
    import operandi
    for it in operandi.items(tag=SETTINGS_TAG):
        text = operandi.tag(it["id"], SETTINGS_TAG)
        try:
            values = json.loads(text)
        except ValueError:
            continue
        now = _panel()
        changed = [k for k, v in values.items() if k not in _NOT_SAVED and now.get(k) != v]
        for k in changed:
            operandi.panel_set(PANEL, k, values[k])
        _status("Loaded the scene's NeDO settings (%d changed)" % len(changed))
        return len(changed)
    if not quiet:
        raise RuntimeError("This scene has no saved NeDO settings (they are saved at each Bake)")
    return 0


def getWeights():
    """Opens NeDO's checkpoints page. Kit API 2 reaches no outside host, so
    the kit doesn't download them itself: save a .pt there and pick it."""
    import webbrowser
    webbrowser.open(WEIGHTS_PAGE)
    print("[NeDO] " + WEIGHTS_NOTE)
    _status("Download a .pt from the page, then pick it under Network Weights. "
            "Commercial use is unclear (see the Script Console).")


def getRigidWeights():
    """Opens newton-neural's weights folder: save nedo_rigid.pt there and pick it under Rigid Weights."""
    import webbrowser
    webbrowser.open(RIGID_WEIGHTS_PAGE)
    print("[NeDO] " + RIGID_WEIGHTS_NOTE)
    _status("Download nedo_rigid.pt from the page, then pick it under Rigid Weights.")


def preset():
    """Fills the material values from the chosen preset."""
    import operandi
    p = _panel()
    choice = p.get("preset", 0)
    name = PRESET_NAMES[int(choice)] if not isinstance(choice, str) else choice
    for key, value in PRESETS.get(name, PRESETS["Default"]).items():
        operandi.panel_set(PANEL, key, value)
    _status("Preset %s" % name)


def _kept(item):
    """What a role keeps when its material is set again: the pin target."""
    from . import host
    d = host.role(item)[1]
    return {"pin_target": d["pin_target"]} if "pin_target" in d else {}


def cloth():
    """Makes the selected meshes NeDO cloth, with the panel's material."""
    from . import host
    meshes = host.selected_meshes()
    if not meshes:
        raise RuntimeError("Select the meshes to make cloth")
    mat = _material(_panel())
    for it in meshes:
        host.set_role(it["id"], dict(mat, role="cloth", **_kept(it["id"])))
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
        host.set_role(it["id"], dict(mat, role="soft", **_kept(it["id"])))
    _status("%d soft bod%s" % (len(meshes), "y" if len(meshes) == 1 else "ies"))


def rigid():
    """Makes the selected closed meshes NeDO rigid bodies, with the panel's density and friction."""
    from . import host
    from .colliders import is_closed
    from .session import triangulate
    import operandi
    meshes = host.selected_meshes()
    if not meshes:
        raise RuntimeError("Select the closed meshes to make rigid bodies")
    for it in meshes:
        if not is_closed(triangulate(operandi.mesh_get(it["id"])["polygons"])):
            raise RuntimeError("%s isn't closed: a rigid body needs a closed mesh" % it["name"])
    mat = _rigid_material(_panel())
    for it in meshes:
        host.set_role(it["id"], dict(mat, role="rigid"))
    _status("%d rigid bod%s" % (len(meshes), "y" if len(meshes) == 1 else "ies"))


def hinge():
    _joint("hinge")


def slider():
    _joint("slider")


def ball():
    _joint("ball")


def weld():
    _joint("weld")


def distance():
    _joint("distance")


JOINT_LABELS = {"hinge": "Hinge", "slider": "Slider", "ball": "Ball", "weld": "Weld", "distance": "Distance"}


def _joint(kind):
    """A joint between the selected meshes: one rigid body (joined to the world) or two meshes. With two, the
    parent is the one that is no rigid body; when both are rigid, the one higher in the Items list (Swap
    Parent/Child turns it round). A locator is made at the child: move it to the pivot and turn it so its Y axis
    is the hinge or slide axis. For a distance joint the locator is the parent's anchor."""
    import operandi
    from . import host
    meshes = host.selected_meshes()
    if len(meshes) not in (1, 2):
        raise RuntimeError("Select one rigid body (joined to the world) or two meshes")
    roles = {it["id"]: host.role(it["id"])[0] for it in meshes}
    rigid = [it for it in meshes if roles[it["id"]] == "rigid"]
    if not rigid:
        raise RuntimeError("Make the child a rigid body first (Rigid)")
    if len(meshes) == 1:
        parent, child = None, meshes[0]
    elif len(rigid) == 1:
        child = rigid[0]
        parent = next(it for it in meshes if it is not child)
    else:
        parent, child = meshes[0], meshes[1]
    anchor = parent if kind == "distance" and parent is not None else child
    centre = _centre(anchor["id"])
    settings = _joint_settings(_panel(), kind)
    name = "NeDO %s (%s)" % (JOINT_LABELS[kind], child["name"])
    locator = operandi.create_item("locator", name=name, position=tuple(float(c) for c in centre))
    host.set_role(locator, dict(settings, role="joint", kind=kind, child=child["id"],
                                parent=None if parent is None else parent["id"]))
    _status("%s: %s → %s. Move the locator to the pivot; its Y axis is the axis." % (
        JOINT_LABELS[kind], "world" if parent is None else parent["name"], child["name"]))


def _centre(item):
    """Centre of the item's evaluated bounding box, world frame."""
    import operandi
    import numpy as np
    from .host import matrix
    snap = operandi.scene_snapshot(geometry=[item])
    for m in snap.get("meshes", []):
        if int(m["id"]) == item and m.get("points"):
            pts = np.asarray(m["points"], np.float64).reshape(-1, 3)
            world = pts @ matrix(m["world"])[:3, :3].T + matrix(m["world"])[:3, 3]
            return 0.5 * (world.min(0) + world.max(0))
    return np.zeros(3)


def _selected_joints():
    import operandi
    from . import host
    out = []
    for it in operandi.items(tag=host.TAG):
        r, d = host.role(it["id"])
        if r == "joint" and it.get("selected"):
            out.append((it, d))
    if not out:
        raise RuntimeError("Select the joint locators first")
    return out


def jointSettings():
    """Sets the panel's limits and motor on the selected joint locators."""
    from . import host
    joints = _selected_joints()
    p = _panel()
    for it, d in joints:
        d.update(_joint_settings(p, d.get("kind", "hinge")))
        host.set_role(it["id"], d)
    _status("Updated %d joint(s)" % len(joints))


def swapJoint():
    """Swaps parent and child of the selected joints (both must be rigid bodies)."""
    from . import host
    joints = _selected_joints()
    for it, d in joints:
        parent, child = d.get("parent"), d.get("child")
        if parent is None or host.role(parent)[0] != "rigid":
            raise RuntimeError("%s: the parent must be a rigid body to swap" % it["name"])
        d["parent"], d["child"] = child, parent
        host.set_role(it["id"], d)
    _status("Swapped %d joint(s)" % len(joints))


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


def demo():
    """Builds the demo scene chosen in the panel in the open scene (its meshes get their NeDO roles)."""
    from . import demos
    p = _panel()
    index = int(p.get("demo", 0))
    name = demos.build(index)
    _status("Built the demo %s: press Bake" % name)


def pinTarget():
    """Binds the pins of the selected cloth (or soft body) to the other selected mesh: at the start each pinned
    point takes the nearest triangle of the target, then follows its animation and deformation."""
    from . import host
    meshes = host.selected_meshes()
    if len(meshes) != 2:
        raise RuntimeError("Select the cloth and the target mesh")
    roles = {it["id"]: host.role(it["id"]) for it in meshes}
    bodies = [it for it in meshes if roles[it["id"]][0] in ("cloth", "soft")]
    if len(bodies) == 2:
        cloth, target = meshes[0], meshes[1]
    elif len(bodies) == 1:
        cloth = bodies[0]
        target = next(it for it in meshes if it is not cloth)
    else:
        raise RuntimeError("Make one of them NeDO cloth or a soft body first")
    d = dict(roles[cloth["id"]][1])
    d["pin_target"] = target["id"]
    host.set_role(cloth["id"], d)
    _status("The pins of %s follow %s" % (cloth["name"], target["name"]))


def clearTarget():
    from . import host
    n = 0
    for it in host.selected_meshes():
        r, d = host.role(it["id"])
        if r and "pin_target" in d:
            d.pop("pin_target")
            host.set_role(it["id"], d)
            n += 1
    _status("Cleared the pin target of %d mesh(es)" % n)


def _pinned_count(item, name):
    import operandi
    try:
        values = operandi.query("operandi.weight.query", item=item, map=name).get("values") or {}
    except Exception:
        return 0
    return sum(1 for v in values.values() if float(v) > 0.5)


def _settings(p):
    from .session import Settings
    d = Settings()
    get = lambda key, default: float(p.get(key, default))  # noqa: E731
    return Settings(
        substeps=int(p.get("substeps", d.substeps)),
        iterations=int(p.get("iterations", d.iterations)),
        gravity=get("gravity", d.gravity),
        self_collision=bool(p.get("selfCollision", d.self_collision)),
        contact_radius=get("contactRadius", d.contact_radius),
        contact_stiffness=get("contactStiffness", d.contact_stiffness),
        self_contact_radius=get("selfContactRadius", d.self_contact_radius),
        query_radius=get("queryRadius", d.query_radius),
        damping=get("damping", d.damping),
        wind=(get("windX", 1.0), get("windY", 0.0), get("windZ", 0.0)),
        wind_strength=get("windStrength", 0.0),
        plasticity=bool(p.get("plasticity", False)),
        plastic_yield=get("plasticYield", d.plastic_yield),
        plastic_rate=get("plasticRate", d.plastic_rate),
        tearing=bool(p.get("tearing", False)),
        tear_threshold=get("tearThreshold", d.tear_threshold),
    )


def bake():
    """Simulates the frame range and plays it back with a NeDO Cache step on
    every cloth."""
    import operandi
    from . import cache, host
    from .session import Material, Session, Settings, SoftMaterial, load_network

    from .rigidbody.network import load_rigid_network
    from .rigidbody.world import JointSpec, RigidMaterial, RigidSettings

    p = _panel()
    tagged = host.tagged()
    cloths = [(it["id"], Material.from_dict(d)) for it, r, d in tagged if r == "cloth"]
    pin_targets = {it["id"]: int(d["pin_target"]) for it, r, d in tagged
                   if r in ("cloth", "soft") and d.get("pin_target") is not None}
    softs = [(it["id"], SoftMaterial.from_dict(d)) for it, r, d in tagged if r == "soft"]
    colliders = [(it["id"], float(d.get("thickness", 0.0)), bool(d.get("deformable", False))) for it, r, d in tagged
                 if r == "collider" and it.get("visible", True)]
    rigids = [(it["id"], RigidMaterial.from_dict(d)) for it, r, d in tagged if r == "rigid"]
    rigid_ids = {i for i, _m in rigids}
    joints = []
    for it, r, d in tagged:
        if r != "joint":
            continue
        child, parent = d.get("child"), d.get("parent")
        if child not in rigid_ids:
            raise RuntimeError("%s: its child is no longer a rigid body" % it["name"])
        spec = JointSpec(kind=d.get("kind", "hinge"), parent=parent, child=child, frame=None,
                         lower=d.get("lower"), upper=d.get("upper"), motor=d.get("motor", "off"),
                         target=float(d.get("target", 0.0)), speed=float(d.get("speed", 0.0)),
                         amplitude=float(d.get("amplitude", 0.0)), period=float(d.get("period", 1.0)),
                         stiffness=float(d.get("stiffness", 0.0)), damping=float(d.get("damping", 0.0)))
        joints.append((spec, it["id"]))
    if not cloths and not softs and not rigids:
        raise RuntimeError("No NeDO cloth, soft body or rigid body in the scene: select meshes and click "
                           "Cloth, Soft Body or Rigid")
    weights = (p.get("weights") or "").strip()
    if (cloths or softs) and not weights:
        raise RuntimeError("Pick the network weights (.npz or .pt) under Network Weights first")
    rigid_weights = (p.get("rigidWeights") or "").strip()
    if rigids and not rigid_weights:
        raise RuntimeError("Pick the NeDO rigid weights (nedo_rigid.pt) under Rigid Weights first")
    if p.get("sceneRange", True):
        a = operandi.query("operandi.anim.query")
        start, end = int(round(a["start"])), int(round(a["end"]))
    else:
        start, end = int(p.get("start", 0)), int(p.get("end", 120))
    if end <= start:
        raise RuntimeError("The end frame must be after the start frame")

    settings = _settings(p)
    rigid_settings = RigidSettings(
        iterations=int(p.get("rigidIterations", 10)),
        max_dt=1.0 / max(float(p.get("rigidRate", 240.0)), 1.0),
        gravity=settings.gravity,
    )
    # Remove our own playback first: the cloth starts from its own mesh.
    moving = [c for c, _ in cloths] + [s for s, _ in softs] + [r for r, _ in rigids]
    _remove_cache_ops(moving)
    extra = [loc for _s, loc in joints] + [s.parent for s, _l in joints if s.parent is not None]
    h = host.OperandiHost(list(dict.fromkeys(moving + extra)), start, end)
    session = Session(h, load_network(weights) if (cloths or softs) else None, cloths, colliders, settings,
                      softs=softs, rigids=rigids, joints=joints,
                      rigid_network=load_rigid_network(rigid_weights) if rigids else None,
                      rigid_settings=rigid_settings, pin_targets=pin_targets)
    frames = session.run(start, end)
    folder = _cache_folder()
    written = 0
    saveSettings()
    torn = session.torn_polygons()
    for item, positions in frames.items():
        path = os.path.join(folder, "item%d.npz" % item)
        cache.write(path, positions, start, h.fps(), item, torn=torn.get(item))
        _add_cache_op(item, path)
        written += 1
    fps = (end - start) / session.seconds if session.seconds > 0 else 0.0
    _status("Baked %d frames of %d mesh(es), %.1f fps (%s)" % (end - start, written, fps, session.backend()))


def clearBake():
    from . import host
    ids = [it["id"] for it, r, _d in host.tagged() if r in ("cloth", "soft", "rigid")]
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
    polygons = mesh["polygons"]
    torn = cache.torn_at(path, float(time))
    if torn is not None and torn.any():
        polygons = [poly for i, poly in enumerate(polygons) if not (i < len(torn) and torn[i])]
    return {"points": [tuple(map(float, p)) for p in pts], "polygons": polygons}

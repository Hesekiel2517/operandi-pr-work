"""NeDO demo scenes: each builds its meshes in the open scene, with their roles, so Bake has something to show.

Operandi's own code for the kit (GPL-3.0-or-later).
"""
from __future__ import annotations

import math

DEMOS = ["Drape on a Sphere", "Tablecloth", "Flag in the Wind", "Soft Ball", "Balloon", "Pendulum on a Hinge",
         "Cloth on a Box Stack"]


def grid(n, size, centre=(0.0, 0.0, 0.0), plane="xz"):
    """An n×n quad grid, size m wide, flat in plane ("xz" lies down, "xy" stands up)."""
    pts = []
    for j in range(n + 1):
        for i in range(n + 1):
            a = (i / n - 0.5) * size
            b = (j / n - 0.5) * size
            if plane == "xz":
                pts.append((centre[0] + a, centre[1], centre[2] + b))
            else:
                pts.append((centre[0] + a, centre[1] + b, centre[2]))
    polys = []
    for j in range(n):
        for i in range(n):
            k = j * (n + 1) + i
            polys.append([k, k + n + 1, k + n + 2, k + 1] if plane == "xz" else [k, k + 1, k + n + 2, k + n + 1])
    return pts, polys


def box(centre, half):
    """A closed box, outward winding."""
    cx, cy, cz = centre
    hx, hy, hz = half
    pts = [(cx + sx * hx, cy + sy * hy, cz + sz * hz) for sx in (-1, 1) for sy in (-1, 1) for sz in (-1, 1)]
    # index = 4*(sx>0) + 2*(sy>0) + (sz>0)
    polys = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]]
    return pts, polys


def sphere(r, centre=(0.0, 0.0, 0.0), seg=24, rings=12):
    """A closed UV sphere, outward winding, poles as triangle fans."""
    cx, cy, cz = centre
    pts = [(cx, cy + r, cz)]
    for j in range(1, rings):
        t = math.pi * j / rings
        for i in range(seg):
            p = 2.0 * math.pi * i / seg
            pts.append((cx + r * math.sin(t) * math.cos(p), cy + r * math.cos(t), cz + r * math.sin(t) * math.sin(p)))
    pts.append((cx, cy - r, cz))
    bottom = len(pts) - 1
    ring = lambda j, i: 1 + (j - 1) * seg + (i % seg)  # noqa: E731
    polys = [[0, ring(1, i + 1), ring(1, i)] for i in range(seg)]
    for j in range(1, rings - 1):
        for i in range(seg):
            polys.append([ring(j, i), ring(j, i + 1), ring(j + 1, i + 1), ring(j + 1, i)])
    polys += [[bottom, ring(rings - 1, i), ring(rings - 1, i + 1)] for i in range(seg)]
    return pts, polys


def _mesh(name, mesh, weights=None):
    import operandi
    item = operandi.create_item("mesh", name=name)
    pts, polys = mesh
    operandi.mesh_set(pts, polys, item=item, weights=weights)
    return item


def build(index):
    """Builds demo `index` of DEMOS and gives its meshes their roles; returns its name."""
    import operandi
    from . import host
    from . import _material, _rigid_material, _soft_material, _panel, PANEL
    from .session import PIN_MAP

    p = _panel()
    name = DEMOS[index]
    floor = lambda: _mesh("NeDO Floor", grid(1, 4.0))  # noqa: E731
    collider = lambda item, thickness=0.0: host.set_role(  # noqa: E731
        item, {"role": "collider", "thickness": thickness, "deformable": False})
    cloth = lambda item, **over: host.set_role(item, dict(_material(dict(p, **over)), role="cloth"))  # noqa: E731

    if index == 0:
        collider(floor())
        collider(_mesh("NeDO Sphere", sphere(0.35, (0.0, 0.35, 0.0))), 0.005)
        cloth(_mesh("NeDO Cloth", grid(24, 1.4, (0.0, 1.0, 0.0))))
    elif index == 1:
        collider(floor())
        collider(_mesh("NeDO Table", box((0.0, 0.725, 0.0), (0.5, 0.025, 0.35))), 0.005)
        cloth(_mesh("NeDO Tablecloth", grid(28, 1.5, (0.0, 0.85, 0.0))))
    elif index == 2:
        pts, polys = grid(20, 1.0, (0.5, 1.5, 0.0), plane="xy")
        pinned = {i: 1.0 for i, q in enumerate(pts) if q[0] < 1e-6}
        cloth(_mesh("NeDO Flag", (pts, polys), weights={PIN_MAP: pinned}))
        collider(_mesh("NeDO Pole", box((-0.02, 1.0, 0.0), (0.02, 1.0, 0.02))))
        for key, value in (("windStrength", 8.0), ("windX", 0.0), ("windY", 0.0), ("windZ", 1.0)):
            operandi.panel_set(PANEL, key, value)
    elif index == 3:
        collider(floor())
        ball = _mesh("NeDO Soft Ball", sphere(0.25, (0.0, 0.8, 0.0), seg=20, rings=10))
        host.set_role(ball, dict(_soft_material(dict(p, resolution=10)), role="soft"))
    elif index == 4:
        collider(floor())
        cloth(_mesh("NeDO Balloon", sphere(0.25, (0.0, 0.6, 0.0), seg=20, rings=10)), pressure=2000.0)
    elif index == 5:
        from . import JOINT_LABELS, _joint_settings
        bob = _mesh("NeDO Pendulum", box((0.6, 1.2, 0.0), (0.06, 0.06, 0.06)))
        host.set_role(bob, dict(_rigid_material(p), role="rigid"))
        # a hinge at the top, its Y axis turned onto Z so the bob swings in the XY plane
        locator = operandi.create_item("locator", name="NeDO %s (NeDO Pendulum)" % JOINT_LABELS["hinge"],
                                       position=(0.0, 1.2, 0.0), rotation=(math.pi / 2, 0.0, 0.0))
        host.set_role(locator, dict(_joint_settings(dict(p, limits=False, motor=0), "hinge"),
                                    role="joint", kind="hinge", child=bob, parent=None))
    elif index == 6:
        collider(floor())
        for k in range(3):
            b = _mesh("NeDO Box %d" % (k + 1), box((0.03 * k, 0.15 + 0.3 * k, 0.0), (0.15, 0.15, 0.15)))
            host.set_role(b, dict(_rigid_material(p), role="rigid"))
        cloth(_mesh("NeDO Cloth", grid(20, 1.0, (0.0, 1.1, 0.0))))
    else:
        raise RuntimeError("No demo %d" % index)
    return name

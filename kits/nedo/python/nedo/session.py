"""A NeDO simulation over a frame range, independent of Operandi.

Operandi's own code for the kit (GPL-3.0-or-later). The host object hands
over meshes, matrices and maps (see host.py for Operandi's, the tests use
a fake one):

    host.fps()                      -> frames per second
    host.base_mesh(item)            -> (points (N, 3) item space, polygons)
    host.world(item, seconds)       -> (4, 4) matrix, world = M @ (p, 1)
    host.evaluated(items, seconds)  -> {item: (points item space, polygons, M)}
    host.weights(item, name)        -> (N,) float32 or None

What is solved together: cloths of the same material share one solver
(so they collide with each other through its self collision); every soft
body has its own. Bodies in different solvers collide through each
other's surfaces, as moving colliders. Rigid bodies (NeDO rigid, see
rigid/) are solved first in each frame, with their joints, against the
colliders and each other; cloths and soft bodies then meet them as moving
colliders. Units are metres and seconds, Y
up, as the network was trained.
"""
from __future__ import annotations

from dataclasses import dataclass, field
import math
import time

import numpy as np

from .colliders import closest_on_triangles, is_closed
from .core import (
    LearnedOptimizer,
    NedoSolver,
    SimConfig,
    SimControl,
    build_cloth_model,
    build_tet_model,
    load_weights,
)
from .core.geometry import append_body_surface
from .rigidbody.world import ColliderSurface, RigidSettings, RigidWorld
from .tetra import build_cage, skin_points

PIN_MAP = "nedo_pin"
# A point without a collider near gets a contact point this far below it:
# out of reach, so its contact and friction terms stay zero.
FAR = 1.0e3


@dataclass
class Material:
    """A cloth's material, NeDO's own units (the paper's energies)."""
    density: float = 0.2        # kg/m²
    stretch: float = 10.0       # tri_ke, membrane shear stiffness
    area: float = 20.0          # tri_ka, membrane area stiffness
    bend: float = 1.0e-3        # edge_ke, hinge bending stiffness
    friction: float = 0.6       # against colliders
    self_friction: float = 0.6  # cloth against cloth
    stitch: float = 10.0        # sewing lines (2-point polygons)
    # A closed cloth holds air: a bulk modulus in Pa (0: none), the air's
    # volume as a multiple of the cloth's rest volume, and a group: closed
    # cloths of one group in one solve share their air.
    pressure: float = 0.0
    pressure_scale: float = 1.0
    pressure_group: str = ""

    @classmethod
    def from_dict(cls, d):
        known = {}
        for k, v in (d or {}).items():
            if k in cls.__dataclass_fields__:
                known[k] = str(v) if k == "pressure_group" else float(v)
        return cls(**known)

    def key(self):
        """What has to match for two cloths to share a solver (the
        pressure group doesn't: one solver holds several)."""
        return tuple(sorted((k, v) for k, v in self.__dict__.items() if k != "pressure_group"))


@dataclass
class SoftMaterial:
    """A soft body's material: a Stable Neo-Hookean solid."""
    density: float = 1000.0     # kg/m³
    young: float = 1.0e5        # Pa
    poisson: float = 0.4
    friction: float = 0.6
    resolution: int = 12        # cage cells along the longest side

    @classmethod
    def from_dict(cls, d):
        out = {}
        for k, v in (d or {}).items():
            if k in cls.__dataclass_fields__:
                out[k] = int(v) if k == "resolution" else float(v)
        return cls(**out)


@dataclass
class Settings:
    substeps: int = 4
    iterations: int = 5
    gravity: float = 9.81
    self_collision: bool = True
    contact_radius: float = 0.004      # against colliders and other bodies, m
    contact_stiffness: float = 2000.0
    self_contact_radius: float = 0.002
    query_radius: float = 0.012
    damping: float = 0.5
    wind: tuple = (0.0, 0.0, 0.0)      # direction, normalised by the solver
    wind_strength: float = 0.0
    plasticity: bool = False           # stretched cloth keeps part of its new shape
    plastic_yield: float = 0.15        # strain where it starts
    plastic_rate: float = 0.1          # share of the strain kept per step
    tearing: bool = False              # triangles stretched past tear_threshold tear off
    tear_threshold: float = 2.2        # edge length / rest length


@dataclass
class Body:
    """One solver and the mesh items it moves."""
    kind: str                   # "cloth" or "soft"
    items: list                 # item ids
    solver: NedoSolver
    state: object
    # cloth: each item's points are a range of the solver's points
    ranges: list = field(default_factory=list)
    # soft: the mesh points as weights of cage nodes
    skin: tuple | None = None
    pin_index: np.ndarray = field(default_factory=lambda: np.zeros(0, np.int32))
    pin_item: np.ndarray = field(default_factory=lambda: np.zeros(0, np.int64))
    pin_local: np.ndarray = field(default_factory=lambda: np.zeros((0, 3), np.float32))
    frames: dict = field(default_factory=dict)   # item -> [item-space points per frame]
    # Per surface it can touch and point: the side the point came from of
    # an open surface (+1 the side the face normal points to, -1 the
    # other, 0 not near yet).
    sides: np.ndarray | None = None
    before: np.ndarray | None = None   # positions at the start of the substep
    deformable: list = field(default_factory=list)   # collider items solved in it
    # Pin To Target: [(rows into pin_index, target item, triangles (K, 3),
    # barycentric weights (K, 3), offset in the triangle's frame (K, 3))]
    pin_binds: list = field(default_factory=list)
    face_polygon: list = field(default_factory=list)  # per item: polygon of each of its solver triangles
    face_ranges: list = field(default_factory=list)   # per item: its triangles' range in the solver
    torn: np.ndarray | None = None                    # per solver triangle: frame it tore at, -1 none

    @property
    def surface(self):
        return self.solver.model.faces


@dataclass
class Collider:
    item: int
    tris: np.ndarray            # (T, 3) int32
    thickness: float
    closed: bool                # closed: its winding says where outside is
    deformable: bool = False    # simulated in each cloth's solve: it gives a little


def triangulate(polygons, with_polygon=False):
    """Fan triangles of every polygon with three or more points (and, with
    with_polygon, the polygon of each)."""
    tris, owner = [], []
    for i, poly in enumerate(polygons):
        for k in range(1, len(poly) - 1):
            tris.append((poly[0], poly[k], poly[k + 1]))
            owner.append(i)
    tris = np.asarray(tris, dtype=np.int32).reshape(-1, 3)
    if with_polygon:
        return tris, np.asarray(owner, dtype=np.int64)
    return tris


def lines(polygons):
    """The 2-point polygons: sewing lines that pull their ends together."""
    return np.asarray([p for p in polygons if len(p) == 2], dtype=np.int32).reshape(-1, 2)


def apply(m, points):
    p = np.asarray(points, dtype=np.float64)
    return (p @ m[:3, :3].T + m[:3, 3]).astype(np.float32)


def load_network(path):
    weights, cfg = load_weights(path)
    return LearnedOptimizer(weights, cfg)


class Session:
    """Simulates the cloths and soft bodies against the colliders, frame
    by frame."""

    def __init__(self, host, network, cloths, colliders, settings=None, use_native=True, softs=(),
                 rigids=(), joints=(), rigid_network=None, rigid_settings=None, pin_targets=None):
        """cloths: [(item, Material)]; softs: [(item, SoftMaterial)];
        colliders: [(item, thickness m)] or [(item, thickness m, deformable)].
        A deformable collider's surface is solved with each cloth (pulled to
        its animated shape, pushed by the cloth); to soft bodies it is an
        ordinary collider.
        rigids: [(item, RigidMaterial)]; joints: [(JointSpec, locator item or None)]
        (with a locator, the joint's frame is the locator's world matrix at
        the start); rigid_network: the loaded NeDO rigid weights. pin_targets:
        {cloth item: target mesh item}: that cloth's pinned points are bound
        to the nearest triangle of the target at the start and follow its
        evaluated (animated, deformed, skinned or rigid) surface."""
        self.host = host
        self.network = network
        self.settings = settings or Settings()
        self.use_native = use_native
        self.fps = float(host.fps())
        self.cloth_specs = list(cloths)
        self.soft_specs = list(softs)
        self.collider_specs = list(colliders)
        self.rigid_specs = list(rigids)
        self.joint_specs = list(joints)
        self.rigid_network = rigid_network
        self.pin_targets = dict(pin_targets or {})
        self._target_tris = {}       # target item -> triangles
        self._target_prev = {}       # target item -> world points at the frame start
        self._target_next = {}
        self.rigid_settings = rigid_settings or RigidSettings(gravity=self.settings.gravity)
        self.rigid: RigidWorld | None = None
        self.rigid_frames = {}       # rigid item -> [item-space points per frame]
        self._rigid_points = []      # per rigid substep boundary: [world points per body]
        self.bodies: list[Body] = []
        self.colliders: list[Collider] = []
        self.frame = None
        self._prev_collider = None   # world points of every collider, concatenated
        self._collider_counts = []
        self.seconds = 0.0           # time spent solving

    # -- setup -------------------------------------------------------------

    def _config(self, **material):
        s = self.settings
        return SimConfig(
            dt=1.0 / (self.fps * max(1, int(s.substeps))),
            gravity=s.gravity,
            damping_rate=s.damping,
            wind_velocity=tuple(float(v) for v in s.wind),
            wind_strength=s.wind_strength,
            enable_plasticity=bool(s.plasticity),
            plastic_yield=float(s.plastic_yield),
            plastic_rate=float(s.plastic_rate),
            enable_tearing=bool(s.tearing),
            tear_threshold=float(s.tear_threshold),
            body_contact_radius=s.contact_radius,
            body_contact_stiffness=s.contact_stiffness,
            enable_self_collision=bool(s.self_collision),
            cloth_contact_radius=s.self_contact_radius,
            query_radius=s.query_radius,
            iterations=max(1, int(s.iterations)),
            use_native=self.use_native,
            **material,
        )

    def _pins(self, item, n):
        w = self.host.weights(item, PIN_MAP)
        return np.zeros(n, bool) if w is None else np.asarray(w)[:n] > 0.5

    def _cloth_body(self, group, t, deformable=()):
        """deformable: [(collider, world points at t)] solved in this body."""
        rest, faces, sew, pinned, ranges, items = [], [], [], [], [], []
        pin_item, pin_local, offset = [], [], 0
        owners, face_ranges, face_offset = [], [], 0
        for item, _material in group:
            local, polygons = self.host.base_mesh(item)
            local = np.asarray(local, dtype=np.float32).reshape(-1, 3)
            tris, owner = triangulate(polygons, with_polygon=True)
            owners.append(owner)
            face_ranges.append((face_offset, face_offset + len(tris)))
            face_offset += len(tris)
            if len(tris) == 0:
                raise ValueError(f"Cloth {item} has no polygons")
            if len(np.unique(tris)) != len(local):
                raise ValueError(f"Cloth {item} has points that are on no polygon; remove them first")
            pins = self._pins(item, len(local))
            rest.append(apply(self.host.world(item, t), local))
            faces.append(tris + offset)
            sew.append(lines(polygons) + offset)
            pinned.append(pins)
            idx = np.nonzero(pins)[0]
            pin_item.append(np.full(len(idx), item, np.int64))
            pin_local.append(local[idx])
            ranges.append((offset, offset + len(local)))
            items.append(item)
            offset += len(local)
        m = group[0][1]
        sew = np.concatenate(sew)
        stitches = None
        if len(sew):
            # [v_i, v_j, v_k] with ratio 0: v_i pulled onto v_j
            stitches = (np.stack([sew[:, 0], sew[:, 1], sew[:, 1]], 1), np.zeros(len(sew), np.float32))
        n_cloth = offset
        cloth_faces = np.concatenate(faces)
        n_cloth_faces = len(cloth_faces)
        body_faces = []
        for c, pts in deformable:
            rest.append(pts)
            pinned.append(np.zeros(len(pts), bool))
            body_faces.append(c.tris + offset)
            offset += len(pts)
        pinned = np.concatenate(pinned)
        all_faces = np.concatenate([cloth_faces] + body_faces) if body_faces else cloth_faces
        model = build_cloth_model(np.concatenate(rest), all_faces, pinned, stitches)
        extra = {}
        if deformable:
            model = append_body_surface(model, n_cloth, n_cloth_faces)
            # the body meets the cloth through the contact pass, so it has
            # to run; without self collision it keeps only cloth-body pairs
            extra = dict(cloth_self_contact=bool(self.settings.self_collision))
        cfg = self._config(density=m.density, tri_ke=m.stretch, tri_ka=m.area, edge_ke=m.bend,
                           friction=m.friction, cloth_friction=m.self_friction, stitch_stiffness=m.stitch,
                           **extra)
        if deformable:
            cfg.enable_self_collision = True
        solver = NedoSolver(model, self.network, cfg)
        self._set_pressure(solver, group, ranges)
        body = Body("cloth", items, solver, solver.create_state(), ranges=ranges,
                    deformable=[c.item for c, _p in deformable],
                    pin_index=np.nonzero(pinned)[0].astype(np.int32),
                    pin_item=np.concatenate(pin_item), pin_local=np.concatenate(pin_local).astype(np.float32))
        body.face_polygon = owners
        body.face_ranges = face_ranges
        body.torn = np.full(face_offset, -1, np.int64)
        for item in items:
            local, _p = self.host.base_mesh(item)
            body.frames[item] = [np.asarray(local, np.float32).reshape(-1, 3).copy()]
        return body

    def _set_pressure(self, solver, group, ranges):
        """Closed cloths with pressure: their triangles, wound outward, one
        air volume per pressure group."""
        rest = solver.model.rest
        tris, gids, keys, k, target = [], [], {}, [], []
        for (item, m), (lo, hi) in zip(group, ranges):
            if m.pressure <= 0.0:
                continue
            f = solver.model.faces
            f = f[(f >= lo).all(axis=1) & (f < hi).all(axis=1)].astype(np.int64)
            if not is_closed(f):
                raise ValueError(f"Cloth {item} has pressure but isn't closed")
            a, b, c = (rest[f[:, i]].astype(np.float64) for i in range(3))
            vol = float(np.sum(np.einsum("ij,ij->i", a, np.cross(b, c))) / 6.0)
            if vol < 0.0:
                f = f[:, [0, 2, 1]]          # wound inward: turn it
                vol = -vol
            key = m.pressure_group or ("item", item)
            if key not in keys:
                keys[key] = len(k)
                k.append(m.pressure)
                target.append(0.0)
            g = keys[key]
            target[g] += vol * m.pressure_scale
            tris.append(f)
            gids.append(np.full(len(f), g, np.int64))
        if tris:
            solver.set_pressure(np.concatenate(tris), np.concatenate(gids),
                                np.asarray(target), np.asarray(k, np.float64))

    def _soft_body(self, item, m, t):
        local, polygons = self.host.base_mesh(item)
        local = np.asarray(local, dtype=np.float32).reshape(-1, 3)
        tris = triangulate(polygons)
        if len(tris) == 0:
            raise ValueError(f"Soft body {item} has no polygons")
        nodes_local, tets, skin_t, skin_w = build_cage(local, tris, m.resolution)
        world = self.host.world(item, t)
        mesh_pins = self._pins(item, len(local))
        pinned = np.zeros(len(nodes_local), bool)
        if np.any(mesh_pins):
            pinned[np.unique(skin_t[mesh_pins])] = True
        model = build_tet_model(apply(world, nodes_local), tets, pinned, skin_tets=skin_t, skin_weights=skin_w)
        cfg = self._config(tet_density=m.density, young_modulus=m.young, poisson_ratio=m.poisson,
                           friction=m.friction)
        solver = NedoSolver(model, self.network, cfg)
        idx = np.nonzero(pinned)[0].astype(np.int32)
        body = Body("soft", [item], solver, solver.create_state(), skin=(skin_t, skin_w), pin_index=idx,
                    pin_item=np.full(len(idx), item, np.int64), pin_local=nodes_local[idx])
        body.frames[item] = [local.copy()]
        return body

    def start(self, frame):
        t = frame / self.fps
        self.frame = frame
        self.bodies = []
        self.colliders = []
        self._prev_collider = None
        deformable = []
        if self.collider_specs:
            ids = [spec[0] for spec in self.collider_specs]
            ev = self.host.evaluated(ids, t)
            for spec in self.collider_specs:
                item, thickness = spec[0], spec[1]
                gives = bool(spec[2]) if len(spec) > 2 else False
                _pts, polygons, _m = ev[item]
                tris = triangulate(polygons)
                self.colliders.append(Collider(item, tris, float(thickness), is_closed(tris), gives))
            self._collider_counts = [len(np.asarray(ev[i][0]).reshape(-1, 3)) for i in ids]
            self._prev_collider = self._collider_world(ev)
            offset = 0
            for c, count in zip(self.colliders, self._collider_counts):
                if c.deformable:
                    deformable.append((c, self._prev_collider[offset:offset + count].copy()))
                offset += count
        groups = {}
        for item, material in self.cloth_specs:
            groups.setdefault(material.key(), []).append((item, material))
        for group in groups.values():
            self.bodies.append(self._cloth_body(group, t, deformable))
        for item, material in self.soft_specs:
            self.bodies.append(self._soft_body(item, material, t))
        self._rigid_start(t)
        self._bind_pins(t)

    def _target_points(self, items, t):
        """World points of each pin target at t: rigid bodies from the rigid solve, the rest evaluated."""
        out = {}
        rest = [i for i in items if not (self.rigid is not None and i in self.rigid_frames)]
        if rest:
            ev = self.host.evaluated(rest, t)
            for i in rest:
                pts, polygons, m = ev[i]
                out[i] = apply(m, np.asarray(pts, dtype=np.float32).reshape(-1, 3))
                if i not in self._target_tris:
                    self._target_tris[i] = triangulate(polygons)
        for i in items:
            if i not in out:
                b = self.rigid.index[i]
                out[i] = self.rigid.world_points(b).astype(np.float32)
                self._target_tris.setdefault(i, self.rigid.bodies[b].tris.astype(np.int32))
        return out

    def _bind_pins(self, t):
        targets = sorted({self.pin_targets[i] for b in self.bodies for i in b.items if i in self.pin_targets})
        self._target_prev = {}
        if not targets:
            return
        self._target_prev = self._target_points(targets, t)
        for b in self.bodies:
            if not len(b.pin_index):
                continue
            x = b.state.positions[b.pin_index]
            for item in np.unique(b.pin_item):
                target = self.pin_targets.get(int(item))
                if target is None:
                    continue
                rows = np.nonzero(b.pin_item == item)[0]
                verts = self._target_prev[target]
                tris = self._target_tris[target]
                if not len(tris):
                    raise ValueError(f"Pin target {target} has no polygons")
                reach = float(np.linalg.norm(verts.max(0) - verts.min(0))
                              + np.linalg.norm(x[rows].max(0) - x[rows].min(0))) + 1.0
                hit, cp, _n, face, bary = closest_on_triangles(x[rows], verts, tris, reach)
                if not np.all(hit):
                    raise ValueError(f"Pinned points of {int(item)} are too far from their target")
                t3 = tris[face]
                e1, e2, nrm = _tri_frame(verts, t3)
                d = x[rows] - cp
                offset = np.stack([(d * e1).sum(1), (d * e2).sum(1), (d * nrm).sum(1)], 1).astype(np.float32)
                b.pin_binds.append((rows, target, t3, bary.astype(np.float32), offset))

    def _bound_targets(self, b, a, targets):
        """Pin targets of the bound pins of body b at the fraction a of the frame."""
        for rows, target, t3, bary, offset in b.pin_binds:
            v0, v1 = self._target_prev[target], self._target_next[target]
            v = v0 + (v1 - v0) * np.float32(a)
            cp = v[t3[:, 0]] * bary[:, :1] + v[t3[:, 1]] * bary[:, 1:2] + v[t3[:, 2]] * bary[:, 2:]
            e1, e2, nrm = _tri_frame(v, t3)
            targets[rows] = cp + offset[:, :1] * e1 + offset[:, 1:2] * e2 + offset[:, 2:] * nrm

    def _rigid_start(self, t):
        self.rigid = None
        self.rigid_frames = {}
        if not self.rigid_specs:
            return
        if self.rigid_network is None:
            raise ValueError("Rigid bodies need the NeDO rigid weights (Rigid Weights in the panel)")
        rigid = {item: material for item, material in self.rigid_specs}
        joints = []
        for spec, locator in self.joint_specs:
            if locator is not None:
                spec.frame = np.asarray(self.host.world(locator, t), dtype=np.float64)
            joints.append(spec)
        kinematic = [j.parent for j in joints if j.parent is not None and j.parent not in rigid]
        ids = list(rigid) + [k for k in dict.fromkeys(kinematic)]
        ev = self.host.evaluated(ids, t)
        bodies = []
        for item in ids:
            pts, polygons, m = ev[item]
            world = apply(m, np.asarray(pts, dtype=np.float32).reshape(-1, 3))
            bodies.append((item, world, triangulate(polygons), rigid.get(item), np.asarray(m, dtype=np.float64)))
        native = None
        if self.use_native:
            try:
                from .core.native_bridge import get_native_backend
                native = get_native_backend()
            except Exception:
                native = None
        self.rigid = RigidWorld(self.rigid_network, bodies, joints, self.rigid_settings, native=native)
        self.rigid_frames = {
            item: [apply(np.linalg.inv(np.asarray(ev[item][2], dtype=np.float64)),
                         self.rigid.world_points(self.rigid.index[item]))]
            for item in rigid
        }
        self._rigid_kinematic = {self.rigid.index[k]: k for k in dict.fromkeys(kinematic)}

    def _rigid_step(self, prev, nxt, t0, t1):
        """Solves the rigid bodies over the frame; keeps their world points at each substep boundary."""
        w = self.rigid
        frame_dt = t1 - t0
        n_sub = max(1, int(math.ceil(frame_dt / max(self.rigid_settings.max_dt, 1.0e-4) - 1.0e-9)))
        h = frame_dt / n_sub
        world0 = {i: np.asarray(self.host.world(item, t0)) for i, item in self._rigid_kinematic.items()}
        world1 = {i: np.asarray(self.host.world(item, t1)) for i, item in self._rigid_kinematic.items()}
        skip = set(self._rigid_kinematic.values()) | set(self.rigid_frames)
        self._rigid_points = [[w.world_points(i) for i in range(len(w.bodies))]]
        for k in range(n_sub):
            a = (k + 1) / n_sub
            kin = {i: world0[i] + (world1[i] - world0[i]) * a for i in world0}
            surfaces = []
            if nxt is not None:
                v = prev + (nxt - prev) * np.float32(a)
                offset = 0
                for c, count in zip(self.colliders, self._collider_counts):
                    if c.item not in skip:
                        surfaces.append(ColliderSurface(v[offset:offset + count].astype(np.float64), c.tris,
                                                        c.thickness, c.closed))
                    offset += count
            w.step(h, kin, surfaces)
            self._rigid_points.append([w.world_points(i) for i in range(len(w.bodies))])

    def _rigid_surfaces(self, a0, a1):
        """The rigid bodies from the cloth substep's start to its end, as moving closed surfaces."""
        if self.rigid is None:
            return []
        n = len(self._rigid_points) - 1

        def at(a, i):
            x = a * n
            k = min(int(math.floor(x)), n - 1)
            f = x - k
            p0, p1 = self._rigid_points[k][i], self._rigid_points[k + 1][i]
            return (p0 + (p1 - p0) * f).astype(np.float32)

        out = []
        for i, b in enumerate(self.rigid.bodies):
            if b.free and len(b.tris):
                out.append((at(a0, i), at(a1, i), b.tris.astype(np.int32), 0.0, True))
        return out

    def _collider_world(self, ev):
        parts = []
        for c in self.colliders:
            pts, _polygons, m = ev[c.item]
            parts.append(apply(m, np.asarray(pts, dtype=np.float32).reshape(-1, 3)))
        return np.concatenate(parts) if parts else np.zeros((0, 3), np.float32)

    # -- stepping ----------------------------------------------------------

    def step(self):
        """Simulates the next frame; every item's frames gains one entry."""
        s = self.settings
        t0 = self.frame / self.fps
        t1 = (self.frame + 1) / self.fps
        began = time.perf_counter()

        nxt = prev = None
        if self.colliders:
            ids = [c.item for c in self.colliders]
            ev = self.host.evaluated(ids, t1)
            counts = [len(np.asarray(ev[i][0]).reshape(-1, 3)) for i in ids]
            if counts != self._collider_counts:
                raise ValueError("A collider's point count changed during the simulation")
            nxt = self._collider_world(ev)
            prev = self._prev_collider
        if self.rigid is not None:
            self._rigid_step(prev, nxt, t0, t1)
        if self._target_prev:
            self._target_next = self._target_points(list(self._target_prev), t1)
        items = {i for b in self.bodies for i in b.items} | set(self.rigid_frames)
        world0 = {i: self.host.world(i, t0) for i in items}
        world1 = {i: self.host.world(i, t1) for i in items}

        n_sub = max(1, int(s.substeps))
        for k in range(n_sub):
            a0, a1 = k / n_sub, (k + 1) / n_sub
            surfaces = []      # (collider item, surface)
            targets_of = {}    # deformable collider item -> its points now
            if nxt is not None:
                v0 = prev + (nxt - prev) * np.float32(a0)
                v1 = prev + (nxt - prev) * np.float32(a1)
                offset = 0
                for c, count in zip(self.colliders, self._collider_counts):
                    a, z = v0[offset:offset + count], v1[offset:offset + count]
                    surfaces.append((c.item, (a, z, c.tris, c.thickness, c.closed)))
                    if c.deformable:
                        targets_of[c.item] = z
                    offset += count
            for b in self.bodies:
                b.before = b.state.positions.copy()
            for b in self.bodies:
                control = SimControl()
                if len(b.pin_index):
                    targets = np.empty((len(b.pin_index), 3), np.float32)
                    for item in np.unique(b.pin_item):
                        m = world0[item] + (world1[item] - world0[item]) * a1
                        sel = b.pin_item == item
                        targets[sel] = apply(m, b.pin_local[sel])
                    self._bound_targets(b, a1, targets)
                    control.pin_targets = targets
                # the other bodies, from where they began this substep to
                # where they are now: moving surfaces
                others = [(o.before, o.state.positions, o.surface, 0.0, o.kind == "soft")
                          for o in self.bodies if o is not b and len(o.surface)]
                if b.deformable:
                    control.body_targets = np.concatenate([targets_of[i] for i in b.deformable])
                mine = [sf for item, sf in surfaces if item not in b.deformable and item not in self.rigid_frames]
                mine += self._rigid_surfaces(a0, a1)
                if mine or others:
                    self._contacts(b, control, mine + others)
                b.solver.step(b.state, control)
        if nxt is not None:
            self._prev_collider = nxt
        if self._target_prev:
            self._target_prev = self._target_next

        self.frame += 1
        for b in self.bodies:
            self._record(b, world1)
        if self.rigid is not None:
            for item in self.rigid_frames:
                i = self.rigid.index[item]
                self.rigid_frames[item].append(apply(np.linalg.inv(world1[item]), self.rigid.world_points(i)))
        self.seconds += time.perf_counter() - began

    def _record(self, b, world):
        x = b.state.positions
        if b.kind == "soft":
            item = b.items[0]
            b.frames[item].append(apply(np.linalg.inv(world[item]), skin_points(x, *b.skin)))
            return
        for item, (lo, hi) in zip(b.items, b.ranges):
            b.frames[item].append(apply(np.linalg.inv(world[item]), x[lo:hi]))
        active = b.state.active_faces
        if b.torn is not None and active is not None:
            n = len(b.torn)
            newly = (~active[:n]) & (b.torn < 0)
            b.torn[newly] = len(b.frames[b.items[0]]) - 1

    def _contacts(self, body, control, surfaces):
        """One contact point per surface and point (the solver takes
        (N, K, 3)), so a point caught between two surfaces feels both."""
        x = body.state.positions
        n = len(x)
        cfg = body.solver.config
        k_all = len(surfaces)
        if body.sides is None or body.sides.shape != (k_all, n):
            body.sides = np.zeros((k_all, n), np.int8)
        speed = float(np.max(np.linalg.norm(body.state.velocity, axis=1))) if n else 0.0
        native = body.solver._native if cfg.use_native else None
        points = np.empty((n, k_all, 3), np.float32)
        normals = np.empty((n, k_all, 3), np.float32)
        disp = np.zeros((n, k_all, 3), np.float32)
        points[:] = (x - np.array([0.0, FAR, 0.0], np.float32))[:, None, :]
        normals[:] = np.array([0.0, 1.0, 0.0], np.float32)
        for k, (a0, a1, tris, thickness, closed) in enumerate(surfaces):
            reach = cfg.body_contact_radius + thickness + cfg.query_radius + 2.0 * speed * cfg.dt
            hit, cp, nrm, face, bary = closest_on_triangles(x, a1, tris, reach, native)
            if np.any(hit):
                idx = np.nonzero(hit)[0]
                t = tris[face[idx]]
                b = bary[idx]
                before = a0[t[:, 0]] * b[:, :1] + a0[t[:, 1]] * b[:, 1:2] + a0[t[:, 2]] * b[:, 2:]
                m = nrm[idx]
                if not closed:
                    # An open surface (a floor, a cloth) has two sides: a
                    # point stays on the side it came from while it is
                    # near, so one that overshoots in a substep is pushed
                    # back, not through. A closed one keeps points
                    # outside, as its polygons wind.
                    side = np.where(np.einsum("ij,ij->i", x[idx] - before, m) < 0.0, -1, 1).astype(np.int8)
                    known = body.sides[k, idx]
                    known = np.where(known == 0, side, known)
                    body.sides[k, idx] = known
                    m = np.where((known < 0)[:, None], -m, m)
                points[idx, k] = cp[idx] + m * np.float32(thickness)
                normals[idx, k] = m
                disp[idx, k] = cp[idx] - before
            # out of reach: forget the side, the point may come back from the other
            body.sides[k, ~hit] = 0
        control.body_points = points
        control.body_normals = normals
        control.body_disp = disp

    def run(self, start, end, progress=None):
        """Simulates start..end (both included); progress(frame) after each frame,
        returning False stops early. Returns {item: (F, N, 3) item-space points}."""
        self.start(start)
        for _f in range(start, end):
            self.step()
            if progress is not None and progress(self.frame) is False:
                break
        out = {item: np.stack(frames) for b in self.bodies for item, frames in b.frames.items()}
        out.update({item: np.stack(frames) for item, frames in self.rigid_frames.items()})
        return out

    def torn_polygons(self):
        """{cloth item: (P,) the frame (from 0, the start) each polygon tore at, -1 not torn}, for cloths with a
        torn triangle."""
        out = {}
        for b in self.bodies:
            if b.kind != "cloth" or b.torn is None or not np.any(b.torn >= 0):
                continue
            for item, owner, (lo, hi) in zip(b.items, b.face_polygon, b.face_ranges):
                torn = b.torn[lo:hi]
                if not np.any(torn >= 0):
                    continue
                count = int(owner.max()) + 1 if len(owner) else 0
                big = np.iinfo(np.int64).max
                first = np.full(count, big, np.int64)
                np.minimum.at(first, owner, np.where(torn >= 0, torn, big))
                _l, polygons = self.host.base_mesh(item)
                full = np.full(len(polygons), -1, np.int64)
                full[:count] = np.where(first == big, -1, first)
                out[item] = full
        return out

    def backend(self):
        if self.bodies:
            return self.bodies[0].solver.backend_name
        return "rigid, NumPy" if self.rigid is not None else "-"


def _tri_frame(v, t3):
    """An orthonormal frame per triangle: along its first edge, across, along its normal."""
    a, b, c = v[t3[:, 0]], v[t3[:, 1]], v[t3[:, 2]]
    e1 = b - a
    e1 = e1 / np.maximum(np.linalg.norm(e1, axis=1, keepdims=True), 1e-12)
    n = np.cross(b - a, c - a)
    n = n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
    e2 = np.cross(n, e1)
    return e1.astype(np.float32), e2.astype(np.float32), n.astype(np.float32)


def finite(frames):
    return all(np.all(np.isfinite(f)) for f in frames.values())


def frames_per_second(session, frames):
    return frames / session.seconds if session.seconds > 0 else math.inf

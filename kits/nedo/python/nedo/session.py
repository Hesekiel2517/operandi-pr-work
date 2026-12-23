"""A NeDO simulation over a frame range, independent of Operandi.

Operandi's own code for the kit (GPL-3.0-or-later). The host object hands
over meshes, matrices and maps (see host.py for Operandi's, the tests use
a fake one):

    host.fps()                      -> frames per second
    host.base_mesh(item)            -> (points (N, 3) item space, polygons)
    host.world(item, seconds)       -> (4, 4) matrix, world = M @ (p, 1)
    host.evaluated(items, seconds)  -> {item: (points item space, polygons, M)}
    host.weights(item, name)        -> (N,) float32 or None

Units are metres and seconds, Y up, as the network was trained.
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
    load_weights,
)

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

    @classmethod
    def from_dict(cls, d):
        known = {k: float(v) for k, v in (d or {}).items() if k in cls.__dataclass_fields__}
        return cls(**known)


@dataclass
class Settings:
    substeps: int = 4
    iterations: int = 5
    gravity: float = 9.81
    self_collision: bool = True
    contact_radius: float = 0.004      # cloth against colliders, m
    contact_stiffness: float = 2000.0
    self_contact_radius: float = 0.002
    query_radius: float = 0.012
    damping: float = 0.5
    wind: tuple = (0.0, 0.0, 0.0)      # direction, normalised by the solver
    wind_strength: float = 0.0


@dataclass
class Cloth:
    item: int
    count: int                  # points of the mesh
    rest_local: np.ndarray      # (N, 3) item space at the start frame
    pins: np.ndarray            # (P,) int32
    solver: NedoSolver
    state: object
    frames: list = field(default_factory=list)   # item-space positions per frame
    # Per open collider and point: the side the point came from (+1 the
    # side the face normal points to, -1 the other, 0 not near yet).
    sides: np.ndarray | None = None


@dataclass
class Collider:
    item: int
    tris: np.ndarray            # (T, 3) int32
    thickness: float
    closed: bool                # closed: its winding says where outside is


def triangulate(polygons):
    """Fan triangles of every polygon with three or more points."""
    tris = []
    for poly in polygons:
        for k in range(1, len(poly) - 1):
            tris.append((poly[0], poly[k], poly[k + 1]))
    return np.asarray(tris, dtype=np.int32).reshape(-1, 3)


def apply(m, points):
    p = np.asarray(points, dtype=np.float64)
    return (p @ m[:3, :3].T + m[:3, 3]).astype(np.float32)


def load_network(path):
    weights, cfg = load_weights(path)
    return LearnedOptimizer(weights, cfg)


class Session:
    """Simulates the cloths against the colliders, frame by frame."""

    def __init__(self, host, network, cloths, colliders, settings=None, use_native=True):
        """cloths: [(item, Material)]; colliders: [(item, thickness m)]."""
        self.host = host
        self.network = network
        self.settings = settings or Settings()
        self.use_native = use_native
        self.fps = float(host.fps())
        self.cloth_specs = list(cloths)
        self.collider_specs = list(colliders)
        self.cloths: list[Cloth] = []
        self.colliders: list[Collider] = []
        self.frame = None
        self._prev_collider = None   # world points of every collider, concatenated
        self.seconds = 0.0           # time spent solving

    # -- setup -------------------------------------------------------------

    def start(self, frame):
        s = self.settings
        t = frame / self.fps
        self.frame = frame
        self.cloths = []
        for item, material in self.cloth_specs:
            local, polygons = self.host.base_mesh(item)
            local = np.asarray(local, dtype=np.float32).reshape(-1, 3)
            tris = triangulate(polygons)
            if len(tris) == 0:
                raise ValueError(f"Cloth {item} has no polygons")
            used = np.unique(tris)
            if len(used) != len(local):
                raise ValueError(f"Cloth {item} has points that are on no polygon; remove them first")
            weights = self.host.weights(item, PIN_MAP)
            pinned = np.zeros(len(local), bool) if weights is None else np.asarray(weights) > 0.5
            world = apply(self.host.world(item, t), local)
            model = build_cloth_model(world, tris, pinned)
            cfg = SimConfig(
                density=material.density,
                tri_ke=material.stretch,
                tri_ka=material.area,
                edge_ke=material.bend,
                friction=material.friction,
                cloth_friction=material.self_friction,
                dt=1.0 / (self.fps * max(1, int(s.substeps))),
                gravity=s.gravity,
                damping_rate=s.damping,
                wind_velocity=tuple(float(v) for v in s.wind),
                wind_strength=s.wind_strength,
                body_contact_radius=s.contact_radius,
                body_contact_stiffness=s.contact_stiffness,
                enable_self_collision=bool(s.self_collision),
                cloth_contact_radius=s.self_contact_radius,
                query_radius=s.query_radius,
                iterations=max(1, int(s.iterations)),
                use_native=self.use_native,
            )
            solver = NedoSolver(model, self.network, cfg)
            state = solver.create_state()
            cloth = Cloth(item, len(local), local.copy(), np.nonzero(pinned)[0].astype(np.int32), solver, state)
            cloth.frames.append(local.copy())
            self.cloths.append(cloth)

        self.colliders = []
        if self.collider_specs:
            ids = [c for c, _ in self.collider_specs]
            ev = self.host.evaluated(ids, t)
            for item, thickness in self.collider_specs:
                pts, polygons, _m = ev[item]
                tris = triangulate(polygons)
                self.colliders.append(Collider(item, tris, float(thickness), is_closed(tris)))
            self._prev_collider = self._collider_world(ev)
        else:
            self._prev_collider = None

    def _collider_world(self, ev):
        parts = []
        for c in self.colliders:
            pts, _polygons, m = ev[c.item]
            parts.append(apply(m, np.asarray(pts, dtype=np.float32).reshape(-1, 3)))
        return np.concatenate(parts) if parts else np.zeros((0, 3), np.float32)

    # -- stepping ----------------------------------------------------------

    def step(self):
        """Simulates the next frame; every cloth's frames gains one entry."""
        s = self.settings
        t0 = self.frame / self.fps
        t1 = (self.frame + 1) / self.fps
        began = time.perf_counter()

        colliding = False
        if self.colliders:
            ids = [c.item for c in self.colliders]
            ev = self.host.evaluated(ids, t1)
            self._collider_counts = [len(np.asarray(ev[i][0]).reshape(-1, 3)) for i in ids]
            nxt = self._collider_world(ev)
            if len(nxt) != len(self._prev_collider):
                raise ValueError("A collider's point count changed during the simulation")
            colliding = True
            prev = self._prev_collider
        world0 = {c.item: self.host.world(c.item, t0) for c in self.cloths}
        world1 = {c.item: self.host.world(c.item, t1) for c in self.cloths}

        n_sub = max(1, int(s.substeps))
        for k in range(n_sub):
            a0, a1 = k / n_sub, (k + 1) / n_sub
            if colliding:
                v0 = prev + (nxt - prev) * np.float32(a0)
                v1 = prev + (nxt - prev) * np.float32(a1)
            for cloth in self.cloths:
                control = SimControl()
                if len(cloth.pins):
                    m = world0[cloth.item] + (world1[cloth.item] - world0[cloth.item]) * a1
                    control.pin_targets = apply(m, cloth.rest_local[cloth.pins])
                if colliding:
                    self._contacts(cloth, control, v0, v1)
                cloth.solver.step(cloth.state, control)
        if colliding:
            self._prev_collider = nxt

        self.frame += 1
        for cloth in self.cloths:
            inv = np.linalg.inv(world1[cloth.item])
            cloth.frames.append(apply(inv, cloth.state.positions))
        self.seconds += time.perf_counter() - began

    def _contacts(self, cloth, control, v0, v1):
        """One contact point per collider and cloth point (the solver takes
        (N, K, 3)), so cloth caught between two colliders feels both."""
        x = cloth.state.positions
        n = len(x)
        cfg = cloth.solver.config
        k_all = len(self.colliders)
        if cloth.sides is None:
            cloth.sides = np.zeros((k_all, n), np.int8)
        speed = float(np.max(np.linalg.norm(cloth.state.velocity, axis=1))) if n else 0.0
        native = cloth.solver._native if cfg.use_native else None
        points = np.empty((n, k_all, 3), np.float32)
        normals = np.empty((n, k_all, 3), np.float32)
        disp = np.zeros((n, k_all, 3), np.float32)
        points[:] = (x - np.array([0.0, FAR, 0.0], np.float32))[:, None, :]
        normals[:] = np.array([0.0, 1.0, 0.0], np.float32)
        offset = 0
        for k, (c, count) in enumerate(zip(self.colliders, self._collider_counts)):
            a0, a1 = v0[offset:offset + count], v1[offset:offset + count]
            offset += count
            reach = cfg.body_contact_radius + c.thickness + cfg.query_radius + 2.0 * speed * cfg.dt
            hit, cp, nrm, face, bary = closest_on_triangles(x, a1, c.tris, reach, native)
            near = hit.copy()
            if np.any(hit):
                idx = np.nonzero(hit)[0]
                t = c.tris[face[idx]]
                b = bary[idx]
                before = a0[t[:, 0]] * b[:, :1] + a0[t[:, 1]] * b[:, 1:2] + a0[t[:, 2]] * b[:, 2:]
                m = nrm[idx]
                if not c.closed:
                    # An open collider (a floor, a plane) has two sides: a
                    # point stays on the side it came from while it is
                    # near, so one that overshoots in a substep is pushed
                    # back, not through. A closed one keeps the cloth
                    # outside, as its polygons wind.
                    side = np.where(np.einsum("ij,ij->i", x[idx] - before, m) < 0.0, -1, 1).astype(np.int8)
                    known = cloth.sides[k, idx]
                    known = np.where(known == 0, side, known)
                    cloth.sides[k, idx] = known
                    m = np.where((known < 0)[:, None], -m, m)
                points[idx, k] = cp[idx] + m * np.float32(c.thickness)
                normals[idx, k] = m
                disp[idx, k] = cp[idx] - before
            # out of reach: forget the side, the point may come back from the other
            cloth.sides[k, ~near] = 0
        control.body_points = points
        control.body_normals = normals
        control.body_disp = disp

    def run(self, start, end, progress=None):
        """Simulates start..end (both included); progress(frame) after each frame,
        returning False stops early."""
        self.start(start)
        for f in range(start, end):
            self.step()
            if progress is not None and progress(self.frame) is False:
                break
        return {c.item: np.stack(c.frames) for c in self.cloths}

    def backend(self):
        return self.cloths[0].solver.backend_name if self.cloths else "-"


def finite(frames):
    return all(np.all(np.isfinite(f)) for f in frames.values())


def frames_per_second(session, frames):
    return frames / session.seconds if session.seconds > 0 else math.inf

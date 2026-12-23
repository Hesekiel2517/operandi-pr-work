# SPDX-License-Identifier: GPL-3.0-or-later
"""Rigid bodies, joints and contacts, solved by NeDO rigid.

Each substep is an implicit Euler step: the poses minimise inertia + joints + contacts. The terms follow the step
energy that NeDO rigid trained with (``nedo_training/rigid/nedo_rigid/energy.py`` of newton-neural, Copyright The
Newton Developers, Apache-2.0), written again here with hand-derived forces:

- inertia: ``m/2h^2 |x - x*|^2`` on the centre of mass and ``1/2h^2 theta.I theta`` on the turn ``theta`` to the
  inertial target, which already holds gravity and the spin of the body;
- joints: springs ``k_lin`` on the constrained part of the anchor gap and ``k_ang`` on the constrained part of the
  relative turn (hinge, slider, ball, weld), a range spring for a distance joint, limits and position drives
  (motors) on the free coordinate of a hinge or a slider;
- contacts: the cubic law ``k p^2 / r`` of the training (force from ``r`` = 5 mm before touching), found once per
  substep between body points and the surfaces of colliders and other bodies, with smoothed Coulomb friction on the
  slip of the substep.

The trained network turns the forces of each iteration into the steps (``optimizer.py``). Stiffness follows the
rule of the training (a joint sags 0.25 mm under the weight of its articulation).
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field

import numpy as np

from ..colliders import closest_on_triangles, is_closed
from . import quat
from .optimizer import RigidOptimizer

JOINT_KINDS = ("hinge", "slider", "ball", "weld", "distance")
MOTOR_MODES = ("off", "position", "speed", "oscillate")
CONTACT_RADIUS = 0.005      # m, the radius of the training's contact law
FRICTION_VELOCITY = 0.01    # m/s, below this slip speed friction ramps in
_AXIS = np.array([0.0, 1.0, 0.0])   # a joint turns or slides along the Y axis of its locator


@dataclass
class RigidMaterial:
    density: float = 500.0      # kg/m^3
    friction: float = 0.5

    @classmethod
    def from_dict(cls, d):
        return cls(**{k: float(v) for k, v in (d or {}).items() if k in ("density", "friction")})


@dataclass
class JointSpec:
    """A joint between ``parent`` (an item, or None for the world) and ``child`` (an item).

    ``frame``: 4x4 world matrix of the joint at the start (its Y axis is the hinge or slide axis). Angles are in
    radians, lengths in metres. ``lower``/``upper``: limits of the hinge angle or the slide; for a distance joint
    the range of the anchor distance (None: no limit on that side). The motor drives the hinge angle or the slide
    position from the start pose: ``position`` holds ``target``, ``speed`` moves the target at ``speed`` per
    second, ``oscillate`` swings it by ``amplitude`` around ``target`` with ``period`` seconds.
    """

    kind: str
    parent: int | None
    child: int
    frame: np.ndarray
    lower: float | None = None
    upper: float | None = None
    motor: str = "off"
    target: float = 0.0
    speed: float = 0.0
    amplitude: float = 0.0
    period: float = 1.0
    stiffness: float = 0.0      # 0: from the joint stiffness
    damping: float = 0.0

    def motor_target(self, seconds: float) -> float:
        if self.motor == "speed":
            return self.target + self.speed * seconds
        if self.motor == "oscillate":
            return self.target + self.amplitude * math.sin(2.0 * math.pi * seconds / max(self.period, 1.0e-6))
        return self.target


@dataclass
class RigidSettings:
    iterations: int = 10
    max_dt: float = 1.0 / 240.0   # the training stepped at 1/120 and 1/240 s
    gravity: float = 9.81
    contact_spacing: float = 0.02  # m between contact points along an edge
    stiffness_scale: float = 1.0


def mass_properties(points: np.ndarray, tris: np.ndarray, density: float):
    """Mass, centre of mass and inertia about it (world axes) of a closed triangle mesh."""
    p = np.asarray(points, dtype=np.float64)
    origin = p.mean(0)
    a, b, c = p[tris[:, 0]] - origin, p[tris[:, 1]] - origin, p[tris[:, 2]] - origin
    det = np.einsum("ij,ij->i", a, quat.cross(b, c))
    volume = det.sum() / 6.0
    if volume < 0.0:  # wound inwards
        det, volume = -det, -volume
    if not volume > 1.0e-12:
        raise ValueError("the mesh has no volume")
    centre = ((a + b + c) * det[:, None]).sum(0) / (24.0 * volume)
    canonical = np.array([[2.0, 1.0, 1.0], [1.0, 2.0, 1.0], [1.0, 1.0, 2.0]]) / 120.0
    edges = np.stack((a, b, c), -1)  # columns a, b, c
    cov = np.einsum("t,tij,jk,tlk->il", det, edges, canonical, edges)
    cov -= volume * np.outer(centre, centre)
    inertia = np.trace(cov) * np.eye(3) - cov
    mass = density * volume
    return mass, origin + centre, density * inertia


def polar_rotation(m: np.ndarray) -> np.ndarray:
    u, _s, vt = np.linalg.svd(np.asarray(m, dtype=np.float64)[:3, :3])
    r = u @ vt
    if np.linalg.det(r) < 0.0:
        u[:, -1] = -u[:, -1]
        r = u @ vt
    return r


def edge_samples(points: np.ndarray, tris: np.ndarray, spacing: float, cap: int = 4000) -> np.ndarray:
    """The vertices and points along the edges at most ``spacing`` apart."""
    edges = np.sort(np.concatenate((tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]])), 1)
    edges = np.unique(edges, axis=0)
    a, b = points[edges[:, 0]], points[edges[:, 1]]
    length = np.linalg.norm(b - a, axis=1)
    out = [points]
    total = len(points)
    for n in range(1, 64):
        if total >= cap:
            break
        sel = np.ceil(length / max(spacing, 1.0e-4)) > n
        if not sel.any():
            break
        count = np.ceil(length[sel] / max(spacing, 1.0e-4))
        t = (n / count)[:, None]
        out.append(a[sel] + (b[sel] - a[sel]) * t)
        total += int(sel.sum())
    return np.concatenate(out)[:cap]


@dataclass
class _Body:
    item: int
    free: bool
    mass: float
    inertia: np.ndarray
    friction: float
    samples: np.ndarray          # contact points, body frame (from the centre of mass, start axes)
    verts: np.ndarray            # mesh points, body frame
    tris: np.ndarray
    com_item: np.ndarray         # centre of mass in item space (kinematic bodies follow their item)
    rest_rotation: np.ndarray    # rotation of the item at the start (kinematic bodies)
    radius: float = 0.0


@dataclass
class _Contacts:
    body0: np.ndarray            # -1: a collider (world)
    body1: np.ndarray
    point0: np.ndarray           # body frame of body0, or world
    point1: np.ndarray
    normal: np.ndarray           # world, from 0 to 1
    margin: np.ndarray
    friction: np.ndarray

    @staticmethod
    def empty():
        z = np.zeros((0, 3))
        return _Contacts(np.zeros(0, np.int64), np.zeros(0, np.int64), z, z, z, np.zeros(0), np.zeros(0))


@dataclass
class ColliderSurface:
    """A static or animated collider at the end of the substep, world frame."""
    verts: np.ndarray
    tris: np.ndarray
    thickness: float
    closed: bool


class RigidWorld:
    """Rigid bodies of a scene.

    ``bodies``: [(item, world points (V, 3), triangles, RigidMaterial or None, item world matrix)]; ``None``
    material makes the body kinematic (it follows its item: a joint parent that is no rigid body).
    """

    def __init__(self, network, bodies, joints, settings=None, native=None):
        self.settings = settings or RigidSettings()
        self.native = native   # the C kernel's collider query, when it is built
        s = self.settings
        self.network = network
        self.index = {}
        self.bodies: list[_Body] = []
        x, q = [], []
        for item, points, tris, material, matrix in bodies:
            points = np.asarray(points, dtype=np.float64).reshape(-1, 3)
            tris = np.asarray(tris, dtype=np.int64).reshape(-1, 3)
            free = material is not None
            if free:
                if not is_closed(tris):
                    raise ValueError(f"Rigid body {item} is not a closed mesh")
                mass, com, inertia = mass_properties(points, tris, material.density)
                friction = material.friction
            else:
                mass, com, inertia, friction = 0.0, points.mean(0) if len(points) else np.zeros(3), np.eye(3), 0.5
            local = points - com
            rest = polar_rotation(matrix)
            com_item = np.linalg.solve(matrix, np.append(com, 1.0))[:3]
            body = _Body(item, free, float(mass), inertia, float(friction),
                         edge_samples(local, tris, s.contact_spacing) if free else np.zeros((0, 3)),
                         local, tris, com_item, rest, float(np.linalg.norm(local, axis=1).max()) if len(local) else 0.0)
            self.index[item] = len(self.bodies)
            self.bodies.append(body)
            x.append(com)
            q.append([0.0, 0.0, 0.0, 1.0])
        n = len(self.bodies)
        self.x = np.asarray(x, dtype=np.float64).reshape(n, 3)
        self.q = np.asarray(q, dtype=np.float64).reshape(n, 4)
        self.v = np.zeros((n, 3))
        self.w = np.zeros((n, 3))   # spin, body frame
        self.free = np.array([b.free for b in self.bodies], dtype=bool)
        self.mass = np.array([b.mass for b in self.bodies])
        self.inertia = np.stack([b.inertia for b in self.bodies]) if n else np.zeros((0, 3, 3))
        self.adaptive = np.ones(n)
        self.time = 0.0
        self._joints(joints)
        self._stiffness()
        objects = self._objects()
        self.optimizer = RigidOptimizer(network, self.pairs, self.free, objects)

    # -- setup ------------------------------------------------------------------------------------------
    def _joints(self, joints):
        self.joints = list(joints)
        m = len(self.joints)
        self.j_parent = np.full(m, -1, np.int64)
        self.j_child = np.zeros(m, np.int64)
        self.j_xp, self.j_qp = np.zeros((m, 3)), np.zeros((m, 4))
        self.j_xc, self.j_qc = np.zeros((m, 3)), np.zeros((m, 4))
        self.free_lin = np.zeros((m, 3, 3))
        self.free_ang = np.zeros((m, 3, 3))
        self.distance = np.zeros(m, bool)
        self.d_lo = np.zeros(m)
        self.d_hi = np.full(m, np.inf)
        dof_joint, dof_angular, dof_lo, dof_hi = [], [], [], []
        outer = np.outer(_AXIS, _AXIS)
        for j, spec in enumerate(self.joints):
            if spec.kind not in JOINT_KINDS:
                raise ValueError(f"unknown joint kind {spec.kind!r}")
            child = self.index[spec.child]
            parent = self.index[spec.parent] if spec.parent is not None else -1
            if parent == child:
                raise ValueError("a joint needs two different bodies")
            frame = np.asarray(spec.frame, dtype=np.float64)
            fq = quat.from_matrix(polar_rotation(frame))
            fx = frame[:3, 3]
            self.j_parent[j], self.j_child[j] = parent, child
            if parent >= 0:
                self.j_xp[j] = quat.rotate_inv(self.q[parent], fx - self.x[parent])
                self.j_qp[j] = quat.mul(quat.conj(self.q[parent]), fq)
            else:
                self.j_xp[j], self.j_qp[j] = fx, fq
            if spec.kind == "distance":
                # the locator marks the parent's anchor; the child hangs at its centre of mass
                self.j_xc[j] = 0.0
            else:
                self.j_xc[j] = quat.rotate_inv(self.q[child], fx - self.x[child])
            self.j_qc[j] = quat.mul(quat.conj(self.q[child]), fq)
            if spec.kind == "hinge":
                self.free_ang[j] = outer
            elif spec.kind == "slider":
                self.free_lin[j] = outer
            elif spec.kind == "ball":
                self.free_ang[j] = np.eye(3)
            elif spec.kind == "distance":
                self.free_lin[j] = np.eye(3)
                self.free_ang[j] = np.eye(3)
                self.distance[j] = True
                self.d_lo[j] = 0.0 if spec.lower is None else max(float(spec.lower), 0.0)
                self.d_hi[j] = np.inf if spec.upper is None else float(spec.upper)
            if spec.kind in ("hinge", "slider"):
                dof_joint.append(j)
                dof_angular.append(spec.kind == "hinge")
                dof_lo.append(-np.inf if spec.lower is None else float(spec.lower))
                dof_hi.append(np.inf if spec.upper is None else float(spec.upper))
        self.dof_joint = np.asarray(dof_joint, np.int64)
        self.dof_angular = np.asarray(dof_angular, bool)
        self.dof_lo = np.asarray(dof_lo, np.float64)
        self.dof_hi = np.asarray(dof_hi, np.float64)
        lin, ang = self._joint_coordinates(self.x, self.q)
        self.dof_value = self._dof_raw(lin, ang)       # continuous coordinate at the last step end
        self.dof_zero = self.dof_value.copy()            # motor targets count from the start pose
        both = (self.j_parent >= 0)
        self.pairs = np.stack((self.j_parent[both], self.j_child[both]), -1).reshape(-1, 2)

    def _objects(self):
        """Articulation of each body: bodies joined by joints (not through the world)."""
        n = len(self.bodies)
        root = list(range(n))

        def find(i):
            while root[i] != i:
                root[i] = root[root[i]]
                i = root[i]
            return i

        for a, b in self.pairs:
            root[find(int(a))] = find(int(b))
        _, ids = np.unique([find(i) for i in range(n)], return_inverse=True)
        return np.asarray(ids, dtype=np.int64).reshape(-1)

    def _stiffness(self):
        """The training's rule: from the mass of the heaviest articulation."""
        objects = self._objects() if len(self.bodies) else np.zeros(0, np.int64)
        heaviest = 0.0
        for o in np.unique(objects):
            heaviest = max(heaviest, float(self.mass[(objects == o) & self.free].sum()))
        g = max(self.settings.gravity, 9.81)
        scale = self.settings.stiffness_scale
        self.k_lin = max(heaviest * g / 2.5e-4, 1.0e4) * scale
        self.k_ang = self.k_lin / 100.0
        self.k_contact = 3.0e4 * max(heaviest / 5.0, 1.0) * scale

    # -- joints --------------------------------------------------------------------------------------------
    def _extended(self, x, q):
        return (np.concatenate((x, np.zeros((1, 3)))), np.concatenate((q, [[0.0, 0.0, 0.0, 1.0]])))

    def _joint_frames(self, x, q):
        xe, qe = self._extended(x, q)
        p, c = self.j_parent, self.j_child
        qp = quat.mul(qe[p], self.j_qp)
        arm_p = quat.rotate(qe[p], self.j_xp)
        arm_c = quat.rotate(qe[c], self.j_xc)
        anchor_p = xe[p] + arm_p
        anchor_c = xe[c] + arm_c
        qc = quat.mul(qe[c], self.j_qc)
        return qp, qc, anchor_p, anchor_c, arm_c

    def _joint_coordinates(self, x, q):
        if not len(self.joints):
            return np.zeros((0, 3)), np.zeros((0, 3))
        qp, qc, anchor_p, anchor_c, _ = self._joint_frames(x, q)
        return quat.rotate_inv(qp, anchor_c - anchor_p), quat.log(quat.relative(qp, qc))

    def _dof_raw(self, lin, ang):
        if not len(self.dof_joint):
            return np.zeros(0)
        value = np.where(self.dof_angular[:, None], ang[self.dof_joint], lin[self.dof_joint])
        return value @ _AXIS

    @staticmethod
    def _continuous(value, reference, angular):
        turn = 2.0 * math.pi
        near = value + turn * np.round((reference - value) / turn)
        return np.where(angular, near, value)

    def _joint_forces(self, x, q, force, torque, h):
        if not len(self.joints):
            return
        qp, qc, anchor_p, anchor_c, arm_c = self._joint_frames(x, q)
        d = anchor_c - anchor_p
        lin = quat.rotate_inv(qp, d)
        rel = quat.relative(qp, qc)
        kappa = quat.log(rel)
        eye = np.eye(3)
        con_lin = np.einsum("jab,jb->ja", eye - self.free_lin, lin)
        con_ang = np.einsum("jab,jb->ja", eye - self.free_ang, kappa)
        # dE/dlinear and dE/dkappa, in the parent joint frame; (I - F) is symmetric
        g_lin = self.k_lin * np.einsum("jab,jb->ja", eye - self.free_lin, con_lin)
        g_ang = self.k_ang * np.einsum("jab,jb->ja", eye - self.free_ang, con_ang)
        if self.distance.any():
            length = np.sqrt((lin * lin).sum(-1) + 1.0e-24)
            outside = length - np.maximum(np.minimum(length, self.d_hi), self.d_lo)
            g_lin += np.where(self.distance, self.k_lin * outside / length, 0.0)[:, None] * lin
        if len(self.dof_joint):
            raw = self._dof_raw(lin, kappa)
            value = self._continuous(raw, self._start_dof, self.dof_angular)
            lo, hi = self.dof_lo, self.dof_hi
            inside = np.clip(value, lo, hi)
            beyond = value - inside
            limit_k = np.where(self.dof_angular, self.k_ang, self.k_lin)
            g = limit_k * beyond
            ke, kd, target = self._drive
            moving = (value >= lo) & (value <= hi)
            g += np.where(moving, ke * (inside - np.clip(target, lo, hi)) + kd / h * (inside - self._start_dof), 0.0)
            for k, j in enumerate(self.dof_joint):
                if self.dof_angular[k]:
                    g_ang[j] += g[k] * _AXIS
                else:
                    g_lin[j] += g[k] * _AXIS
        big_g = quat.rotate(qp, g_lin)                                  # world
        jt = quat.left_jacobian_inverse_transpose(kappa)
        ang_world = quat.rotate(qp, np.einsum("jab,jb->ja", jt, g_ang))  # dE / d(world turn of the child frame)
        xe = np.concatenate((x, np.zeros((1, 3))))
        r_parent = anchor_c - xe[self.j_parent]
        np.add.at(force, self.j_child, -big_g)
        np.add.at(torque, self.j_child, -quat.cross(arm_c, big_g) - ang_world)
        has = self.j_parent >= 0
        np.add.at(force, self.j_parent[has], big_g[has])
        np.add.at(torque, self.j_parent[has], quat.cross(r_parent[has], big_g[has]) + ang_world[has])

    def _set_drives(self, seconds, h):
        n = len(self.dof_joint)
        ke, kd, target = np.zeros(n), np.zeros(n), np.zeros(n)
        for k, j in enumerate(self.dof_joint):
            spec = self.joints[j]
            if spec.motor == "off":
                continue
            auto = self.k_ang if self.dof_angular[k] else 0.1 * self.k_lin
            ke[k] = spec.stiffness if spec.stiffness > 0.0 else auto
            kd[k] = spec.damping if spec.damping > 0.0 else 0.05 * ke[k] * h
            target[k] = self.dof_zero[k] + spec.motor_target(seconds)
        self._drive = (ke, kd, target)

    # -- contacts --------------------------------------------------------------------------------------------
    def _find_contacts(self, colliders, h):
        s = self.settings
        rows = []
        n = len(self.bodies)
        speed = np.linalg.norm(self.v, axis=1) + np.linalg.norm(self.w, axis=1) * np.array([b.radius for b in self.bodies]) if n else np.zeros(0)
        world_verts = [self.x[i] + quat.rotate(self.q[i], b.verts) for i, b in enumerate(self.bodies)]
        for a, body in enumerate(self.bodies):
            if not body.free or not len(body.samples):
                continue
            pts = self.x[a] + quat.rotate(self.q[a], body.samples)
            lo, hi = pts.min(0), pts.max(0)
            travel = 2.0 * speed[a] * h + CONTACT_RADIUS
            for c in colliders:
                reach = CONTACT_RADIUS + c.thickness + travel
                if len(c.tris) == 0:
                    continue
                if (c.verts.min(0) > hi + reach).any() or (c.verts.max(0) < lo - reach).any():
                    continue
                rows.append(self._pair(pts, a, body, c.verts, c.tris, c.closed, -1, c.thickness, reach, body.friction))
            for b, other in enumerate(self.bodies):
                if b == a or not len(other.tris):
                    continue
                reach = CONTACT_RADIUS + travel + 2.0 * speed[b] * h
                wv = world_verts[b]
                if (wv.min(0) > hi + reach).any() or (wv.max(0) < lo - reach).any():
                    continue
                mu = math.sqrt(body.friction * other.friction)
                rows.append(self._pair(pts, a, body, wv, other.tris, True, b, 0.0, reach, mu))
        rows = [r for r in rows if r is not None]
        if not rows:
            return _Contacts.empty()
        return _Contacts(*(np.concatenate([r[k] for r in rows]) for k in range(7)))

    def _pair(self, pts, a, body, verts, tris, closed, b, margin, reach, mu):
        hit, cp, normal, _face, _bary = closest_on_triangles(
            pts.astype(np.float32), verts.astype(np.float32), tris.astype(np.int32), float(reach), self.native
        )
        idx = np.nonzero(hit)[0]
        if not len(idx):
            return None
        cp = np.asarray(cp[idx], dtype=np.float64)
        n = np.asarray(normal[idx], dtype=np.float64)
        n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1.0e-12)
        if closed:
            # Near an edge or a corner two faces are equally near and either normal could come back; the line from
            # the surface to the point is the same for both. A point inside (behind its face) is pushed back out.
            diff = pts[idx] - cp
            dist = np.linalg.norm(diff, axis=1)
            behind = (diff * n).sum(-1) < 0.0
            line = diff / np.maximum(dist, 1.0e-12)[:, None]
            n = np.where((dist > 1.0e-6)[:, None], np.where(behind[:, None], -line, line), n)
        else:
            # an open surface (a floor): the side of the body's centre is outside
            side = np.sign(((self.x[a] - cp) * n).sum(-1))
            n *= np.where(side == 0.0, 1.0, side)[:, None]
        if b >= 0:
            point0 = quat.rotate_inv(self.q[b], cp - self.x[b])
        else:
            point0 = cp
        k = len(idx)
        return (np.full(k, b, np.int64), np.full(k, a, np.int64), point0, body.samples[idx], n,
                np.full(k, margin), np.full(k, mu))

    def _contact_points(self, contacts, x, q):
        p1 = x[contacts.body1] + quat.rotate(q[contacts.body1], contacts.point1)
        world = contacts.body0 < 0
        b0 = np.where(world, 0, contacts.body0)
        p0 = np.where(world[:, None], contacts.point0, x[b0] + quat.rotate(q[b0], contacts.point0))
        return p0, p1

    def _contact_forces(self, contacts, x, q, force, torque, h):
        if not len(contacts.body1):
            return
        p0, p1 = self._contact_points(contacts, x, q)
        n = contacts.normal
        distance = (n * (p1 - p0)).sum(-1) - contacts.margin
        r = CONTACT_RADIUS
        pen = np.maximum(r - distance, 0.0)
        load = self.k_contact * pen * pen / r
        f1 = load[:, None] * n
        # friction: smoothed Coulomb on the slip of the substep, with the load frozen
        s0, s1 = self._start_points
        slip = (p1 - s1) - (p0 - s0)
        tangent = slip - (slip * n).sum(-1, keepdims=True) * n
        size = np.sqrt((tangent * tangent).sum(-1) + 1.0e-24)
        eps = FRICTION_VELOCITY * h
        ratio = np.minimum(size / eps, 1.0)
        dwork = np.where(size < eps, 2.0 * ratio - ratio * ratio, 1.0)
        f1 -= (contacts.friction * load * dwork / size)[:, None] * tangent
        active = load > 0.0
        f1 = np.where(active[:, None], f1, 0.0)
        a = contacts.body1
        np.add.at(force, a, f1)
        np.add.at(torque, a, quat.cross(p1 - x[a], f1))
        on_body = contacts.body0 >= 0
        b = contacts.body0[on_body]
        np.add.at(force, b, -f1[on_body])
        np.add.at(torque, b, quat.cross(p0[on_body] - x[b], -f1[on_body]))

    # -- the step --------------------------------------------------------------------------------------------
    def forces(self, x, q, h):
        n = len(self.bodies)
        force = np.zeros((n, 3))
        torque = np.zeros((n, 3))
        free = self.free
        if free.any():
            force[free] = (self.mass[free] / (h * h))[:, None] * (self._target_x[free] - x[free])
            theta = quat.log(quat.relative(q[free], self._target_q[free]))
            tau = np.einsum("bij,bj->bi", self.inertia[free], theta) / (h * h)
            torque[free] = quat.rotate(q[free], tau)
        self._joint_forces(x, q, force, torque, h)
        self._contact_forces(self._contacts, x, q, force, torque, h)
        force[~free] = 0.0
        torque[~free] = 0.0
        return force, torque

    def kinematic_pose(self, i, matrix):
        body = self.bodies[i]
        r = polar_rotation(matrix) @ body.rest_rotation.T
        return (np.asarray(matrix, dtype=np.float64) @ np.append(body.com_item, 1.0))[:3], quat.from_matrix(r)

    def step(self, h, kinematic=None, colliders=()):
        """One substep of ``h`` seconds. ``kinematic``: {body index: item world matrix at the substep end};
        ``colliders``: [ColliderSurface] at the substep end."""
        s = self.settings
        g = np.array([0.0, -s.gravity, 0.0])
        free = self.free
        x0, q0, v0 = self.x.copy(), self.q.copy(), self.v.copy()
        for i, m in (kinematic or {}).items():
            self.x[i], self.q[i] = self.kinematic_pose(i, m)
        # inertial target: the free motion with gravity and the spin (gyroscopic torque in the body frame)
        target_x = self.x + h * (self.v + h * g)
        momentum = np.einsum("bij,bj->bi", self.inertia, self.w)
        spin = self.w + h * np.linalg.solve(self.inertia, (-quat.cross(self.w, momentum))[..., None])[..., 0]
        increment = np.concatenate((0.5 * h * spin, np.ones((len(spin), 1))), -1)
        target_q = quat.normalize(quat.mul(self.q, increment))
        self._target_x = np.where(free[:, None], target_x, self.x)
        self._target_q = np.where(free[:, None], target_q, self.q)
        # start pose (friction slip, drive damping) and the joint coordinates at the step start
        lin, ang = self._joint_coordinates(self.x, self.q)
        raw = self._dof_raw(lin, ang)
        self._start_dof = self._continuous(raw, self.dof_value, self.dof_angular)
        self._set_drives(self.time + h, h)
        self._contacts = self._find_contacts(colliders, h)
        self._start_points = self._contact_points(self._contacts, self.x, self.q)
        # first iterate: the free motion with the gravity the body followed in its last step
        x = np.where(free[:, None], self.x + h * (self.v + h * self.adaptive[:, None] * g), self.x)
        q = self._target_q.copy()
        start_x = self.x.copy()
        for k in range(max(1, int(s.iterations))):
            force, torque = self.forces(x, q, h)
            update = self.optimizer.iterate(q, force, torque, first=(k == 0))
            x = x + update[:, :3]
            q = quat.normalize(quat.mul(quat.exp(update[:, 3:]), q))
            self.optimizer.commit()
        # finish: velocities from the motion over the step
        v_new = (x - start_x) / h
        w_new = quat.log(quat.relative(self.q, q)) / h
        gg = float(g @ g)
        if gg > 0.0:
            acceleration = (v_new - v0) / h
            self.adaptive = np.where(free, np.clip(acceleration @ g / gg, 0.0, 1.0), 0.0)
        kin = ~free
        self.v = np.where(free[:, None], v_new, np.where(kin[:, None], (self.x - x0) / h, 0.0))
        self.w = np.where(free[:, None], w_new, quat.log(quat.relative(q0, self.q)) / h)
        self.x = np.where(free[:, None], x, self.x)
        self.q = np.where(free[:, None], q, self.q)
        lin, ang = self._joint_coordinates(self.x, self.q)
        self.dof_value = self._continuous(self._dof_raw(lin, ang), self._start_dof, self.dof_angular)
        self.time += h

    def world_points(self, i, x=None, q=None):
        b = self.bodies[i]
        x = self.x[i] if x is None else x
        q = self.q[i] if q is None else q
        return x + quat.rotate(q, b.verts)

    def energy_terms(self, h):
        """Joint error of the current pose, for tests: (largest constrained anchor gap m, largest turn rad)."""
        lin, ang = self._joint_coordinates(self.x, self.q)
        eye = np.eye(3)
        con_lin = np.einsum("jab,jb->ja", eye - self.free_lin, lin)
        con_ang = np.einsum("jab,jb->ja", eye - self.free_ang, ang)
        return (float(np.abs(con_lin).max()) if len(lin) else 0.0, float(np.abs(con_ang).max()) if len(ang) else 0.0)

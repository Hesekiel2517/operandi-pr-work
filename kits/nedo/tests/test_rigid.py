"""Headless tests of the kit's rigid bodies (NeDO rigid), no Operandi needed.

    python3 kits/nedo/tests/test_rigid.py
    NEDO_RIGID_WEIGHTS=/path/to/nedo_rigid.pt python3 kits/nedo/tests/test_rigid.py

The kit ships no weights. Without NEDO_RIGID_WEIGHTS only the tests that need no network run (inputs, history,
mass, joint forces). tests/reference/*.npz are tensors recorded by newton-neural's tests (Copyright The Newton
Developers, Apache-2.0), converted to NumPy; see tests/reference/NOTICE.md.
"""
from __future__ import annotations

import math
import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "python"))

import numpy as np  # noqa: E402

from nedo.rigidbody import quat  # noqa: E402
from nedo.rigidbody.network import Graph, load_rigid_network  # noqa: E402
from nedo.rigidbody.optimizer import RigidOptimizer, rigid_features  # noqa: E402
from nedo.rigidbody.world import (  # noqa: E402
    ColliderSurface,
    JointSpec,
    RigidMaterial,
    RigidSettings,
    RigidWorld,
    mass_properties,
)

HERE = os.path.dirname(os.path.abspath(__file__))
REFERENCE = os.path.join(HERE, "reference")
WEIGHTS = os.environ.get("NEDO_RIGID_WEIGHTS", "")
NATIVE = os.environ.get("NEDO_NATIVE", "1") != "0"
H = 1.0 / 240.0


def box(center, half):
    v = np.array([[x, y, z] for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)], float) * half + center
    quads = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    tris = [t for a, b, c, d in quads for t in ((a, b, c), (a, c, d))]
    return v, np.array(tris)


FLOOR = ColliderSurface(np.array([[-5, 0, -5], [5, 0, -5], [5, 0, 5], [-5, 0, 5]], float),
                        np.array([[0, 2, 1], [0, 3, 2]]), 0.0, False)


def native():
    if not NATIVE:
        return None
    try:
        from nedo.core.native_bridge import get_native_backend
        return get_native_backend()
    except Exception:
        return None


class FakeNetwork:
    """Settings of the real network, for tests that never call it."""
    history_window = 3
    initial_log_scale = np.log(np.array([1.0e-4, 1.0e-4], np.float32))
    carry_radius = math.log(1.0e8)


class Inputs(unittest.TestCase):
    """The parts that need no weights, against newton-neural's recorded tensors."""

    def setUp(self):
        self.ref = np.load(os.path.join(REFERENCE, "nedo_rigid_parity.npz"))

    def test_features(self):
        r = self.ref
        free = ~r["kinematic"]
        f = rigid_features(r["gradient"], r["last_gradient"], r["last_update"], r["older"], free, r["object"],
                           int(r["object"].max()) + 1)
        self.assertEqual(f.shape, (7, 42))
        self.assertLess(np.abs(f - r["features"]).max(), 1.0e-5)

    def test_history_transport(self):
        r = self.ref
        o = RigidOptimizer(FakeNetwork(), r["pairs"], ~r["kinematic"], r["object"], r["world"])
        o.rotation = r["old_q"].copy()
        o.last_gradient, o.last_update, o.older = r["last_gradient"].copy(), r["last_update"].copy(), r["older"].copy()
        o.transport(r["new_q"])
        for name in ("last_gradient", "last_update", "older"):
            expected = r["moved_" + name]
            self.assertLess(np.abs(getattr(o, name) - expected).max() / np.abs(expected).max(), 1.0e-5, name)


class Mass(unittest.TestCase):
    def test_box(self):
        v, t = box(np.array([1.0, 2.0, 3.0]), np.array([0.1, 0.2, 0.3]))
        m, c, inertia = mass_properties(v, t, 1000.0)
        self.assertAlmostEqual(m, 1000.0 * 0.2 * 0.4 * 0.6, places=6)
        np.testing.assert_allclose(c, [1, 2, 3], atol=1e-12)
        a, b, cc = 0.2, 0.4, 0.6
        np.testing.assert_allclose(np.diag(inertia), m / 12 * np.array([b * b + cc * cc, a * a + cc * cc, a * a + b * b]),
                                   rtol=1e-9)
        self.assertLess(np.abs(inertia - np.diag(np.diag(inertia))).max(), 1e-12)

    def test_inward_winding(self):
        v, t = box(np.zeros(3), np.full(3, 0.5))
        self.assertAlmostEqual(mass_properties(v, t[:, ::-1], 1.0)[0], 1.0, places=9)

    def test_open_mesh_refused(self):
        v, t = box(np.zeros(3), np.full(3, 0.5))
        with self.assertRaises(ValueError):
            RigidWorld(FakeNetwork(), [(1, v, t[:-2], RigidMaterial(), np.eye(4))], [])


class JointForces(unittest.TestCase):
    """The force of a distance joint against the gradient newton-neural recorded from its training objective."""

    def test_distance_joint(self):
        r = np.load(os.path.join(REFERENCE, "nedo_distance_joint_parity.npz"))
        n = len(r["body_q"])
        bodies = []
        for b in range(n):
            v, t = box(np.zeros(3), np.full(3, 0.05))
            bodies.append((b, v, t, RigidMaterial(), np.eye(4)))
        joints = [JointSpec("distance", None if r["joint_parent"][j] < 0 else int(r["joint_parent"][j]),
                            int(r["joint_child"][j]), np.eye(4)) for j in range(len(r["joint_type"]))]
        w = RigidWorld(FakeNetwork(), bodies, joints)
        pos, rot, com = r["body_q"][:, :3], r["body_q"][:, 3:], r["body_com"]
        w.x = pos + quat.rotate(rot, com)
        w.q = rot.copy()
        for j in range(len(joints)):
            p, c = int(r["joint_parent"][j]), int(r["joint_child"][j])
            xp = r["joint_X_p"][j, :3].astype(np.float64)
            w.j_xp[j] = xp - com[p] if p >= 0 else xp
            w.j_qp[j] = [0, 0, 0, 1]
            w.j_xc[j] = r["joint_X_c"][j, :3] - com[c]
            dof = int(r["joint_qd_start"][j])
            lo, hi = float(r["joint_limit_lower"][dof]), float(r["joint_limit_upper"][dof])
            w.d_lo[j] = max(lo, 0.0)
            w.d_hi[j] = hi if hi >= 0.0 else np.inf
        w.k_lin = float(r["linear_ke"])
        force, torque = np.zeros((n, 3)), np.zeros((n, 3))
        w._joint_forces(w.x, w.q, force, torque, float(r["dt"]))
        np.testing.assert_allclose(force, r["force_undamped"], atol=2.0e-2)
        np.testing.assert_allclose(torque, r["torque_undamped"], atol=5.0e-3)

    def test_hinge_force_is_the_energy_gradient(self):
        """Joint forces are minus the derivative of the joint energy, checked by finite differences."""
        rng = np.random.default_rng(3)
        bodies = [(k, *box(np.array([0.3 * k, 1.0, 0.0]), np.full(3, 0.05)), RigidMaterial(), np.eye(4))
                  for k in range(2)]
        frame = np.eye(4)
        frame[:3, 3] = [0.15, 1.0, 0.0]
        frame[:3, :3] = quat.to_matrix(quat.normalize(rng.normal(size=4)))
        for kind in ("hinge", "slider", "ball", "weld"):
            spec = JointSpec(kind, 0, 1, frame, lower=-0.1, upper=0.1, motor="position", target=0.05)
            w = RigidWorld(FakeNetwork(), bodies, [spec])
            w._start_dof = w.dof_value.copy()
            w._set_drives(0.0, H)
            x = w.x + rng.normal(scale=0.01, size=w.x.shape)
            q = quat.normalize(quat.mul(quat.exp(rng.normal(scale=0.3, size=(2, 3))), w.q))

            def energy(x, q):
                lin, ang = w._joint_coordinates(x, q)
                eye = np.eye(3)
                cl = np.einsum("jab,jb->ja", eye - w.free_lin, lin)
                ca = np.einsum("jab,jb->ja", eye - w.free_ang, ang)
                e = 0.5 * w.k_lin * (cl * cl).sum() + 0.5 * w.k_ang * (ca * ca).sum()
                if len(w.dof_joint):
                    value = w._continuous(w._dof_raw(lin, ang), w._start_dof, w.dof_angular)
                    inside = np.clip(value, w.dof_lo, w.dof_hi)
                    k_lim = np.where(w.dof_angular, w.k_ang, w.k_lin)
                    ke, kd, target = w._drive
                    e += (0.5 * k_lim * (value - inside) ** 2).sum()
                    e += (0.5 * ke * (inside - np.clip(target, w.dof_lo, w.dof_hi)) ** 2).sum()
                    e += (0.5 * kd / H * (inside - w._start_dof) ** 2).sum()
                return e

            force, torque = np.zeros((2, 3)), np.zeros((2, 3))
            w._joint_forces(x, q, force, torque, H)
            eps = 1.0e-6
            for b in range(2):
                for a in range(3):
                    d = np.zeros((2, 3))
                    d[b, a] = eps
                    fd = -(energy(x + d, q) - energy(x - d, q)) / (2 * eps)
                    self.assertAlmostEqual(force[b, a], fd, delta=1e-3 * max(1.0, abs(fd)), msg=f"{kind} force")
                    qp = quat.normalize(quat.mul(quat.exp(d), q))
                    qm = quat.normalize(quat.mul(quat.exp(-d), q))
                    fd = -(energy(x, qp) - energy(x, qm)) / (2 * eps)
                    self.assertAlmostEqual(torque[b, a], fd, delta=1e-3 * max(1.0, abs(fd)), msg=f"{kind} torque")


@unittest.skipUnless(WEIGHTS, "set NEDO_RIGID_WEIGHTS to a NeDO rigid weights file")
class Simulation(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.net = load_rigid_network(WEIGHTS)
        cls.native = native()

    def world(self, bodies, joints=(), **settings):
        return RigidWorld(self.net, bodies, list(joints), RigidSettings(**settings), native=self.native)

    def test_network_parity(self):
        r = np.load(os.path.join(REFERENCE, "nedo_rigid_parity.npz"))
        world = r["world"]
        d, s = self.net.forward(r["features"], Graph(r["pairs"], len(world), world),
                                r["log_scale"].astype(np.float32))
        self.assertLess(np.abs(d - r["direction"]).max(), 1.0e-4)
        self.assertLess(np.abs(s - r["new_log_scale"]).max(), 1.0e-4)
        free = ~r["kinematic"]
        update = np.exp(s)[world].repeat(3, axis=-1) * d
        self.assertLess(np.abs(update[free] / r["update"][free] - 1.0).max(), 1.0e-3)

    def test_box_rests_on_floor(self):
        v, t = box(np.array([0.0, 0.5, 0.0]), np.full(3, 0.1))
        w = self.world([(1, v, t, RigidMaterial(500, 0.5), np.eye(4))])
        for _ in range(240):
            w.step(H, None, [FLOOR])
        self.assertGreater(w.x[0, 1], 0.1)        # above the floor
        self.assertLess(w.x[0, 1], 0.1 + 0.006)   # within the contact radius
        self.assertLess(np.linalg.norm(w.v[0]), 0.05)

    def test_stack_stands(self):
        bodies = [(k, *box(np.array([0.01 * k, 0.1 + 0.21 * k, 0.0]), np.full(3, 0.1)), RigidMaterial(500, 0.6),
                   np.eye(4)) for k in range(3)]
        w = self.world(bodies)
        for _ in range(480):
            w.step(H, None, [FLOOR])
        np.testing.assert_allclose(w.x[:, 1], [0.104, 0.309, 0.514], atol=0.005)
        self.assertLess(np.abs(w.x[:, [0, 2]] - [[0, 0], [0.01, 0], [0.02, 0]]).max(), 0.03)

    def test_pendulum(self):
        v, t = box(np.array([0.3, 1.0, 0.0]), np.array([0.05, 0.02, 0.02]))
        frame = np.eye(4)
        frame[:3, :3] = [[1, 0, 0], [0, 0, -1], [0, 1, 0]]   # the joint's Y axis is world Z
        frame[:3, 3] = [0, 1, 0]
        w = self.world([(1, v, t, RigidMaterial(1000, 0.5), np.eye(4))], [JointSpec("hinge", None, 1, frame)])
        lowest = 1.0
        for _ in range(240):
            w.step(H)
            lowest = min(lowest, w.x[0, 1])
            self.assertAlmostEqual(np.linalg.norm(w.x[0] - [0, 1, 0]), 0.3, delta=1e-3)
            self.assertLess(abs(w.x[0, 2]), 1e-3)
        self.assertAlmostEqual(lowest, 0.7, delta=0.01)

    def test_motors(self):
        frame = np.eye(4)
        frame[:3, 3] = [0, 1, 0]
        v, t = box(np.array([0.0, 1.0, 0.0]), np.full(3, 0.05))
        w = self.world([(1, v, t, RigidMaterial(500, 0.5), np.eye(4))],
                       [JointSpec("slider", None, 1, frame, motor="oscillate", amplitude=0.2, period=1.0)])
        ys = []
        for _ in range(240):
            w.step(H)
            ys.append(w.x[0, 1])
        self.assertAlmostEqual(max(ys), 1.2, delta=0.01)
        self.assertAlmostEqual(min(ys), 0.8, delta=0.01)
        v, t = box(np.array([0.0, 1.0, 0.0]), np.array([0.2, 0.02, 0.05]))
        w = self.world([(1, v, t, RigidMaterial(500, 0.5), np.eye(4))],
                       [JointSpec("hinge", None, 1, frame, motor="speed", speed=math.pi / 2)])
        for _ in range(480):
            w.step(H)
        self.assertAlmostEqual(math.degrees(w.dof_value[0]), 180.0, delta=1.0)   # past half a turn

    def test_limits(self):
        v, t = box(np.array([0.3, 1.0, 0.0]), np.array([0.05, 0.02, 0.02]))
        frame = np.eye(4)
        frame[:3, :3] = [[1, 0, 0], [0, 0, -1], [0, 1, 0]]
        frame[:3, 3] = [0, 1, 0]
        w = self.world([(1, v, t, RigidMaterial(1000, 0.5), np.eye(4))],
                       [JointSpec("hinge", None, 1, frame, lower=-math.radians(30), upper=math.radians(30))])
        for _ in range(240):
            w.step(H)
        self.assertGreater(math.degrees(w.dof_value[0]), -32.0)

    def test_chain_and_distance(self):
        bodies, joints = [], []
        for k in range(3):
            v, t = box(np.array([0.2 * (k + 1), 1.0, 0.0]), np.array([0.08, 0.02, 0.02]))
            bodies.append((k + 1, v, t, RigidMaterial(800, 0.5), np.eye(4)))
            frame = np.eye(4)
            frame[:3, 3] = [0.2 * k + 0.1, 1.0, 0.0]
            joints.append(JointSpec("ball" if k else "weld", k if k else None, k + 1, frame))
        w = self.world(bodies, joints)
        for _ in range(240):
            w.step(H)
        gap, turn = w.energy_terms(H)
        self.assertLess(gap, 2e-3)
        self.assertLess(turn, 2e-2)
        self.assertLess(w.x[2, 1], 0.9)    # the ball joints let the end hang down
        v, t = box(np.array([0.5, 1.0, 0.0]), np.full(3, 0.03))
        frame = np.eye(4)
        frame[:3, 3] = [0, 1, 0]
        w = self.world([(1, v, t, RigidMaterial(500, 0.5), np.eye(4))],
                       [JointSpec("distance", None, 1, frame, upper=0.5)])
        for _ in range(240):
            w.step(H)
        self.assertAlmostEqual(np.linalg.norm(w.x[0] - [0, 1, 0]), 0.5, delta=2e-3)

    def test_kinematic_parent(self):
        """A joint to a mesh that is no rigid body: the mesh follows its item, the child follows the joint."""
        pv, pt = box(np.array([0.0, 1.0, 0.0]), np.full(3, 0.05))
        cv, ct = box(np.array([0.0, 0.8, 0.0]), np.full(3, 0.05))
        frame = np.eye(4)
        frame[:3, 3] = [0, 0.9, 0]
        w = self.world([(2, cv, ct, RigidMaterial(500, 0.5), np.eye(4)), (1, pv, pt, None, np.eye(4))],
                       [JointSpec("weld", 1, 2, frame)])
        for k in range(240):
            m = np.eye(4)
            m[0, 3] = 0.5 * (k + 1) * H     # the parent moves along X at 0.5 m/s
            w.step(H, {1: m})
        self.assertAlmostEqual(w.x[1, 0], 0.5, delta=1e-6)
        self.assertAlmostEqual(w.x[0, 0], 0.5, delta=5e-3)
        self.assertAlmostEqual(w.x[0, 1], 0.8, delta=5e-3)


CLOTH_WEIGHTS = os.environ.get("NEDO_WEIGHTS", "")


@unittest.skipUnless(WEIGHTS and CLOTH_WEIGHTS, "set NEDO_RIGID_WEIGHTS and NEDO_WEIGHTS")
class WithCloth(unittest.TestCase):
    """Rigid bodies in a Session: joined to a mesh that moves, falling onto a collider, under a cloth."""

    def test_cloth_on_a_falling_box(self):
        sys.path.insert(0, HERE)
        from test_nedo import FakeHost, grid
        from nedo.session import Material, Session, Settings, load_network

        bv, bt = box(np.array([0.0, 0.4, 0.0]), np.full(3, 0.1))
        floor = (np.array([[-2, 0, -2], [2, 0, -2], [2, 0, 2], [-2, 0, 2]], np.float32), [[0, 3, 2, 1]])
        cloth = grid(12, 0.5, 0.6)
        host = FakeHost({1: (bv.astype(np.float32), bt.tolist()), 2: floor, 3: cloth})
        session = Session(host, load_network(CLOTH_WEIGHTS), [(3, Material())], [(2, 0.0)], Settings(),
                          use_native=NATIVE, rigids=[(1, RigidMaterial(500, 0.5))],
                          rigid_network=load_rigid_network(WEIGHTS))
        frames = session.run(0, 36)
        box_y = frames[1][-1][:, 1]
        self.assertAlmostEqual(box_y.min(), 0.0, delta=0.008)         # the box landed on the floor
        cloth_y = frames[3][-1][:, 1]
        self.assertGreater(cloth_y.max(), 0.2)                         # the cloth lies on the box
        self.assertLess(cloth_y.min(), 0.15)                           # and hangs down its sides
        top = np.abs(frames[3][-1][:, [0, 2]]).max(1) < 0.08
        self.assertTrue(np.all(cloth_y[top] > box_y.max() - 0.005))  # no cloth point inside the box top

    def test_joint_to_an_animated_mesh(self):
        sys.path.insert(0, HERE)
        from test_nedo import FakeHost
        from nedo.session import Session, Settings

        pv, pt = box(np.array([0.0, 1.0, 0.0]), np.full(3, 0.05))
        cv, ct = box(np.array([0.0, 0.7, 0.0]), np.array([0.02, 0.1, 0.02]))
        loc = np.eye(4)
        loc[:3, 3] = [0.0, 0.95, 0.0]

        def mover(seconds):
            m = np.eye(4)
            m[0, 3] = 0.5 * seconds
            return m

        host = FakeHost({1: (pv.astype(np.float32), pt.tolist()), 2: (cv.astype(np.float32), ct.tolist())},
                        worlds={1: mover, 9: lambda s: loc})
        spec = JointSpec("ball", 1, 2, None)
        session = Session(host, None, [], [], Settings(), use_native=NATIVE, rigids=[(2, RigidMaterial(500, 0.5))],
                          joints=[(spec, 9)], rigid_network=load_rigid_network(WEIGHTS))
        frames = session.run(0, 48)
        top = frames[2][-1][:, 1].max()
        self.assertAlmostEqual(top, 0.8, delta=0.01)       # still hangs from the joint
        self.assertGreater(frames[2][-1][:, 0].mean(), 0.5)  # dragged along (lags, then swings)


if __name__ == "__main__":
    unittest.main(verbosity=2)

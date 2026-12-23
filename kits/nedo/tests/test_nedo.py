"""Headless tests of the NeDO kit's own code (no Operandi needed).

    python3 kits/nedo/tests/test_nedo.py            # without weights
    NEDO_WEIGHTS=/path/to/weights.npz python3 kits/nedo/tests/test_nedo.py

The kit ships no weights, so the simulation tests run only with
NEDO_WEIGHTS set. NEDO_NATIVE=0 forces the NumPy solver.
"""
from __future__ import annotations

import os
import sys
import tempfile
import time
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "python"))

import numpy as np  # noqa: E402

from nedo import cache  # noqa: E402
from nedo.colliders import closest_on_triangles, is_closed  # noqa: E402
from nedo.core.collision import triangle_closest_point_batch  # noqa: E402
from nedo.session import Material, Session, Settings, finite, load_network, triangulate  # noqa: E402

WEIGHTS = os.environ.get("NEDO_WEIGHTS", "")
NATIVE = os.environ.get("NEDO_NATIVE", "1") != "0"


def grid(n, size, y):
    xs, zs = np.meshgrid(np.linspace(-size / 2, size / 2, n + 1), np.linspace(-size / 2, size / 2, n + 1))
    pts = np.stack([xs.ravel(), np.full(xs.size, y), zs.ravel()], 1).astype(np.float32)
    polys = [[i * (n + 1) + j, (i + 1) * (n + 1) + j, (i + 1) * (n + 1) + j + 1, i * (n + 1) + j + 1]
             for i in range(n) for j in range(n)]
    return pts, polys


def sphere(r, seg=24, rings=12, center=(0.0, 0.0, 0.0)):
    pts = [(0.0, r, 0.0)]
    for i in range(1, rings):
        th = np.pi * i / rings
        for j in range(seg):
            ph = 2 * np.pi * j / seg
            pts.append((r * np.sin(th) * np.cos(ph), r * np.cos(th), r * np.sin(th) * np.sin(ph)))
    pts.append((0.0, -r, 0.0))
    polys = []
    for j in range(seg):
        polys.append([0, 1 + (j + 1) % seg, 1 + j])
    for i in range(rings - 2):
        a, b = 1 + i * seg, 1 + (i + 1) * seg
        for j in range(seg):
            polys.append([a + j, a + (j + 1) % seg, b + (j + 1) % seg, b + j])
    last = len(pts) - 1
    base = 1 + (rings - 2) * seg
    for j in range(seg):
        polys.append([last, base + j, base + (j + 1) % seg])
    return np.asarray(pts, np.float32) + np.asarray(center, np.float32), polys


class FakeHost:
    """Meshes, matrices and maps without Operandi."""

    def __init__(self, meshes, fps=24.0, worlds=None, pins=None, moving=None):
        self.meshes = meshes                 # item -> (points, polygons)
        self._fps = fps
        self.worlds = worlds or {}           # item -> f(seconds) -> 4x4
        self.pins = pins or {}               # item -> (N,) weights
        self.moving = moving or {}           # item -> f(seconds) -> points

    def fps(self):
        return self._fps

    def base_mesh(self, item):
        return self.meshes[item]

    def world(self, item, seconds):
        f = self.worlds.get(item)
        return np.eye(4) if f is None else f(seconds)

    def evaluated(self, items, seconds):
        out = {}
        for i in items:
            pts, polys = self.meshes[i]
            if i in self.moving:
                pts = self.moving[i](seconds)
            out[i] = (pts, polys, self.world(i, seconds))
        return out

    def weights(self, item, name):
        return self.pins.get(item)


class Colliders(unittest.TestCase):
    def test_grid_query_finds_the_same_points_as_brute_force(self):
        rng = np.random.default_rng(1)
        verts, polys = sphere(0.3)
        tris = triangulate(polys)
        pts = rng.uniform(-0.4, 0.4, (500, 3)).astype(np.float32)
        hit, cp, n, face, bary = closest_on_triangles(pts, verts, tris, 0.05, native=None)
        a, b, c = (verts[tris[:, i]] for i in range(3))
        for k in np.nonzero(hit)[0][:60]:
            p = np.repeat(pts[k:k + 1], len(tris), 0)
            q, _ = triangle_closest_point_batch(a, b, c, p)
            d = np.linalg.norm(q - p, axis=1)
            self.assertAlmostEqual(float(d.min()), float(np.linalg.norm(cp[k] - pts[k])), places=5)
        far = np.linalg.norm(pts, axis=1)
        self.assertFalse(np.any(hit[(far < 0.2)]))   # well inside: out of reach
        # the face normal, as the sphere winds: outward
        self.assertTrue(np.all(np.einsum("ij,ij->i", cp[hit], n[hit]) > 0.0))
        self.assertTrue(is_closed(tris))
        self.assertFalse(is_closed(triangulate(grid(2, 1.0, 0.0)[1])))
        # barycentric weights rebuild the closest point
        t = tris[face[hit]]
        rebuilt = (verts[t[:, 0]] * bary[hit, :1] + verts[t[:, 1]] * bary[hit, 1:2] + verts[t[:, 2]] * bary[hit, 2:])
        self.assertLess(float(np.abs(rebuilt - cp[hit]).max()), 1e-4)


class Cache(unittest.TestCase):
    def test_a_cache_round_trips_and_blends_between_frames(self):
        pos = np.zeros((3, 2, 3), np.float32)
        pos[1, :, 1] = 1.0
        pos[2, :, 1] = 3.0
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "sub", "c.npz")
            cache.write(path, pos, 10, 24.0, 7)
            self.assertEqual(cache.read(path)["item"], 7)
            self.assertEqual(float(cache.sample(path, 10 / 24.0)[0, 1]), 0.0)
            self.assertAlmostEqual(float(cache.sample(path, 11.5 / 24.0)[0, 1]), 2.0, places=5)
            self.assertEqual(float(cache.sample(path, 0.0)[0, 1]), 0.0)     # before: first frame
            self.assertEqual(float(cache.sample(path, 99.0)[0, 1]), 3.0)    # after: last frame
            pos[2, :, 1] = 5.0
            time.sleep(0.01)
            cache.write(path, pos, 10, 24.0, 7)
            self.assertEqual(float(cache.sample(path, 99.0)[0, 1]), 5.0)    # a new bake is read


class Triangulate(unittest.TestCase):
    def test_quads_become_two_triangles_and_lines_are_left_out(self):
        tris = triangulate([[0, 1, 2, 3], [4, 5], [6, 7, 8]])
        self.assertEqual(tris.tolist(), [[0, 1, 2], [0, 2, 3], [6, 7, 8]])


@unittest.skipUnless(WEIGHTS, "set NEDO_WEIGHTS to a NeDO weights file")
class Simulation(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.net = load_network(WEIGHTS)

    def _run(self, host, cloths, colliders, frames, **settings):
        s = Session(host, self.net, cloths, colliders, Settings(**settings), use_native=NATIVE)
        out = s.run(0, frames)
        return s, out

    def test_a_cloth_drapes_over_a_sphere_and_rests_on_the_floor(self):
        cloth_pts, cloth_polys = grid(24, 1.2, 0.45)
        ball, ball_polys = sphere(0.25, center=(0.0, 0.0, 0.0))
        floor, floor_polys = grid(1, 4.0, -0.25)
        host = FakeHost({1: (cloth_pts, cloth_polys), 2: (ball, ball_polys), 3: (floor, floor_polys)})
        s, out = self._run(host, [(1, Material())], [(2, 0.0), (3, 0.0)], 48)
        self.assertTrue(finite(out))
        last = out[1][-1]
        self.assertEqual(out[1].shape, (49, len(cloth_pts), 3))
        self.assertLess(float(last[:, 1].mean()), 0.3, "the cloth fell")
        self.assertGreater(float(last[:, 1].min()), -0.25 - 0.01, "nothing under the floor")
        r = np.linalg.norm(last, axis=1)
        self.assertGreater(float(r.min()), 0.25 - 0.01, "nothing inside the ball")
        centre = np.argmin(np.linalg.norm(cloth_pts[:, [0, 2]], axis=1))
        self.assertGreater(float(last[centre, 1]), 0.2, "the middle stays on top of the ball")
        print("\n  drape: %d frames, %.1f fps, %s" % (48, 48 / s.seconds, s.backend()))

    def test_pinned_points_follow_the_cloth_item(self):
        cloth_pts, cloth_polys = grid(12, 1.0, 0.0)
        pins = np.zeros(len(cloth_pts), np.float32)
        top = cloth_pts[:, 2] < -0.49
        pins[top] = 1.0

        def world(t):
            m = np.eye(4)
            m[0, 3] = 0.5 * t      # the item moves along X
            return m
        host = FakeHost({1: (cloth_pts, cloth_polys)}, worlds={1: world}, pins={1: pins})
        s, out = self._run(host, [(1, Material())], [], 24)
        self.assertTrue(finite(out))
        # item space: the pinned row stays where it was, the rest swings
        # down (a pendulum: lowest about half a second in)
        for f in out[1]:
            self.assertLess(float(np.abs(f[top] - cloth_pts[top]).max()), 1e-4)
        self.assertLess(float(out[1][13][~top][:, 1].min()), -0.7)

    def test_a_cloth_dropped_on_a_thin_floor_stays_on_it(self):
        # An open collider: one quad, wound downwards (the cloth comes from
        # the back of its faces) and hit at about 1 m/s.
        cloth_pts, cloth_polys = grid(16, 1.0, 0.0)
        floor, floor_polys = grid(1, 3.0, -0.05)
        host = FakeHost({1: (cloth_pts, cloth_polys), 2: (floor, floor_polys)})
        s, out = self._run(host, [(1, Material())], [(2, 0.0)], 24)
        self.assertTrue(finite(out))
        self.assertGreater(float(out[1][:, :, 1].min()), -0.05 - 0.005)

    def test_a_moving_collider_pushes_the_cloth(self):
        cloth_pts, cloth_polys = grid(16, 1.0, 0.0)
        floor, floor_polys = grid(1, 3.0, -0.05)

        def lift(t):
            p = floor.copy()
            p[:, 1] += 0.5 * t          # the floor rises at 0.5 m/s
            return p
        host = FakeHost({1: (cloth_pts, cloth_polys), 2: (floor, floor_polys)}, moving={2: lift})
        s, out = self._run(host, [(1, Material())], [(2, 0.0)], 24)
        self.assertTrue(finite(out))
        self.assertGreater(float(out[1][-1][:, 1].mean()), 0.3, "carried up by the floor")


if __name__ == "__main__":
    unittest.main(verbosity=2)

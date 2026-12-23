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
from nedo.session import Material, Session, Settings, SoftMaterial, finite, load_network, triangulate  # noqa: E402
from nedo.tetra import build_cage, inside, skin_points  # noqa: E402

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


class Cage(unittest.TestCase):
    def test_a_sphere_cage_holds_every_point_and_its_volume(self):
        verts, polys = sphere(0.3)
        tris = triangulate(polys)
        nodes, tets, st, sw = build_cage(verts, tris, 10)
        self.assertTrue(np.all(sw >= -1e-6))
        self.assertLess(float(np.abs(sw.sum(1) - 1).max()), 1e-5)
        self.assertLess(float(np.abs(skin_points(nodes, st, sw) - verts).max()), 1e-5)
        c = nodes[tets].astype(np.float64)
        vol = np.abs(np.linalg.det(np.transpose(c[:, 1:] - c[:, :1], (0, 2, 1)))).sum() / 6
        self.assertGreater(vol, 4 / 3 * np.pi * 0.3 ** 3 * 0.9)   # at least the ball, a bit more
        self.assertLess(vol, 4 / 3 * np.pi * 0.3 ** 3 * 1.8)

    def test_inside_a_closed_mesh(self):
        verts, polys = sphere(0.3)
        tris = triangulate(polys).astype(np.int64)
        got = inside(np.array([[0, 0, 0], [0.2, 0.1, 0], [0.5, 0, 0], [0, 0.31, 0]]), verts, tris)
        self.assertEqual(got.tolist(), [True, True, False, False])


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

    def test_pin_to_target_follows_a_moving_deforming_mesh(self):
        """Pins bound to a target: it moves and stretches along X; the pinned row keeps to it."""
        cloth_pts, cloth_polys = grid(12, 1.0, 0.0)
        pins = np.zeros(len(cloth_pts), np.float32)
        top = cloth_pts[:, 2] < -0.49
        pins[top] = 1.0
        bar, bar_polys = grid(4, 1.2, 0.01)          # a plane 1 cm above the pinned row

        def moving(t):
            p = bar.copy()
            p[:, 0] = p[:, 0] * (1.0 + 0.5 * t) + 0.5 * t
            return p
        host = FakeHost({1: (cloth_pts, cloth_polys), 2: (bar, bar_polys)}, pins={1: pins}, moving={2: moving})
        s = Session(host, self.net, [(1, Material())], [], Settings(), use_native=NATIVE, pin_targets={1: 2})
        out = s.run(0, 24)
        self.assertTrue(finite(out))
        expect = cloth_pts[top].copy()
        expect[:, 0] = expect[:, 0] * 1.5 + 0.5      # after one second
        self.assertLess(float(np.abs(out[1][-1][top] - expect).max()), 2e-3)
        self.assertLess(float(out[1][-1][~top][:, 1].min()), -0.2)   # the rest swings down

    def test_wind_pushes_a_cloth(self):
        cloth_pts, cloth_polys = grid(10, 0.5, 0.0)
        # a vertical sheet across the wind (it blows along +Z)
        cloth_pts = cloth_pts[:, [0, 2, 1]].copy()
        host = FakeHost({1: (cloth_pts, cloth_polys)})
        s, out = self._run(host, [(1, Material())], [], 12, gravity=0.0, wind=(0.0, 0.0, 1.0), wind_strength=5.0)
        self.assertTrue(finite(out))
        self.assertGreater(float(out[1][-1][:, 2].mean()), 0.02)

    def test_a_cloth_torn_apart_loses_polygons(self):
        cloth_pts, cloth_polys = grid(8, 0.4, 0.0)
        left, right = cloth_pts[:, 0] < -0.19, cloth_pts[:, 0] > 0.19
        pins = (left | right).astype(np.float32)
        host = FakeHost({1: (cloth_pts, cloth_polys)}, pins={1: pins})
        moving = {1: lambda t: np.eye(4)}
        host.worlds = moving
        s = Session(host, self.net, [(1, Material())], [], Settings(gravity=0.0, tearing=True, tear_threshold=1.5),
                    use_native=NATIVE)
        # pull the right edge away: move its pins by hand through a target per frame
        s.start(0)
        b = s.bodies[0]
        moved = right[b.pin_index]
        for f in range(12):
            b.pin_local[moved] += np.array([0.05, 0.0, 0.0], np.float32)
            s.step()
        torn = s.torn_polygons()
        self.assertIn(1, torn)
        self.assertTrue(np.any(torn[1] >= 0))
        self.assertTrue(np.all(torn[1] < 13))
        from nedo import cache
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "c.npz")
            cache.write(path, np.stack(b.frames[1]), 0, 24.0, 1, torn=torn[1])
            self.assertFalse(cache.torn_at(path, 0.0).any())
            self.assertEqual(int(cache.torn_at(path, 1.0).sum()), int((torn[1] >= 0).sum()))

    def test_a_cloth_dropped_on_a_thin_floor_stays_on_it(self):
        # An open collider: one quad, wound downwards (the cloth comes from
        # the back of its faces) and hit at about 1 m/s.
        cloth_pts, cloth_polys = grid(16, 1.0, 0.0)
        floor, floor_polys = grid(1, 3.0, -0.05)
        host = FakeHost({1: (cloth_pts, cloth_polys), 2: (floor, floor_polys)})
        s, out = self._run(host, [(1, Material())], [(2, 0.0)], 24)
        self.assertTrue(finite(out))
        self.assertGreater(float(out[1][:, :, 1].min()), -0.05 - 0.005)

    def _two_layers(self, top_material):
        low, polys = grid(14, 1.0, 0.0)
        high = low + np.array([0.0, 0.03, 0.0], np.float32)
        floor, floor_polys = grid(1, 3.0, -0.05)
        ball, ball_polys = sphere(0.2, center=(0.0, -0.2, 0.0))
        host = FakeHost({1: (low, polys), 2: (high, polys), 3: (ball, ball_polys), 4: (floor, floor_polys)})
        s, out = self._run(host, [(1, Material()), (2, top_material)], [(3, 0.0), (4, 0.0)], 30)
        self.assertTrue(finite(out))
        return s, out

    def test_two_cloths_of_one_material_are_one_solve_and_stay_apart(self):
        s, out = self._two_layers(Material())
        self.assertEqual(len(s.bodies), 1)
        gap = out[2][-1][:, 1] - out[1][-1][:, 1]     # same grid: point above point
        self.assertGreater(float(np.median(gap)), 0.0)
        self.assertGreater(float(np.percentile(gap, 5)), -0.002)

    def test_two_cloths_of_two_materials_collide_through_each_other(self):
        s, out = self._two_layers(Material(density=0.3))
        self.assertEqual(len(s.bodies), 2)
        gap = out[2][-1][:, 1] - out[1][-1][:, 1]
        self.assertGreater(float(np.median(gap)), 0.0)
        self.assertGreater(float(np.percentile(gap, 5)), -0.002)

    def test_sewing_lines_pull_two_strips_together(self):
        a, pa = grid(6, 0.5, 0.0)
        pts = np.concatenate([a, a + np.array([0.0, 0.0, 0.6], np.float32)])
        n = len(a)
        polys = pa + [[i + n for i in p] for p in pa]
        edge_a = [i for i in range(n) if a[i, 2] > 0.24]          # far edge of the first strip
        edge_b = [i + n for i in range(n) if a[i, 2] < -0.24]     # near edge of the second
        edge_a.sort(key=lambda i: pts[i, 0]); edge_b.sort(key=lambda i: pts[i, 0])
        polys += [[i, j] for i, j in zip(edge_a, edge_b)]
        host = FakeHost({1: (pts, polys)})
        s = Session(host, self.net, [(1, Material(stitch=50.0))], [], Settings(gravity=0.0), use_native=NATIVE)
        out = s.run(0, 24)
        last = out[1][-1]
        before = float(np.linalg.norm(pts[edge_a] - pts[edge_b], axis=1).mean())
        after = float(np.linalg.norm(last[edge_a] - last[edge_b], axis=1).mean())
        self.assertTrue(finite(out))
        self.assertLess(after, before * 0.5)

    def test_a_soft_ball_drops_onto_the_floor_and_keeps_its_shape(self):
        ball, ball_polys = sphere(0.15, seg=16, rings=8, center=(0.0, 0.3, 0.0))
        floor, floor_polys = grid(1, 3.0, 0.0)
        floor_up = [list(reversed(p)) for p in floor_polys]
        host = FakeHost({1: (ball, ball_polys), 2: (floor, floor_up)})
        s = Session(host, self.net, [], [(2, 0.0)], Settings(), use_native=NATIVE,
                    softs=[(1, SoftMaterial(young=5.0e4, resolution=8))])
        out = s.run(0, 36)
        self.assertTrue(finite(out))
        last = out[1][-1]
        self.assertEqual(last.shape, ball.shape)
        self.assertGreater(float(last[:, 1].min()), -0.01, "on the floor, not through it")
        self.assertLess(float(last[:, 1].mean()), 0.25, "it fell")
        height = float(last[:, 1].max() - last[:, 1].min())
        self.assertGreater(height, 0.15, "still a ball, not a puddle")
        print("\n  soft ball: %d cage nodes, %.1f fps" % (len(s.bodies[0].state.positions), 36 / s.seconds))

    def _volume(self, pts, polys):
        t = triangulate(polys)
        a, b, c = (pts[t[:, i]].astype(np.float64) for i in range(3))
        return abs(float(np.sum(np.einsum("ij,ij->i", a, np.cross(b, c))) / 6.0))

    def test_pressure_keeps_a_closed_cloth_ball_round(self):
        ball, polys = sphere(0.2, seg=16, rings=8, center=(0.0, 0.25, 0.0))
        floor, floor_polys = grid(1, 3.0, 0.0)
        vols = {}
        for p in (0.0, 2000.0):
            host = FakeHost({1: (ball, polys), 2: (floor, floor_polys)})
            s, out = self._run(host, [(1, Material(pressure=p))], [(2, 0.0)], 36)
            self.assertTrue(finite(out))
            vols[p] = self._volume(out[1][-1], polys)
        rest = self._volume(ball, polys)
        self.assertGreater(vols[2000.0], 0.85 * rest)
        self.assertGreater(vols[2000.0], vols[0.0] * 1.1)

    def test_cloths_of_one_pressure_group_share_one_volume(self):
        a, polys = sphere(0.1, seg=12, rings=6, center=(-0.3, 0.0, 0.0))
        b, _ = sphere(0.1, seg=12, rings=6, center=(0.3, 0.0, 0.0))
        host = FakeHost({1: (a, polys), 2: (b, polys)})
        m = Material(pressure=1000.0, pressure_group="air")
        s = Session(host, self.net, [(1, m), (2, m)], [], Settings(), use_native=NATIVE)
        s.start(0)
        tris, group, target, k = s.bodies[0].solver.pressure
        self.assertEqual(len(target), 1)
        self.assertAlmostEqual(float(target[0]), 2 * self._volume(a, polys), places=5)
        self.assertGreater(float(s.bodies[0].solver.volumes(s.bodies[0].state.positions)[0]), 0.0)

    def test_a_deformable_collider_is_solved_with_the_cloth_and_keeps_its_shape(self):
        cloth_pts, cloth_polys = grid(16, 0.8, 0.3)
        ball, ball_polys = sphere(0.2, seg=16, rings=8)
        floor, floor_polys = grid(1, 3.0, -0.2)
        host = FakeHost({1: (cloth_pts, cloth_polys), 2: (ball, ball_polys), 3: (floor, floor_polys)})
        s, out = self._run(host, [(1, Material())], [(2, 0.0, True), (3, 0.0)], 30)
        self.assertTrue(finite(out))
        b = s.bodies[0]
        self.assertEqual(b.deformable, [2])
        n = len(cloth_pts)
        body = b.state.positions[n:]
        self.assertEqual(len(body), len(ball))
        self.assertLess(float(np.abs(body - ball).max()), 0.02, "the body gives a little, not a lot")
        last = out[1][-1]
        self.assertGreater(float(np.linalg.norm(last, axis=1).min()), 0.2 - 0.02, "the cloth stays outside")
        self.assertGreater(float(last[np.argmin(np.linalg.norm(cloth_pts[:, [0, 2]], axis=1)), 1]), 0.15)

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

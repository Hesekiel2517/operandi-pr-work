"""The kit's commands against a stand-in `operandi` module: roles, pins,
Bake writing a cache and adding a NeDO Cache step, the step playing it,
Clear Bake. The real module is Operandi's (crates/operandi-python); this
one answers only what the kit asks, in the shapes Operandi documents.

    NEDO_WEIGHTS=/path/to/weights.npz python3 kits/nedo/tests/test_commands.py
"""
from __future__ import annotations

import json
import os
import sys
import tempfile
import types
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "python"))
sys.path.insert(0, HERE)

import numpy as np  # noqa: E402

from test_nedo import grid, sphere  # noqa: E402

WEIGHTS = os.environ.get("NEDO_WEIGHTS", "")
RIGID_WEIGHTS = os.environ.get("NEDO_RIGID_WEIGHTS", "")


class Doc:
    """A scene: items with tags, meshes with weight maps and Mesh Stacks."""

    def __init__(self):
        self.items = {}
        self.selected = []
        self.panel = {}
        self.status = ""
        self.cache_dir = tempfile.mkdtemp()
        self.undo_log = []
        self.next_op = 1

    def add_mesh(self, iid, name, pts, polys, world=None):
        self.items[iid] = {"id": iid, "name": name, "kind": "mesh", "parent": None, "visible": True,
                           "tags": {}, "points": [tuple(map(float, p)) for p in pts],
                           "polygons": polys, "weights": {}, "stack": [],
                           "world": np.eye(4) if world is None else world}


def make_module(doc):
    m = types.ModuleType("operandi")

    def items(tag=None, value=None):
        out = []
        for it in doc.items.values():
            if tag is not None and tag not in it["tags"]:
                continue
            out.append({k: it[k] for k in ("id", "name", "kind", "parent", "visible")}
                       | {"selected": it["id"] in doc.selected, "tags": dict(it["tags"])})
        return out

    def rows(mat):
        return mat.T.tolist()     # the snapshot's row-vector rows

    def query(command, **a):
        if command == "operandi.scene.sample":
            ids = [int(x) for x in str(a["items"]).split(",")]
            return {"fps": 24.0, "items": [{"id": i, "frames": [{"frame": f, "world": rows(doc.items[i]["world"])}
                                                                 for f in range(int(a["start"]), int(a["end"]) + 1)]}
                                           for i in ids]}
        if command == "operandi.anim.query":
            return {"fps": 24.0, "start": 0.0, "end": 12.0}
        if command == "operandi.weight.query":
            w = doc.items[int(a["item"])]["weights"]
            if a["map"] not in w:
                raise RuntimeError("No weight map")
            return {"values": {str(k): v for k, v in w[a["map"]].items()}}
        raise RuntimeError("unknown query " + command)

    def run(command, check=True, **a):
        if command == "operandi.weight.adjust":
            it = doc.items[int(a["item"])]
            pts = doc.point_selection or range(len(it["points"]))
            w = it["weights"].setdefault(a["map"], {})
            for p in pts:
                w[p] = float(a["weight"])
            doc.undo_log.append(("weights", it["id"]))
        elif command == "meshop.create":
            it = doc.items[doc.selected[0]]
            it["stack"].append({"op": "op:%d:%d" % (it["id"], doc.next_op), "type": a["type"], "values": {"cache": ""}})
            doc.next_op += 1
        elif command == "item.delete":
            for it in doc.items.values():
                it["stack"] = [o for o in it["stack"] if o["op"] != a["item"]]
        else:
            raise RuntimeError("unknown command " + command)

    def undo(steps=1):
        kind, iid = doc.undo_log.pop()
        doc.items[iid]["weights"].pop("nedo_pin", None)

    def mesh_get(item=None, flat=False):
        it = doc.items[int(item)]
        return {"item": it["id"], "points": list(it["points"]), "polygons": it["polygons"]}

    def scene_snapshot(geometry=None, time=None, **_):
        meshes = []
        for it in doc.items.values():
            d = {"id": it["id"], "visible": it["visible"], "world": rows(it["world"])}
            if geometry is not None and it["id"] in geometry:
                d["points"] = it["points"]
                d["polygons"] = it["polygons"]
            meshes.append(d)
        return {"meshes": meshes}

    def item_get(item, copies=False):
        return {"mesh_stack": [dict(o) for o in doc.items[int(item)]["stack"]]}

    def meshop_set(op, values):
        for it in doc.items.values():
            for o in it["stack"]:
                if o["op"] == op:
                    o["values"].update(values)

    def panel_get(panel, key=None):
        return dict(doc.panel) if key is None else doc.panel.get(key)

    def panel_set(panel, key, value):
        if key == "status":
            doc.status = value
        else:
            doc.panel[key] = value

    def create_item(type, name=None, parent=None, position=None, rotation=None, scale=None):
        iid = max(doc.items, default=0) + 1
        world = np.eye(4)
        if position is not None:
            world[:3, 3] = position
        if rotation is not None:
            import math
            ax = float(rotation[0])
            c, sn = math.cos(ax), math.sin(ax)
            world[:3, :3] = np.array([[1, 0, 0], [0, c, -sn], [0, sn, c]])
        doc.items[iid] = {"id": iid, "name": name or type, "kind": type, "parent": parent, "visible": True,
                          "tags": {}, "points": [], "polygons": [], "weights": {}, "stack": [], "world": world}
        doc.selected = [iid]
        return iid

    def mesh_set(points, polygons=None, item=None, weights=None, **_):
        it = doc.items[int(item)]
        it["points"] = [tuple(map(float, q)) for q in points]
        if polygons is not None:
            it["polygons"] = [list(q) for q in polygons]
        for name, values in (weights or {}).items():
            it["weights"][name] = {int(k): float(v) for k, v in values.items()}

    m.mesh_set = mesh_set
    m.create_item = create_item
    m.items = items
    m.tag = lambda item, kind: doc.items[int(item)]["tags"].get(kind, "")
    m.set_tag = lambda item, kind, value: (doc.items[int(item)]["tags"].__setitem__(kind, value) if value
                                           else doc.items[int(item)]["tags"].pop(kind, None))
    m.query = query
    m.run = run
    m.undo = undo
    m.mesh_get = mesh_get
    m.scene_snapshot = scene_snapshot
    m.item_get = item_get
    m.meshop_set = meshop_set
    m.select_items = lambda ids, mode="set": doc.selected.__init__(list(ids))
    m.panel_get = panel_get
    m.panel_set = panel_set
    m.project_paths = lambda: {"folders": {"cache": doc.cache_dir}}
    m.scene_file = lambda: {"name": "test.lxo"}
    return m


class Commands(unittest.TestCase):
    def setUp(self):
        self.doc = Doc()
        self.doc.point_selection = []
        sys.modules["operandi"] = make_module(self.doc)
        import importlib
        import nedo
        import nedo.host
        importlib.reload(nedo.host)    # it holds the module it imported
        self.nedo = nedo
        cloth, cpolys = grid(10, 1.0, 0.3)
        floor, fpolys = grid(1, 3.0, 0.0)
        self.doc.add_mesh(1, "Cloth", cloth, cpolys)
        self.doc.add_mesh(2, "Floor", floor, fpolys)
        self.doc.panel.update({"weights": WEIGHTS, "density": 0.2, "stretch": 10.0, "area": 20.0,
                               "bend": 0.001, "friction": 0.6, "thickness": 0.0, "substeps": 2,
                               "iterations": 4, "gravity": 9.81, "selfCollision": True,
                               "sceneRange": True, "preset": 0, "stitch": 10.0,
                               "softDensity": 1000.0, "young": 1.0e5, "poisson": 0.4, "resolution": 8,
                               "pressure": 0.0, "pressureScale": 1.0, "pressureGroup": "",
                               "deformable": False})

    def test_roles_go_on_the_selected_meshes_as_tags(self):
        self.doc.selected = [1]
        self.nedo.cloth()
        self.doc.selected = [2]
        self.doc.panel["thickness"] = 0.01
        self.nedo.collider()
        self.assertEqual(json.loads(self.doc.items[1]["tags"]["NEDO"])["role"], "cloth")
        self.assertEqual(json.loads(self.doc.items[2]["tags"]["NEDO"])["thickness"], 0.01)
        self.assertFalse(json.loads(self.doc.items[2]["tags"]["NEDO"])["deformable"])
        self.doc.panel["deformable"] = True
        self.nedo.collider()
        self.assertTrue(json.loads(self.doc.items[2]["tags"]["NEDO"])["deformable"])
        self.nedo.clearRole()
        self.assertNotIn("NEDO", self.doc.items[2]["tags"])

    def test_pin_needs_selected_points(self):
        self.doc.selected = [1]
        with self.assertRaises(RuntimeError):
            self.nedo.pin()                       # nothing selected: every point would pin
        self.assertNotIn("nedo_pin", self.doc.items[1]["weights"])
        self.doc.point_selection = [0, 1, 2]
        self.nedo.pin()
        self.assertEqual(self.doc.status, "3 of 121 points pinned")

    def test_a_preset_fills_the_material(self):
        self.doc.panel["preset"] = 2
        self.nedo.preset()
        self.assertEqual(self.doc.panel["density"], 0.4)

    def test_bake_needs_weights_and_cloth(self):
        self.doc.panel["weights"] = ""
        with self.assertRaises(RuntimeError):
            self.nedo.bake()

    @unittest.skipUnless(WEIGHTS, "set NEDO_WEIGHTS to a NeDO weights file")
    def test_bake_writes_a_cache_and_the_step_plays_it(self):
        self.doc.selected = [1]
        self.nedo.cloth()
        self.doc.selected = [2]
        self.nedo.collider()
        self.nedo.bake()
        stack = self.doc.items[1]["stack"]
        self.assertEqual(len(stack), 1)
        self.assertEqual(stack[0]["type"], "nedo.cache.item")
        path = stack[0]["values"]["cache"]
        self.assertTrue(os.path.isfile(path))
        self.assertTrue(path.startswith(os.path.join(self.doc.cache_dir, "NeDO", "test")))
        self.assertIn("Baked 12 frames of 1 mesh(es)", self.doc.status)
        mesh = {"points": self.doc.items[1]["points"], "polygons": self.doc.items[1]["polygons"]}
        start = self.nedo.cache_step(mesh, {"cache": path}, 0.0)
        end = self.nedo.cache_step(mesh, {"cache": path}, 0.5)
        self.assertAlmostEqual(start["points"][0][1], 0.3, places=5)
        self.assertLess(end["points"][60][1], 0.3)
        # 2 substeps, hit at about 2 m/s: it may dip a few mm into a thin floor
        self.assertGreater(min(p[1] for p in end["points"]), -0.01)
        # a second bake reuses the step; Clear Bake removes it
        self.nedo.bake()
        self.assertEqual(len(self.doc.items[1]["stack"]), 1)
        self.nedo.clearBake()
        self.assertEqual(self.doc.items[1]["stack"], [])

    def test_a_soft_body_needs_a_closed_mesh(self):
        self.doc.selected = [1]                   # the cloth grid is open
        with self.assertRaises(RuntimeError):
            self.nedo.soft()
        ball, polys = sphere(0.1, seg=12, rings=6, center=(0.5, 0.4, 0.0))
        self.doc.add_mesh(3, "Ball", ball, polys)
        self.doc.selected = [3]
        self.nedo.soft()
        self.assertEqual(json.loads(self.doc.items[3]["tags"]["NEDO"])["role"], "soft")

    @unittest.skipUnless(WEIGHTS, "set NEDO_WEIGHTS to a NeDO weights file")
    def test_cloth_and_a_soft_body_bake_together(self):
        ball, polys = sphere(0.1, seg=12, rings=6, center=(0.5, 0.4, 0.0))
        self.doc.add_mesh(3, "Ball", ball, polys)
        for ids, cmd in (([1], self.nedo.cloth), ([3], self.nedo.soft), ([2], self.nedo.collider)):
            self.doc.selected = ids
            cmd()
        self.doc.panel["resolution"] = 6
        self.doc.panel["deformable"] = True
        self.doc.selected = [2]
        self.nedo.collider()              # the floor gives a little too
        self.nedo.bake()
        self.assertIn("Baked 12 frames of 2 mesh(es)", self.doc.status)
        path = self.doc.items[3]["stack"][0]["values"]["cache"]
        mesh = {"points": self.doc.items[3]["points"], "polygons": self.doc.items[3]["polygons"]}
        end = self.nedo.cache_step(mesh, {"cache": path}, 0.5)
        self.assertLess(np.mean([p[1] for p in end["points"]]), 0.4)

    def add_box(self, iid, name, centre, half):
        from test_rigid import box
        v, t = box(np.asarray(centre, float), np.asarray(half, float))
        self.doc.add_mesh(iid, name, v, t.tolist())

    def test_rigid_bodies_and_joints(self):
        self.doc.panel.update({"rigidDensity": 800.0, "rigidFriction": 0.4, "limits": True, "lower": -30.0,
                               "upper": 30.0, "motor": 2, "motorSpeed": 90.0, "motorTarget": 0.0,
                               "motorAmplitude": 0.0, "motorPeriod": 2.0, "motorStiffness": 0.0,
                               "motorDamping": 0.0, "distanceMin": 0.0, "distanceMax": 0.0})
        self.doc.selected = [1]
        with self.assertRaises(RuntimeError):
            self.nedo.rigid()                     # the cloth grid is open
        self.add_box(3, "Door", (0.5, 1.0, 0.0), (0.4, 0.5, 0.02))
        self.add_box(4, "Frame", (0.0, 1.0, 0.0), (0.05, 0.6, 0.05))
        self.doc.selected = [3]
        with self.assertRaises(RuntimeError):
            self.nedo.hinge()                     # no rigid body yet
        self.nedo.rigid()
        d = json.loads(self.doc.items[3]["tags"]["NEDO"])
        self.assertEqual((d["role"], d["density"], d["friction"]), ("rigid", 800.0, 0.4))
        self.doc.selected = [3, 4]
        self.nedo.hinge()
        loc = max(self.doc.items)
        j = json.loads(self.doc.items[loc]["tags"]["NEDO"])
        self.assertEqual((j["role"], j["kind"], j["parent"], j["child"]), ("joint", "hinge", 4, 3))
        self.assertAlmostEqual(j["lower"], -np.pi / 6)
        self.assertEqual(j["motor"], "speed")
        np.testing.assert_allclose(self.doc.items[loc]["world"][:3, 3], (0.5, 1.0, 0.0))
        with self.assertRaises(RuntimeError):
            self.nedo.swapJoint()                 # the frame is no rigid body
        self.doc.panel.update({"motor": 0, "limits": False})
        self.nedo.jointSettings()
        j = json.loads(self.doc.items[loc]["tags"]["NEDO"])
        self.assertEqual((j["motor"], j["lower"]), ("off", None))

    def test_bake_needs_rigid_weights(self):
        self.add_box(3, "Box", (0.0, 1.0, 0.0), (0.1, 0.1, 0.1))
        self.doc.panel.update({"rigidDensity": 500.0, "rigidFriction": 0.5})
        self.doc.selected = [3]
        self.nedo.rigid()
        self.doc.panel["rigidWeights"] = ""
        with self.assertRaises(RuntimeError):
            self.nedo.bake()

    @unittest.skipUnless(RIGID_WEIGHTS, "set NEDO_RIGID_WEIGHTS to a NeDO rigid weights file")
    def test_bake_a_door_on_a_hinge(self):
        self.doc.panel.update({"rigidWeights": RIGID_WEIGHTS, "rigidDensity": 500.0, "rigidFriction": 0.5,
                               "rigidIterations": 10, "rigidRate": 240.0, "limits": False, "motor": 0,
                               "motorTarget": 0.0, "motorSpeed": 0.0, "motorAmplitude": 0.0,
                               "motorPeriod": 2.0, "motorStiffness": 0.0, "motorDamping": 0.0,
                               "distanceMin": 0.0, "distanceMax": 0.0})
        self.add_box(3, "Arm", (0.3, 1.0, 0.0), (0.25, 0.02, 0.02))
        self.doc.selected = [3]
        self.nedo.rigid()
        self.nedo.hinge()
        loc = max(self.doc.items)
        # the pivot at the arm's end, the axis along world Z
        self.doc.items[loc]["world"] = np.array([[1, 0, 0, 0.05], [0, 0, -1, 1.0], [0, 1, 0, 0], [0, 0, 0, 1.0]])
        self.doc.panel["weights"] = ""            # no cloth: the cloth weights aren't needed
        self.nedo.bake()
        self.assertIn("Baked 12 frames of 1 mesh(es)", self.doc.status)
        stack = self.doc.items[3]["stack"]
        self.assertEqual(stack[0]["type"], "nedo.cache.item")
        self.assertEqual(self.doc.items[loc]["stack"], [])
        mesh = {"points": self.doc.items[3]["points"], "polygons": self.doc.items[3]["polygons"]}
        end = np.asarray(self.nedo.cache_step(mesh, {"cache": stack[0]["values"]["cache"]}, 0.5)["points"])
        self.assertLess(end[:, 1].mean(), 0.95)   # it swings down
        pivot = np.array([0.05, 1.0, 0.0])
        reach = np.linalg.norm(end - pivot, axis=1).max()
        start = np.linalg.norm(np.asarray(mesh["points"]) - pivot, axis=1).max()
        self.assertAlmostEqual(reach, start, delta=2e-3)   # around its pivot

    def _rigid_panel(self):
        self.doc.panel.update({"rigidWeights": RIGID_WEIGHTS, "rigidDensity": 500.0, "rigidFriction": 0.5,
                               "rigidIterations": 10, "rigidRate": 240.0, "limits": False, "motor": 0,
                               "motorTarget": 0.0, "motorSpeed": 0.0, "motorAmplitude": 0.0,
                               "motorPeriod": 2.0, "motorStiffness": 0.0, "motorDamping": 0.0,
                               "distanceMin": 0.0, "distanceMax": 0.0})

    def _end_points(self, iid, seconds=0.5):
        stack = self.doc.items[iid]["stack"]
        mesh = {"points": self.doc.items[iid]["points"], "polygons": self.doc.items[iid]["polygons"]}
        return np.asarray(self.nedo.cache_step(mesh, {"cache": stack[0]["values"]["cache"]}, seconds)["points"])

    @unittest.skipUnless(RIGID_WEIGHTS, "set NEDO_RIGID_WEIGHTS to a NeDO rigid weights file")
    def test_the_pendulum_demo_swings_round_its_hinge(self):
        self._rigid_panel()
        self.doc.items = {}
        self.doc.panel.update({"demo": 5, "weights": ""})
        self.nedo.demo()
        self.nedo.bake()
        bob = next(k for k, it in self.doc.items.items() if it["name"] == "NeDO Pendulum")
        end = self._end_points(bob).mean(0)
        self.assertLess(end[1], 1.0)                                   # it swings down
        self.assertAlmostEqual(np.linalg.norm(end - [0.0, 1.2, 0.0]), 0.6, delta=0.01)

    @unittest.skipUnless(RIGID_WEIGHTS, "set NEDO_RIGID_WEIGHTS to a NeDO rigid weights file")
    def test_the_box_stack_demo_holds_up_the_cloth(self):
        self._rigid_panel()
        self.doc.items = {}
        self.doc.panel["demo"] = 6
        self.nedo.demo()
        self.nedo.bake()
        cloth = next(k for k, it in self.doc.items.items() if it["name"] == "NeDO Cloth")
        top = next(k for k, it in self.doc.items.items() if it["name"] == "NeDO Box 3")
        self.assertGreater(self._end_points(top)[:, 1].min(), 0.55)   # the stack stands
        self.assertGreater(self._end_points(cloth)[:, 1].max(), 0.85)  # the cloth lies on it

    def test_pin_to_target_and_clear_target(self):
        self.doc.add_mesh(3, "Hand", *grid(1, 0.2, 0.5))
        self.doc.selected = [1, 3]
        with self.assertRaises(RuntimeError):
            self.nedo.pinTarget()            # neither is cloth yet
        self.doc.selected = [1]
        self.nedo.cloth()
        self.doc.selected = [3, 1]
        self.nedo.pinTarget()
        self.assertEqual(json.loads(self.doc.items[1]["tags"]["NEDO"])["pin_target"], 3)
        self.doc.selected = [1]
        self.nedo.cloth()                    # a new material keeps the target
        self.assertEqual(json.loads(self.doc.items[1]["tags"]["NEDO"])["pin_target"], 3)
        self.nedo.clearTarget()
        self.assertNotIn("pin_target", json.loads(self.doc.items[1]["tags"]["NEDO"]))

    def test_settings_are_saved_in_the_scene_and_come_back(self):
        with self.assertRaises(RuntimeError):
            self.nedo.saveSettings()         # no NeDO item yet
        self.doc.selected = [1]
        self.nedo.cloth()
        self.doc.panel["windStrength"] = 3.5
        self.doc.panel["tearing"] = True
        self.assertEqual(self.nedo.saveSettings(), 1)
        self.doc.panel["windStrength"] = 0.0
        self.doc.panel["tearing"] = False
        self.assertEqual(self.nedo.loadSettings(), 2)
        self.assertEqual(self.doc.panel["windStrength"], 3.5)
        self.assertTrue(self.doc.panel["tearing"])

    def test_wind_tearing_and_contact_come_from_the_panel(self):
        self.doc.panel.update({"windStrength": 4.0, "windX": 0.0, "windZ": 1.0, "tearing": True,
                               "tearThreshold": 1.8, "plasticity": True, "contactRadius": 0.01, "damping": 0.2})
        s = self.nedo._settings(self.doc.panel)
        self.assertEqual((s.wind, s.wind_strength), ((0.0, 0.0, 1.0), 4.0))
        self.assertTrue(s.tearing and s.plasticity)
        self.assertEqual((s.tear_threshold, s.contact_radius, s.damping), (1.8, 0.01, 0.2))

    def test_every_demo_builds_valid_meshes_and_roles(self):
        from nedo import demos, host
        from nedo.colliders import is_closed
        from nedo.session import triangulate
        for index, name in enumerate(demos.DEMOS):
            self.doc.items = {k: v for k, v in self.doc.items.items() if k in (1, 2)}
            for it in self.doc.items.values():
                it["tags"].clear()
            self.doc.panel["demo"] = index
            self.nedo.demo()
            self.assertIn(name, self.doc.status)
            made = [it for k, it in self.doc.items.items() if k > 2]
            self.assertTrue(made, name)
            for it in made:
                r, d = host.role(it["id"])
                self.assertIn(r, ("cloth", "soft", "rigid", "collider", "joint"), (name, it["name"]))
                if r in ("soft", "rigid") or (r == "cloth" and d.get("pressure", 0.0) > 0.0):
                    tris = triangulate(it["polygons"])
                    self.assertTrue(is_closed(tris), (name, it["name"]))
                    pts = np.asarray(it["points"])
                    a, b, c = pts[tris[:, 0]], pts[tris[:, 1]], pts[tris[:, 2]]
                    self.assertGreater(float(np.einsum("ij,ij->i", a, np.cross(b, c)).sum()), 0.0, name)

    def test_the_drape_demo_bakes(self):
        self.doc.items = {}
        self.doc.add_mesh(1, "Placeholder", *grid(1, 0.1, -5.0))
        self.doc.panel["demo"] = 0
        self.nedo.demo()
        self.nedo.bake()
        self.assertIn("Baked 12 frames of 1 mesh(es)", self.doc.status)

    def test_the_step_passes_its_input_without_a_cache(self):
        mesh = {"points": [(0.0, 0.0, 0.0)], "polygons": []}
        self.assertEqual(self.nedo.cache_step(mesh, {"cache": ""}, 1.0)["points"], mesh["points"])


if __name__ == "__main__":
    unittest.main(verbosity=2)

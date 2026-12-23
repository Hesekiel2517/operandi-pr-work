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

    def test_the_step_passes_its_input_without_a_cache(self):
        mesh = {"points": [(0.0, 0.0, 0.0)], "polygons": []}
        self.assertEqual(self.nedo.cache_step(mesh, {"cache": ""}, 1.0)["points"], mesh["points"])


if __name__ == "__main__":
    unittest.main(verbosity=2)

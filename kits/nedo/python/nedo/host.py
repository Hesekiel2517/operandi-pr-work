"""Operandi's side of the NeDO kit: meshes, matrices, maps and item tags.

Operandi's own code for the kit (GPL-3.0-or-later). Everything here calls
the `operandi` module, so it runs on Operandi's turn (a kit command).
"""
from __future__ import annotations

import json

import numpy as np

import operandi

TAG = "NEDO"   # item tag: the item's NeDO role and settings, as JSON


def matrix(rows):
    """A world matrix from the snapshot's rows (row-vector convention)
    as a column-vector 4x4: world = M @ (p, 1)."""
    return np.asarray(rows, dtype=np.float64).reshape(4, 4).T


def role(item):
    """(role, settings) of an item: role is "cloth", "collider" or ""."""
    text = operandi.tag(item, TAG)
    if not text:
        return "", {}
    try:
        d = json.loads(text)
    except ValueError:
        return "", {}
    return str(d.get("role", "")), d


def set_role(item, value):
    operandi.set_tag(item, TAG, json.dumps(value, sort_keys=True) if value else "")


def tagged():
    """[(item dict, role, settings)] for every item with a NeDO role."""
    out = []
    for it in operandi.items(tag=TAG):
        r, d = role(it["id"])
        if r:
            out.append((it, r, d))
    return out


def selected_meshes():
    return [it for it in operandi.items() if it.get("selected") and it.get("kind") == "mesh"]


class OperandiHost:
    """The host Session reads the scene through."""

    def __init__(self, cloth_ids, start, end):
        if not cloth_ids:
            raise ValueError("No cloth to simulate")
        # One answer for every cloth's matrix on every frame (+1 for the
        # step that ends on `end`).
        ans = operandi.query("operandi.scene.sample", items=",".join(str(i) for i in cloth_ids),
                             start=start, end=end + 1)
        self._fps = float(ans["fps"])
        self._worlds = {}
        for it in ans["items"]:
            self._worlds[int(it["id"])] = {int(f["frame"]): matrix(f["world"]) for f in it["frames"]}

    def fps(self):
        return self._fps

    def base_mesh(self, item):
        m = operandi.mesh_get(item)
        return np.asarray(m["points"], dtype=np.float32).reshape(-1, 3), m["polygons"]

    def world(self, item, seconds):
        frames = self._worlds[item]
        f = seconds * self._fps
        lo = int(np.floor(f + 1e-6))
        a = f - lo
        m0 = frames.get(lo)
        if m0 is None:
            m0 = frames[min(frames, key=lambda k: abs(k - lo))]
        if a < 1e-6:
            return m0
        m1 = frames.get(lo + 1, m0)
        return m0 + (m1 - m0) * a

    def evaluated(self, items, seconds):
        snap = operandi.scene_snapshot(geometry=list(items), time=seconds)
        out = {}
        for m in snap.get("meshes", []):
            if int(m["id"]) in items and "points" in m:
                out[int(m["id"])] = (np.asarray(m["points"], np.float32).reshape(-1, 3),
                                     m["polygons"], matrix(m["world"]))
        missing = [i for i in items if i not in out]
        if missing:
            raise ValueError("Colliders not found or hidden: %s" % ", ".join(map(str, missing)))
        return out

    def weights(self, item, name):
        try:
            ans = operandi.query("operandi.weight.query", item=item, map=name)
        except Exception:
            return None
        values = ans.get("values") or {}
        n = len(operandi.mesh_get(item)["points"])
        w = np.zeros(n, np.float32)
        for k, v in values.items():
            if int(k) < n:
                w[int(k)] = float(v)
        return w

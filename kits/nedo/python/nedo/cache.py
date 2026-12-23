"""NeDO caches: one .npz per simulated mesh, item-space points per frame.

Operandi's own code for the kit (GPL-3.0-or-later).

    positions  (F, N, 3) float32, item space, frame `start` first
    start      the first frame
    fps        frames per second it was simulated at
    item       the mesh's item id (a check, not a link)
    torn       (P,) int64, optional: the frame (from 0) each polygon tore
               at, -1 for one that holds; the step leaves torn ones out
"""
from __future__ import annotations

import os
import tempfile

import numpy as np

_LOADED = {}   # path -> (mtime, size, arrays)


def write(path, positions, start, fps, item, torn=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd, tmp = tempfile.mkstemp(suffix=".npz", dir=os.path.dirname(path))
    os.close(fd)
    try:
        with open(tmp, "wb") as f:
            np.savez(f, positions=np.ascontiguousarray(positions, np.float32),
                     start=np.int64(start), fps=np.float64(fps), item=np.int64(item),
                     **({} if torn is None else {"torn": np.asarray(torn, np.int64)}))
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):
            os.remove(tmp)
    _LOADED.pop(path, None)


def read(path):
    st = os.stat(path)
    hit = _LOADED.get(path)
    if hit is not None and hit[0] == st.st_mtime_ns and hit[1] == st.st_size:
        return hit[2]
    with np.load(path, allow_pickle=False) as d:
        arrays = {
            "positions": np.ascontiguousarray(d["positions"], np.float32),
            "start": int(d["start"]),
            "fps": float(d["fps"]),
            "item": int(d["item"]),
            "torn": np.asarray(d["torn"], np.int64) if "torn" in d.files else None,
        }
    _LOADED[path] = (st.st_mtime_ns, st.st_size, arrays)
    return arrays


def sample(path, seconds):
    """Item-space points at a time: blended between the two nearest frames,
    the first frame before the cache and the last one after it."""
    c = read(path)
    pos = c["positions"]
    f = seconds * c["fps"] - c["start"]
    if f <= 0.0:
        return pos[0]
    last = len(pos) - 1
    if f >= last:
        return pos[last]
    i = int(np.floor(f))
    a = np.float32(f - i)
    return pos[i] + (pos[i + 1] - pos[i]) * a


def torn_at(path, seconds):
    """(P,) bool: the polygons torn by that time, or None for a cache without tearing."""
    c = read(path)
    if c["torn"] is None:
        return None
    f = seconds * c["fps"] - c["start"]
    return (c["torn"] >= 0) & (c["torn"] <= f + 1e-6)


def forget(path=None):
    if path is None:
        _LOADED.clear()
    else:
        _LOADED.pop(path, None)

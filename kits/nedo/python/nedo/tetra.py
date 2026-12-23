"""A tetrahedral cage for a soft body: voxels inside a closed mesh, each
cut into six tetrahedra, and the mesh's points bound to the tetrahedron
they sit in.

Operandi's own code for the kit (GPL-3.0-or-later). The cut is Kuhn's: a
cube's six tetrahedra are the six orders of stepping along X, Y and Z from
its lowest corner to its highest, so neighbouring cubes share their faces'
diagonals and the cage is one connected volume.
"""
from __future__ import annotations

from itertools import permutations

import numpy as np

# The six axis orders, and for each the 4 corners (as offsets) it visits.
_ORDERS = list(permutations(range(3)))


def _corners(order):
    c = [np.zeros(3, np.int64)]
    for axis in order:
        n = c[-1].copy()
        n[axis] += 1
        c.append(n)
    return c


_TET_CORNERS = [_corners(o) for o in _ORDERS]


def inside(points, verts, tris):
    """Odd crossings of a ray along +X: inside a closed mesh."""
    points = np.asarray(points, np.float64)
    a, b, c = (np.asarray(verts, np.float64)[tris[:, i]] for i in range(3))
    count = np.zeros(len(points), np.int64)
    # Rays along +X hit a triangle where (y, z) falls in its YZ shadow.
    # A tiny tilt keeps rays off shared edges and vertices.
    eps = np.array([0.0, 1.37e-7, 2.71e-7])
    for start in range(0, len(points), 2048):
        p = points[start:start + 2048] + eps
        py, pz = p[:, 1:2], p[:, 2:3]
        ay, az, by, bz, cy, cz = a[:, 1], a[:, 2], b[:, 1], b[:, 2], c[:, 1], c[:, 2]
        d = (by - ay) * (cz - az) - (cy - ay) * (bz - az)
        ok = np.abs(d) > 1e-18
        dd = np.where(ok, d, 1.0)
        u = ((by - py) * (cz - pz) - (cy - py) * (bz - pz)) / dd
        v = ((cy - py) * (az - pz) - (ay - py) * (cz - pz)) / dd
        w = 1.0 - u - v
        inside_tri = ok & (u >= 0) & (v >= 0) & (w >= 0)
        x = u * a[:, 0] + v * b[:, 0] + w * c[:, 0]
        hits = inside_tri & (x > p[:, 0:1])
        count[start:start + 2048] = hits.sum(axis=1)
    return (count % 2) == 1


def build_cage(points, tris, resolution=12):
    """Tetrahedra filling a closed mesh, in the mesh's own space.

    Returns (nodes (M, 3) float32, tets (T, 4) int32, skin_tets (N, 4)
    int32, skin_weights (N, 4) float32): each mesh point is the weighted
    sum of its tetrahedron's nodes. Cells inside the mesh and cells that
    hold a mesh point are kept, so every point has its tetrahedron."""
    pts = np.asarray(points, np.float64).reshape(-1, 3)
    lo, hi = pts.min(axis=0), pts.max(axis=0)
    size = float(np.max(hi - lo))
    if size <= 0.0:
        raise ValueError("The soft body has no size")
    h = size / max(2, int(resolution))
    lo = lo - 1e-6 * size
    dims = np.maximum(np.ceil((hi - lo) / h + 1e-9).astype(np.int64), 1)

    # Cells: inside by their centre, or holding a point.
    ii, jj, kk = np.meshgrid(np.arange(dims[0]), np.arange(dims[1]), np.arange(dims[2]), indexing="ij")
    cells = np.stack([ii.ravel(), jj.ravel(), kk.ravel()], 1)
    centres = lo + (cells + 0.5) * h
    keep = inside(centres, pts, np.asarray(tris, np.int64))
    pc = np.minimum(np.floor((pts - lo) / h).astype(np.int64), dims - 1)
    flat = lambda c: (c[:, 0] * dims[1] + c[:, 1]) * dims[2] + c[:, 2]  # noqa: E731
    keep[flat(pc)] = True
    cells = cells[keep]

    # Nodes: the corners of kept cells, numbered once.
    nd = dims + 1
    node_key = lambda c: (c[:, 0] * nd[1] + c[:, 1]) * nd[2] + c[:, 2]  # noqa: E731
    corner_keys = []
    for corners in _TET_CORNERS:
        corner_keys.append([node_key(cells + off) for off in corners])
    all_keys = np.unique(np.concatenate([k for ks in corner_keys for k in ks]))
    index = {int(k): i for i, k in enumerate(all_keys)}
    lookup = np.vectorize(index.__getitem__, otypes=[np.int64])
    tets = np.stack([np.stack([lookup(k) for k in ks], 1) for ks in corner_keys], 1).reshape(-1, 4)
    gi = all_keys // (nd[1] * nd[2])
    gj = (all_keys // nd[2]) % nd[1]
    gk = all_keys % nd[2]
    nodes = (lo + np.stack([gi, gj, gk], 1) * h).astype(np.float32)

    # Skin: a point's cell and its place in it (0..1 per axis); the axis
    # order of its coordinates, largest first, names its tetrahedron, and
    # the gaps between them are the weights.
    local = np.clip((pts - lo) / h - pc, 0.0, 1.0)
    order = np.argsort(-local, axis=1, kind="stable")
    c_sorted = np.take_along_axis(local, order, axis=1)
    weights = np.stack([1.0 - c_sorted[:, 0], c_sorted[:, 0] - c_sorted[:, 1],
                        c_sorted[:, 1] - c_sorted[:, 2], c_sorted[:, 2]], 1)
    skin = np.empty((len(pts), 4), np.int64)
    for n_tet, o in enumerate(_ORDERS):
        sel = np.all(order == np.asarray(o), axis=1)
        if not np.any(sel):
            continue
        for j, off in enumerate(_TET_CORNERS[n_tet]):
            skin[sel, j] = lookup(node_key(pc[sel] + off))
    return nodes, tets.astype(np.int32), skin.astype(np.int32), weights.astype(np.float32)


def skin_points(positions, skin_tets, skin_weights):
    return np.einsum("nk,nkd->nd", skin_weights, positions[skin_tets]).astype(np.float32)

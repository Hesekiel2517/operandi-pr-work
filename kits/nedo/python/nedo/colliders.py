"""Collider queries for the NeDO kit: the nearest point of a triangle mesh
to each cloth point, within a radius.

Operandi's own code for the kit (GPL-3.0-or-later). The narrow phase is the
core's `triangle_closest_point_batch`; the broad phase is a uniform grid of
triangle bounding boxes. When the core's native library is loaded its
`closest_tris` does the same query in C.
"""
from __future__ import annotations

import numpy as np

from .core.collision import triangle_closest_point_batch

# A triangle that would cover more grid cells than this is tested against
# every point instead (a floor much larger than the cloth).
BIG_TRIANGLE_CELLS = 512


def closest_on_triangles(points, verts, tris, radius, native=None):
    """For each point, the nearest point on the triangles within radius.

    Returns (hit, closest, normal, face, bary): hit (N,) bool; closest and
    normal (N, 3) float32; face (N,) int64, -1 where nothing is near; bary (N, 3)
    the closest point's barycentric weights on its face. The normal is the
    face's, as it winds.
    """
    points = np.ascontiguousarray(points, dtype=np.float32)
    verts = np.ascontiguousarray(verts, dtype=np.float32)
    tris = np.ascontiguousarray(tris, dtype=np.int32).reshape(-1, 3)
    n = len(points)
    if n == 0 or len(tris) == 0:
        return _empty(n)
    cell = max(float(radius) * 2.0, 1e-4)
    if native is not None:
        hit, cp, fn, fi, _d = native.closest_tris(points, verts, tris, radius, cell)
    else:
        hit, cp, fn, fi = _closest_numpy(points, verts, tris, float(radius), cell)
    bary = np.zeros((n, 3), np.float32)
    if np.any(hit):
        idx = np.nonzero(hit)[0]
        t = tris[fi[idx]]
        bary[idx] = _barycentric(cp[idx], verts[t[:, 0]], verts[t[:, 1]], verts[t[:, 2]])
    fi = np.where(hit, fi, -1)
    return hit, cp, fn.astype(np.float32), fi, bary


def is_closed(tris):
    """Every edge on exactly two triangles: a closed surface, whose
    winding says which side is outside."""
    if len(tris) == 0:
        return False
    e = np.sort(np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]]), axis=1)
    _u, counts = np.unique(e, axis=0, return_counts=True)
    return bool(np.all(counts == 2))


def _empty(n):
    return (np.zeros(n, bool), np.zeros((n, 3), np.float32), np.zeros((n, 3), np.float32),
            np.full(n, -1, np.int64), np.zeros((n, 3), np.float32))


def _barycentric(p, a, b, c):
    v0, v1, v2 = b - a, c - a, p - a
    d00 = np.einsum("ij,ij->i", v0, v0)
    d01 = np.einsum("ij,ij->i", v0, v1)
    d11 = np.einsum("ij,ij->i", v1, v1)
    d20 = np.einsum("ij,ij->i", v2, v0)
    d21 = np.einsum("ij,ij->i", v2, v1)
    den = d00 * d11 - d01 * d01
    den = np.where(np.abs(den) < 1e-20, 1e-20, den)
    v = (d11 * d20 - d01 * d21) / den
    w = (d00 * d21 - d01 * d20) / den
    return np.stack([1.0 - v - w, v, w], axis=1).astype(np.float32)


def _closest_numpy(points, verts, tris, radius, cell):
    n = len(points)
    best_d = np.full(n, np.inf, np.float32)
    best_p = np.zeros((n, 3), np.float32)
    best_f = np.full(n, -1, np.int64)
    a, b, c = (verts[tris[:, i]] for i in range(3))
    lo = np.minimum(np.minimum(a, b), c) - radius
    hi = np.maximum(np.maximum(a, b), c) + radius
    origin = np.minimum(points.min(axis=0), lo.min(axis=0))
    pcell = np.floor((points - origin) / cell).astype(np.int64)
    tlo = np.floor((lo - origin) / cell).astype(np.int64)
    thi = np.floor((hi - origin) / cell).astype(np.int64)
    span = thi - tlo + 1
    cells = span.prod(axis=1)
    big = cells > BIG_TRIANGLE_CELLS

    # Point buckets by cell key.
    dims = np.maximum(pcell.max(axis=0), thi.max(axis=0)) + 1
    def key(ijk):
        return (ijk[..., 0] * dims[1] + ijk[..., 1]) * dims[2] + ijk[..., 2]
    pkey = key(pcell)
    order = np.argsort(pkey, kind="stable")
    sorted_keys = pkey[order]

    pair_p, pair_t = [], []
    for t in np.nonzero(~big)[0]:
        sx, sy, sz = span[t]
        g = np.stack(np.meshgrid(np.arange(sx), np.arange(sy), np.arange(sz), indexing="ij"), -1).reshape(-1, 3)
        keys = key(tlo[t] + g)
        left = np.searchsorted(sorted_keys, keys, "left")
        right = np.searchsorted(sorted_keys, keys, "right")
        for l, r in zip(left, right):
            if r > l:
                pair_p.append(order[l:r])
                pair_t.append(np.full(r - l, t, np.int64))
    for t in np.nonzero(big)[0]:
        inside = np.all((points >= lo[t]) & (points <= hi[t]), axis=1)
        idx = np.nonzero(inside)[0]
        if len(idx):
            pair_p.append(idx)
            pair_t.append(np.full(len(idx), t, np.int64))
    if pair_p:
        pp = np.concatenate(pair_p)
        tt = np.concatenate(pair_t)
        cp, _bary = triangle_closest_point_batch(a[tt], b[tt], c[tt], points[pp])
        d = np.linalg.norm(points[pp] - cp, axis=1).astype(np.float32)
        keep = d <= radius
        pp, tt, cp, d = pp[keep], tt[keep], cp[keep], d[keep]
        # nearest per point: sort by distance, keep the first of each point
        o = np.lexsort((d, pp))
        pp, tt, cp, d = pp[o], tt[o], cp[o], d[o]
        first = np.ones(len(pp), bool)
        first[1:] = pp[1:] != pp[:-1]
        pp, tt, cp, d = pp[first], tt[first], cp[first], d[first]
        best_d[pp] = d
        best_p[pp] = cp
        best_f[pp] = tt
    hit = best_f >= 0
    fn = np.zeros((n, 3), np.float32)
    if np.any(hit):
        fn[hit] = _normals_of(verts, tris, best_f[hit])
    return hit, best_p, fn, best_f


def _normals_of(verts, tris, faces):
    t = tris[faces]
    a, b, c = verts[t[:, 0]], verts[t[:, 1]], verts[t[:, 2]]
    n = np.cross(b - a, c - a)
    return (n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)).astype(np.float32)

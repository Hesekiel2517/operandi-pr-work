# python
# Curve Deform: bends the mesh along a curve. Link the curve's item under
# Inputs; the mesh's X axis is laid along the curve's first line or curve
# polygon, Y follows the Up direction. Fit stretches the mesh over the
# whole curve. Without an input the mesh stays as it is.
# channels:
#   offset: distance = 0.0  "Offset"
#   fit: boolean = True  "Fit to Curve"
#   up: xyz = (0.0, 1.0, 0.0)  "Up"
import math


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(v, fallback=(1.0, 0.0, 0.0)):
    length = math.sqrt(v[0] ** 2 + v[1] ** 2 + v[2] ** 2)
    return (v[0] / length, v[1] / length, v[2] / length) if length > 1e-12 else fallback


def sample(curve, lengths, s):
    """Point and unit tangent at distance s along the polyline."""
    s = min(max(s, 0.0), lengths[-1])
    for i in range(1, len(curve)):
        if lengths[i] >= s or i == len(curve) - 1:
            a, b = curve[i - 1], curve[i]
            seg = (lengths[i] - lengths[i - 1]) or 1.0
            t = (s - lengths[i - 1]) / seg
            p = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)
            return p, unit(sub(b, a))
    return curve[-1], (1.0, 0.0, 0.0)


def run(mesh, channels):
    curves = [c for i in inputs for c in i.lines() if len(c) >= 2]
    if not curves or not mesh.points:
        print("Link a curve item under Inputs")
        return None
    curve = curves[0]
    lengths = [0.0]
    for a, b in zip(curve, curve[1:]):
        lengths.append(lengths[-1] + math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b))))
    xs = [p[0] for p in mesh.points]
    x0, x1 = min(xs), max(xs)
    scale = lengths[-1] / ((x1 - x0) or 1.0) if channels["fit"] else 1.0
    up = unit(channels["up"], (0.0, 1.0, 0.0))
    out = []
    for x, y, z in mesh.points:
        at, tangent = sample(curve, lengths, (x - x0) * scale + channels["offset"])
        side = unit(cross(tangent, up), unit(cross(tangent, (1.0, 0.0, 0.0))))
        normal = cross(side, tangent)
        out.append((at[0] + normal[0] * y + side[0] * z,
                    at[1] + normal[1] * y + side[1] * z,
                    at[2] + normal[2] * y + side[2] * z))
    mesh.points = out
    return mesh

# python
# Rail Curve: copies of the mesh below, spaced along a rail. Link the
# rail's item (a line or curve) under Inputs. Slide moves every copy
# along the rail; with Animate on they also run along it over time
# (Speed in metres per second) and wrap round at the end.
# channels:
#   count: integer = 8  "Count"
#   slide: distance = 0.0  "Slide"
#   animate: boolean = False  "Animate"
#   speed: distance = 0.5  "Speed"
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
    for i in range(1, len(curve)):
        if lengths[i] >= s or i == len(curve) - 1:
            a, b = curve[i - 1], curve[i]
            seg = (lengths[i] - lengths[i - 1]) or 1.0
            t = (s - lengths[i - 1]) / seg
            return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t), unit(sub(b, a))
    return curve[-1], (1.0, 0.0, 0.0)


def run(mesh, channels):
    rails = [c for i in inputs for c in i.lines() if len(c) >= 2]
    if not rails:
        print("Link a rail item (a line or curve) under Inputs")
        return None
    rail = rails[0]
    lengths = [0.0]
    for a, b in zip(rail, rail[1:]):
        lengths.append(lengths[-1] + math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b))))
    total = lengths[-1] or 1.0
    count = max(1, min(10000, int(channels["count"])))
    shift = channels["slide"]
    if channels["animate"]:
        shift += channels["speed"] * scene_time
    up = unit(channels["up"], (0.0, 1.0, 0.0))
    out = Mesh()
    for k in range(count):
        at, tangent = sample(rail, lengths, (k * total / count + shift) % total)
        side = unit(cross(tangent, up), unit(cross(tangent, (1.0, 0.0, 0.0))))
        normal = cross(side, tangent)
        base = len(out.points)
        for x, y, z in mesh.points:
            # The copy's X runs along the rail, Y along Up, Z to the side.
            out.points.append((at[0] + tangent[0] * x + normal[0] * y + side[0] * z,
                               at[1] + tangent[1] * x + normal[1] * y + side[1] * z,
                               at[2] + tangent[2] * x + normal[2] * y + side[2] * z))
        for i, poly in enumerate(mesh.polygons):
            out.add_polygon([base + p for p in poly], mesh.materials[i], mesh.kinds[i], mesh.parts[i])
    return out

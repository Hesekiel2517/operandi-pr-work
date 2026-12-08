# python
# Replicator Merge: a copy of another mesh on every point of the mesh
# below (only the selected polygons' points when the op's Selection picks
# some), standing up along the point's normal, merged into one mesh. The
# copy's base (the bottom centre of its bounding box) sits on the point,
# wherever the linked mesh is in the scene. Link
# the mesh to copy under Inputs. Random Scale and Random Turn vary the
# copies (Seed picks another variation).
# channels:
#   scale: percent = 1.0  "Scale"
#   random_scale: percent = 0.0  "Random Scale"
#   random_turn: angle = 0.0  "Random Turn"
#   seed: integer = 1  "Seed"
#   keep_base: boolean = True  "Keep Base Mesh"
import math
import random


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(v, fallback):
    length = math.sqrt(v[0] ** 2 + v[1] ** 2 + v[2] ** 2)
    return (v[0] / length, v[1] / length, v[2] / length) if length > 1e-12 else fallback


def run(mesh, channels):
    if not inputs:
        print("Link the mesh to copy under Inputs")
        return None
    proto = inputs[0]
    if not proto.points:
        return None
    xs, ys, zs = zip(*proto.points)
    base_x, base_y, base_z = (min(xs) + max(xs)) / 2, min(ys), (min(zs) + max(zs)) / 2
    shape = [(x - base_x, y - base_y, z - base_z) for x, y, z in proto.points]
    rng = random.Random(channels["seed"])
    normals = mesh.point_normals()
    if mesh.selected is None:
        points = range(len(mesh.points))
    else:
        points = sorted({p for i in mesh.selected for p in mesh.polygons[i]})
    out = mesh.copy() if channels["keep_base"] else Mesh()
    for p in points:
        up = normals[p]
        side = unit(cross(up, (0.0, 0.0, 1.0)), unit(cross(up, (1.0, 0.0, 0.0)), (1.0, 0.0, 0.0)))
        front = cross(side, up)
        turn = rng.uniform(-1.0, 1.0) * channels["random_turn"]
        c, s = math.cos(turn), math.sin(turn)
        side, front = (tuple(c * a + s * b for a, b in zip(side, front)),
                       tuple(-s * a + c * b for a, b in zip(side, front)))
        k = channels["scale"] * (1.0 + rng.uniform(-1.0, 1.0) * channels["random_scale"])
        ox, oy, oz = mesh.points[p]
        base = len(out.points)
        for x, y, z in shape:
            # The copy's Y stands along the normal.
            out.points.append((ox + k * (side[0] * x + up[0] * y + front[0] * z),
                               oy + k * (side[1] * x + up[1] * y + front[1] * z),
                               oz + k * (side[2] * x + up[2] * y + front[2] * z)))
        for i, poly in enumerate(proto.polygons):
            out.add_polygon([base + q for q in poly], proto.materials[i], proto.kinds[i])
    return out

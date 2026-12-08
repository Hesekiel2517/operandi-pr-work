# python
# Matrix: moves, turns and scales the points of the selected polygons
# (every point when the op's Selection picks none) about their centre.
# Falloffs under the op fade the move.
# channels:
#   move: xyz = (0.0, 0.0, 0.0)  "Move"
#   turn: xyz = (0.0, 0.0, 0.0)  "Rotate (rad)"
#   scale: xyz = (1.0, 1.0, 1.0)  "Scale"
import math


def rotate(p, angles):
    x, y, z = p
    ax, ay, az = angles
    # X, then Y, then Z.
    y, z = y * math.cos(ax) - z * math.sin(ax), y * math.sin(ax) + z * math.cos(ax)
    x, z = x * math.cos(ay) + z * math.sin(ay), -x * math.sin(ay) + z * math.cos(ay)
    x, y = x * math.cos(az) - y * math.sin(az), x * math.sin(az) + y * math.cos(az)
    return (x, y, z)


def run(mesh, channels):
    picked = sorted({p for i in mesh.selection() for p in mesh.polygons[i]})
    if not picked:
        picked = list(range(len(mesh.points)))
    if not picked:
        return None
    n = float(len(picked))
    cx = sum(mesh.points[p][0] for p in picked) / n
    cy = sum(mesh.points[p][1] for p in picked) / n
    cz = sum(mesh.points[p][2] for p in picked) / n
    sx, sy, sz = channels["scale"]
    mx, my, mz = channels["move"]
    for p in picked:
        x, y, z = mesh.points[p]
        local = ((x - cx) * sx, (y - cy) * sy, (z - cz) * sz)
        rx, ry, rz = rotate(local, channels["turn"])
        mesh.points[p] = (rx + cx + mx, ry + cy + my, rz + cz + mz)
    return mesh

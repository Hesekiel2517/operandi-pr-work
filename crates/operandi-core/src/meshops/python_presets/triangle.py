# python
# Triangle: one triangle standing on the origin, facing +Z. It replaces
# the mesh below; the smallest possible generator to start from.
# channels:
#   size: distance = 1.0  "Size"
import math


def run(mesh, channels):
    s = channels["size"]
    h = s * math.sqrt(3) / 2
    out = Mesh()
    a = out.add_point(-s / 2, 0.0, 0.0)
    b = out.add_point(s / 2, 0.0, 0.0)
    c = out.add_point(0.0, h, 0.0)
    out.add_polygon([a, b, c])
    return out

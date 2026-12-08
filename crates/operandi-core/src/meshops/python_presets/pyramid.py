# python
# Pyramid: a pyramid with any number of sides, standing on the origin.
# It replaces the mesh below.
# channels:
#   width: distance = 1.0  "Base Width"
#   height: distance = 1.0  "Height"
#   sides: integer = 4  "Sides"
import math


def run(mesh, channels):
    sides = max(3, min(256, int(channels["sides"])))
    # The base's corners sit on a circle that makes a square `width` wide.
    radius = channels["width"] / 2 / math.cos(math.pi / sides)
    out = Mesh()
    base = []
    for i in range(sides):
        a = math.pi / sides + 2 * math.pi * i / sides
        base.append(out.add_point(radius * math.cos(a), 0.0, radius * math.sin(a)))
    apex = out.add_point(0.0, channels["height"], 0.0)
    out.add_polygon(base)  # facing down
    for i in range(sides):
        out.add_polygon([base[(i + 1) % sides], base[i], apex])
    return out

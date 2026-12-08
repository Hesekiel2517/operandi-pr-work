# python
# Color Gradient: writes an RGB vertex map that blends from one colour to
# another along an axis of the mesh (0 = X, 1 = Y, 2 = Z). The mesh's
# shape doesn't change.
# channels:
#   map: string = "Gradient"  "Map Name"
#   axis: integer = 1  "Axis"
#   start: rgb = (0.05, 0.1, 0.8)  "Start Color"
#   end: rgb = (1.0, 0.45, 0.05)  "End Color"
#   middle: percent = 0.5  "Middle"
import math


def run(mesh, channels):
    if not mesh.points:
        return None
    axis = min(2, max(0, int(channels["axis"])))
    values = [p[axis] for p in mesh.points]
    low, high = min(values), max(values)
    span = (high - low) or 1.0
    a, b = channels["start"], channels["end"]
    # The half-way colour sits at `middle` along the axis.
    middle = min(0.99, max(0.01, channels["middle"]))
    power = math.log(0.5) / math.log(middle)
    colors = {}
    for i, v in enumerate(values):
        t = ((v - low) / span) ** power
        colors[i] = tuple(a[k] + (b[k] - a[k]) * t for k in range(3)) + (1.0,)
    mesh.colors[channels["map"] or "Gradient"] = colors
    return mesh

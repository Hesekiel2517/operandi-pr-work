# python
# Falloff Weight: writes the op's falloff into a weight vertex map. Add a
# falloff under the op (Add Falloff in the Mesh Stack); without one every
# point gets Strength. The shape doesn't change.
# channels:
#   map: string = "Falloff"  "Map Name"
#   strength: percent = 1.0  "Strength"


def run(mesh, channels):
    strength = channels["strength"]
    weights = mesh.falloff or [1.0] * len(mesh.points)
    mesh.weights[channels["map"] or "Falloff"] = {
        i: w * strength for i, w in enumerate(weights)
    }
    return mesh

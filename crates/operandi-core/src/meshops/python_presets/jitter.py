# python
# Jitter: moves every point by a random offset. The polygons stay as they
# are, so UVs, vertex maps and materials are kept.
# channels:
#   amount: distance = 0.02  "Amount"
#   seed: integer = 1  "Seed"
import random


def run(mesh, channels):
    rng = random.Random(channels["seed"])
    a = channels["amount"]
    mesh.points = [
        (x + rng.uniform(-a, a), y + rng.uniform(-a, a), z + rng.uniform(-a, a))
        for (x, y, z) in mesh.points
    ]
    # Returning None keeps the edited mesh.

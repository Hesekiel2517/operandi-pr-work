# python
# Vertex Maps: writes one of each map a script can write, as a starting
# point: a weight map (height), an RGB map (normal direction), a planar
# UV map seen from above, a morph that inflates along the normals, and
# edge weights (subdivision creases) on the selected polygons' edges.
# The shape itself doesn't change.
# channels:
#   inflate: distance = 0.1  "Inflate Morph"
#   crease: percent = 1.0  "Edge Weight"


def run(mesh, channels):
    if not mesh.points:
        return None
    ys = [p[1] for p in mesh.points]
    low, high = min(ys), max(ys)
    span = (high - low) or 1.0
    mesh.weights["Height"] = {i: (y - low) / span for i, y in enumerate(ys)}

    normals = mesh.point_normals()
    mesh.colors["Normal Color"] = {
        i: (0.5 + n[0] / 2, 0.5 + n[1] / 2, 0.5 + n[2] / 2, 1.0)
        for i, n in enumerate(normals)
    }
    amount = channels["inflate"]
    mesh.morphs["Inflate"] = {
        i: (n[0] * amount, n[1] * amount, n[2] * amount) for i, n in enumerate(normals)
    }

    xs = [p[0] for p in mesh.points]
    zs = [p[2] for p in mesh.points]
    x0, z0 = min(xs), min(zs)
    size = max(max(xs) - x0, max(zs) - z0) or 1.0
    mesh.uvs["Top View"] = [
        [((mesh.points[p][0] - x0) / size, (mesh.points[p][2] - z0) / size) for p in poly]
        for poly in mesh.polygons
    ]

    for i in mesh.selection():
        poly = mesh.polygons[i]
        for a, b in zip(poly, poly[1:] + poly[:1]):
            mesh.creases[(min(a, b), max(a, b))] = channels["crease"]
    return mesh

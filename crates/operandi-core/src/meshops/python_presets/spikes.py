# python
# Spikes: pokes every polygon into a fan of triangles that meet at a point
# lifted along the polygon's normal.
# channels:
#   height: distance = 0.2  "Height"
#   relative: boolean = False  "Relative to Size"


def run(mesh, channels):
    out = Mesh(points=list(mesh.points))
    for i, poly in enumerate(mesh.polygons):
        cx, cy, cz = mesh.polygon_center(i)
        nx, ny, nz = mesh.polygon_normal(i)
        h = channels["height"]
        if channels["relative"]:
            # Scale by the polygon's mean distance from its centre.
            size = sum(
                ((mesh.points[p][0] - cx) ** 2 + (mesh.points[p][1] - cy) ** 2
                 + (mesh.points[p][2] - cz) ** 2) ** 0.5
                for p in poly
            ) / len(poly)
            h *= size
        tip = out.add_point(cx + nx * h, cy + ny * h, cz + nz * h)
        material = mesh.materials[i]
        for a, b in zip(poly, poly[1:] + poly[:1]):
            out.add_polygon([a, b, tip], material)
    return out

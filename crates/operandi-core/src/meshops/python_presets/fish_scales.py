# python
# Fish Scales: staggered rows of small scales on every quad of the mesh
# below. Each scale is a little pointed plate whose tip lifts off the
# surface. Polygons that aren't quads get none.
# channels:
#   rows: integer = 4  "Rows"
#   columns: integer = 4  "Columns"
#   size: percent = 1.3  "Size"
#   lift: distance = 0.02  "Lift"
#   keep_base: boolean = True  "Keep Base Mesh"
#   material: string = "Scales"  "Material"


def lerp(a, b, t):
    return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)


def bilinear(quad, u, v):
    return lerp(lerp(quad[0], quad[1], u), lerp(quad[3], quad[2], u), v)


def run(mesh, channels):
    rows = max(1, int(channels["rows"]))
    cols = max(1, int(channels["columns"]))
    size = channels["size"]
    lift = channels["lift"]
    out = mesh.copy() if channels["keep_base"] else Mesh()
    du = 1.0 / cols
    dv = 1.0 / rows
    for i, poly in enumerate(mesh.polygons):
        if len(poly) != 4:
            continue
        quad = [mesh.points[p] for p in poly]
        nx, ny, nz = mesh.polygon_normal(i)
        for r in range(rows):
            # Even rows sit in the middle of their cells; odd rows half a
            # cell over, on the cell lines, like shingles.
            odd = r % 2 == 1
            for c in range(cols + 1 if odd else cols):
                u = c * du if odd else (c + 0.5) * du
                v = (r + 0.5) * dv
                half_w = 0.5 * du * size
                half_h = 0.5 * dv * size
                left = bilinear(quad, max(0.0, u - half_w), v)
                right = bilinear(quad, min(1.0, u + half_w), v)
                back = bilinear(quad, u, max(0.0, v - half_h))
                tip = bilinear(quad, u, min(1.0, v + half_h))
                tip = (tip[0] + nx * lift, tip[1] + ny * lift, tip[2] + nz * lift)
                ids = [out.add_point(p) for p in (back, right, tip, left)]
                out.add_polygon(ids, channels["material"])
    return out

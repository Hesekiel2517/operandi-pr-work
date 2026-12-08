# python
# Flip Poly: turns the selected polygons round (all of them when the
# op's Selection picks none) by reversing their point order. UV corners
# follow their points.
# channels:
#   flip: boolean = True  "Flip"


def run(mesh, channels):
    if not channels["flip"]:
        return None
    for i in mesh.selection():
        mesh.polygons[i] = mesh.polygons[i][::-1]
        for corners in mesh.uvs.values():
            if corners[i] is not None:
                corners[i] = corners[i][::-1]
    return mesh

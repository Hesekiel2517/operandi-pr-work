// Original test archive. Build with the vendored Alembic and Imath used by
// operandi-alembic, then run with the output .abc path as the only argument.
#include <Alembic/AbcCoreOgawa/All.h>
#include <Alembic/AbcGeom/All.h>
#include <limits>
#include <vector>

using namespace Alembic::AbcGeom;

void patch(OObject parent, const char *name, GeometryScope scope,
           std::vector<N3f> values, std::vector<uint32_t> table = {}) {
    const std::vector<V3f> points{{0, 0, 0}, {1, 0, 0}, {0, 1, 0}, {1, 1, 0}};
    const std::vector<int32_t> counts{3, 3}, indices{0, 2, 1, 1, 2, 3};
    ON3fGeomParam::Sample normals(N3fArraySample(values), scope);
    if (!table.empty()) normals.setIndices(UInt32ArraySample(table));
    OPolyMesh poly(parent, name);
    poly.getSchema().set(OPolyMeshSchema::Sample(V3fArraySample(points),
        Int32ArraySample(indices), Int32ArraySample(counts), {}, normals));
}

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    OArchive archive(Alembic::AbcCoreOgawa::WriteArchive(), argv[1]);
    OObject top = archive.getTop();
    const N3f a(1, 2, 3), b(4, 5, 6);
    patch(top, "Vertex", kVertexScope, {a, b}, {0, 1, 1, 0});
    patch(top, "Varying", kVaryingScope, {b, a, b, a});
    patch(top, "Uniform", kUniformScope, {a, b});
    patch(top, "Seam", kFacevaryingScope, {a, b}, {0, 0, 1, 0, 1, 1});
    patch(top, "SurplusConstant", kConstantScope, {a, b});
    patch(top, "Nonfinite", kConstantScope, {{0, std::numeric_limits<float>::infinity(), 1}});
    XformSample scale;
    OXform mirror(top, "Mirror");
    scale.setScale(V3d(-2, 4, 1));
    mirror.getSchema().set(scale);
    patch(mirror, "Scaled", kConstantScope, {{2, 4, 3}});
    OXform flat(top, "Flat");
    XformSample collapse;
    collapse.setScale(V3d(1, 1, 0));
    flat.getSchema().set(collapse);
    patch(flat, "Collapsed", kConstantScope, {a});
}

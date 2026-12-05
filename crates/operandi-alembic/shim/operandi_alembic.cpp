// Operandi's C interface to the Alembic library. GPL-3.0-or-later, Operandi.
// Alembic stores polygons wound clockwise seen from the front; Operandi
// winds them counter-clockwise, so both directions reverse each polygon.
#include "operandi_alembic.h"

#include <Alembic/AbcCoreOgawa/All.h>
#include <Alembic/AbcGeom/All.h>

#include <cstring>
#include <exception>
#include <string>
#include <vector>

namespace {

using namespace Alembic::AbcGeom;

void set_error(char *error, size_t len, const std::string &text) {
    if (error == nullptr || len == 0) return;
    std::strncpy(error, text.c_str(), len - 1);
    error[len - 1] = '\0';
}

struct Reader {
    void *context;
    OaMeshFn on_mesh;
};

// Per-corner UVs from a UV parameter, or empty when it has none usable.
std::vector<float> corner_uvs(IV2fGeomParam param, const Int32ArraySample &indices,
                              size_t points) {
    std::vector<float> out;
    if (!param.valid()) return out;
    IV2fGeomParam::Sample sample = param.getExpandedValue(ISampleSelector());
    V2fArraySamplePtr values = sample.getVals();
    if (!values) return out;
    const size_t corners = indices.size();
    GeometryScope scope = sample.getScope();
    if (scope == kFacevaryingScope && values->size() == corners) {
        out.reserve(corners * 2);
        for (size_t i = 0; i < corners; ++i) {
            out.push_back((*values)[i].x);
            out.push_back((*values)[i].y);
        }
    } else if ((scope == kVertexScope || scope == kVaryingScope) && values->size() == points) {
        out.reserve(corners * 2);
        for (size_t i = 0; i < corners; ++i) {
            const int32_t v = indices[i];
            if (v < 0 || static_cast<size_t>(v) >= points) return {};
            out.push_back((*values)[v].x);
            out.push_back((*values)[v].y);
        }
    }
    return out;
}

// Per-corner normals from the N parameter (#540 follow-up), three floats a
// corner, in world space; empty when it has none usable. Per-point,
// per-polygon and single values are spread to the corners. Normals turn
// by the inverse transpose of `world`, so a scaled item keeps them
// perpendicular; their length is kept as the turn leaves it (shading
// normalises when it reads, as for OBJ `vn`).
std::vector<float> corner_normals(IN3fGeomParam param, const Int32ArraySample &counts,
                                  const Int32ArraySample &indices, size_t points,
                                  const M44d &world) {
    std::vector<float> out;
    if (!param.valid()) return out;
    IN3fGeomParam::Sample sample = param.getExpandedValue(ISampleSelector());
    N3fArraySamplePtr values = sample.getVals();
    if (!values || values->size() == 0) return out;
    const size_t corners = indices.size();
    // Which value each corner takes, or nothing when the sizes don't fit.
    std::vector<size_t> pick(corners);
    switch (sample.getScope()) {
    case kFacevaryingScope:
        if (values->size() != corners) return out;
        for (size_t i = 0; i < corners; ++i) pick[i] = i;
        break;
    case kVertexScope:
    case kVaryingScope:
        if (values->size() != points) return out;
        for (size_t i = 0; i < corners; ++i) {
            const int32_t v = indices[i];
            if (v < 0 || static_cast<size_t>(v) >= points) return out;
            pick[i] = static_cast<size_t>(v);
        }
        break;
    case kUniformScope: {
        if (values->size() != counts.size()) return out;
        size_t at = 0;
        for (size_t f = 0; f < counts.size(); ++f) {
            const int32_t n = counts[f];
            if (n < 0 || at + static_cast<size_t>(n) > corners) return out;
            for (int32_t c = 0; c < n; ++c) pick[at++] = f;
        }
        if (at != corners) return out;
        break;
    }
    case kConstantScope:
        for (size_t i = 0; i < corners; ++i) pick[i] = 0;
        break;
    default:
        return out;
    }
    const M44d turn = world.inverse().transposed();
    out.reserve(corners * 3);
    for (size_t i = 0; i < corners; ++i) {
        V3d n;
        turn.multDirMatrix(V3d((*values)[pick[i]]), n);
        out.push_back(static_cast<float>(n.x));
        out.push_back(static_cast<float>(n.y));
        out.push_back(static_cast<float>(n.z));
    }
    return out;
}

void emit(Reader &reader, const std::string &name, const M44d &world, P3fArraySamplePtr positions,
          Int32ArraySamplePtr face_counts, Int32ArraySamplePtr face_indices,
          std::vector<float> uvs, std::vector<float> normals) {
    if (!positions || !face_counts || !face_indices) return;
    std::vector<double> points;
    points.reserve(positions->size() * 3);
    for (size_t i = 0; i < positions->size(); ++i) {
        const V3d p = V3d((*positions)[i]) * world;
        points.push_back(p.x);
        points.push_back(p.y);
        points.push_back(p.z);
    }
    const bool mirrored = world.determinant() < 0.0;
    std::vector<int32_t> counts(face_counts->get(), face_counts->get() + face_counts->size());
    std::vector<int32_t> indices(face_indices->get(), face_indices->get() + face_indices->size());
    // Reverse each polygon unless a mirroring transform already did.
    if (!mirrored) {
        size_t at = 0;
        for (int32_t n : counts) {
            if (n < 0 || at + static_cast<size_t>(n) > indices.size()) break;
            for (int32_t a = 1, b = n - 1; a < b; ++a, --b) {
                std::swap(indices[at + a], indices[at + b]);
                if (!uvs.empty()) {
                    std::swap(uvs[2 * (at + a)], uvs[2 * (at + b)]);
                    std::swap(uvs[2 * (at + a) + 1], uvs[2 * (at + b) + 1]);
                }
                if (!normals.empty()) {
                    for (int k = 0; k < 3; ++k)
                        std::swap(normals[3 * (at + a) + k], normals[3 * (at + b) + k]);
                }
            }
            at += static_cast<size_t>(n);
        }
    }
    OaMesh mesh;
    mesh.name = name.c_str();
    mesh.points = points.data();
    mesh.point_count = positions->size();
    mesh.face_counts = counts.data();
    mesh.face_count = counts.size();
    mesh.indices = indices.data();
    mesh.index_count = indices.size();
    mesh.uvs = uvs.empty() ? nullptr : uvs.data();
    mesh.normals = normals.empty() ? nullptr : normals.data();
    reader.on_mesh(reader.context, &mesh);
}

void walk(Reader &reader, const IObject &object, const M44d &parent) {
    M44d world = parent;
    const MetaData &meta = object.getMetaData();
    if (IXform::matches(meta)) {
        IXform xform(object, kWrapExisting);
        XformSample sample;
        xform.getSchema().get(sample, ISampleSelector());
        world = sample.getInheritsXforms() ? sample.getMatrix() * parent : sample.getMatrix();
    } else if (IPolyMesh::matches(meta)) {
        IPolyMesh poly(object, kWrapExisting);
        IPolyMeshSchema &schema = poly.getSchema();
        IPolyMeshSchema::Sample sample;
        schema.get(sample, ISampleSelector());
        std::vector<float> uvs;
        std::vector<float> normals;
        if (sample.getFaceIndices() && sample.getPositions()) {
            uvs = corner_uvs(schema.getUVsParam(), *sample.getFaceIndices(),
                             sample.getPositions()->size());
            if (sample.getFaceCounts())
                normals = corner_normals(schema.getNormalsParam(), *sample.getFaceCounts(),
                                         *sample.getFaceIndices(),
                                         sample.getPositions()->size(), world);
        }
        emit(reader, object.getName(), world, sample.getPositions(), sample.getFaceCounts(),
             sample.getFaceIndices(), std::move(uvs), std::move(normals));
    } else if (ISubD::matches(meta)) {
        ISubD subd(object, kWrapExisting);
        ISubDSchema &schema = subd.getSchema();
        ISubDSchema::Sample sample;
        schema.get(sample, ISampleSelector());
        std::vector<float> uvs;
        if (sample.getFaceIndices() && sample.getPositions())
            uvs = corner_uvs(schema.getUVsParam(), *sample.getFaceIndices(),
                             sample.getPositions()->size());
        // Subdivision meshes carry no normals in Alembic: shading makes them.
        emit(reader, object.getName(), world, sample.getPositions(), sample.getFaceCounts(),
             sample.getFaceIndices(), std::move(uvs), {});
    }
    for (size_t i = 0; i < object.getNumChildren(); ++i) walk(reader, object.getChild(i), world);
}

} // namespace

extern "C" int oa_read(const char *path, void *context, OaMeshFn on_mesh, char *error,
                       size_t error_len) {
    try {
        IArchive archive(Alembic::AbcCoreOgawa::ReadArchive(), path, ErrorHandler::kThrowPolicy);
        if (!archive.valid()) {
            set_error(error, error_len, "not an Alembic (Ogawa) archive");
            return 1;
        }
        Reader reader{context, on_mesh};
        M44d identity;
        identity.makeIdentity();
        walk(reader, archive.getTop(), identity);
        return 0;
    } catch (const std::exception &e) {
        set_error(error, error_len, e.what());
    } catch (...) {
        set_error(error, error_len, "unknown Alembic error");
    }
    return 1;
}

extern "C" int oa_write(const char *path, const OaMesh *meshes, size_t count, char *error,
                        size_t error_len) {
    try {
        OArchive archive(Alembic::AbcCoreOgawa::WriteArchive(), path,
                         Alembic::Abc::MetaData(), ErrorHandler::kThrowPolicy);
        OObject top = archive.getTop();
        for (size_t m = 0; m < count; ++m) {
            const OaMesh &mesh = meshes[m];
            std::vector<V3f> points(mesh.point_count);
            for (size_t i = 0; i < mesh.point_count; ++i)
                points[i] = V3f(static_cast<float>(mesh.points[3 * i]),
                                static_cast<float>(mesh.points[3 * i + 1]),
                                static_cast<float>(mesh.points[3 * i + 2]));
            std::vector<int32_t> counts(mesh.face_counts, mesh.face_counts + mesh.face_count);
            std::vector<int32_t> indices(mesh.indices, mesh.indices + mesh.index_count);
            std::vector<V2f> uvs;
            if (mesh.uvs != nullptr) {
                uvs.resize(mesh.index_count);
                for (size_t i = 0; i < mesh.index_count; ++i)
                    uvs[i] = V2f(mesh.uvs[2 * i], mesh.uvs[2 * i + 1]);
            }
            std::vector<N3f> normals;
            if (mesh.normals != nullptr) {
                normals.resize(mesh.index_count);
                for (size_t i = 0; i < mesh.index_count; ++i)
                    normals[i] = N3f(mesh.normals[3 * i], mesh.normals[3 * i + 1],
                                     mesh.normals[3 * i + 2]);
            }
            size_t at = 0;
            for (int32_t n : counts) {
                for (int32_t a = 1, b = n - 1; a < b; ++a, --b) {
                    std::swap(indices[at + a], indices[at + b]);
                    if (!uvs.empty()) std::swap(uvs[at + a], uvs[at + b]);
                    if (!normals.empty()) std::swap(normals[at + a], normals[at + b]);
                }
                at += static_cast<size_t>(n);
            }
            OPolyMesh poly(top, mesh.name);
            OV2fGeomParam::Sample uv_sample;
            if (!uvs.empty())
                uv_sample = OV2fGeomParam::Sample(V2fArraySample(uvs), kFacevaryingScope);
            ON3fGeomParam::Sample normal_sample;
            if (!normals.empty())
                normal_sample = ON3fGeomParam::Sample(N3fArraySample(normals), kFacevaryingScope);
            OPolyMeshSchema::Sample sample(V3fArraySample(points), Int32ArraySample(indices),
                                           Int32ArraySample(counts), uv_sample, normal_sample);
            poly.getSchema().set(sample);
        }
        return 0;
    } catch (const std::exception &e) {
        set_error(error, error_len, e.what());
    } catch (...) {
        set_error(error, error_len, "unknown Alembic error");
    }
    return 1;
}

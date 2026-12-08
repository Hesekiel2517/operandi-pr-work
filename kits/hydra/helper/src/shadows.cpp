// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Shadows in Storm. Storm draws shadow maps for distant lights when three
// things line up, none of which UsdImaging supplies for a USD light:
//
//   - the task controller's shadow task is on (HdxTaskControllerSceneIndex::
//     SetEnableShadows, reached through UsdImagingGLEngine's protected
//     task controller: see ShadowEngine in storm.cpp);
//   - the light says it casts shadows (`hasShadow`);
//   - the light carries `shadowParams` (HdxShadowParams: on, map size,
//     bias, blur and the matrix that places the shadow map) and a
//     `shadowCollection` (what casts).
//
// This file adds the last two to every distant light with a filtering
// scene index, registered for Storm through OpenUSD's public scene index
// plugin registry (RegisterSceneIndexForRenderer with a callback). Each
// light's shadow map is an orthographic view along the light that covers
// the whole stage's bounds.
//
// Storm's shadow task only takes simple and distant lights, so sphere,
// rect, disk, cylinder and spot lights light the scene without shadows,
// and dome lights never cast them in Storm.
//
// Not on the Mac: Storm's shadow maps don't draw with its Metal graphics
// in OpenUSD 26.08, so storm.cpp turns this on only for OpenGL and Vulkan.
// OpenGL on Linux draws them (Hydra H5, 2026-11-30).
// Recheck Metal at the next OpenUSD update.
#include "helper.h"

#include <pxr/base/gf/frustum.h>
#include <pxr/base/gf/range2d.h>
#include <pxr/base/gf/rotation.h>
#include <pxr/imaging/cameraUtil/framing.h>
#include <pxr/imaging/hd/filteringSceneIndex.h>
#include <pxr/imaging/hd/light.h>
#include <pxr/imaging/hd/lightSchema.h>
#include <pxr/imaging/hd/overlayContainerDataSource.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/rprimCollection.h>
#include <pxr/imaging/hd/sceneIndexPluginRegistry.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/imaging/hd/xformSchema.h>
#include <pxr/imaging/hdx/shadowMatrixComputation.h>
#include <pxr/imaging/hdx/simpleLightTask.h>

#include <memory>
#include <mutex>

PXR_NAMESPACE_USING_DIRECTIVE

namespace operandi_hydra {

namespace {

// The shared state the scene index reads: set by `set_shadow_options`
// before each render.
struct State {
    std::mutex mutex;
    ShadowOptions options;
};
State& state() {
    static State s;
    return s;
}

// A fixed shadow map placement: the camera's framing doesn't change it.
class FixedShadowMatrix : public HdxShadowMatrixComputation {
public:
    explicit FixedShadowMatrix(const GfMatrix4d& m) : _m(m) {}
    std::vector<GfMatrix4d> Compute(const GfVec4f&, CameraUtilConformWindowPolicy) override {
        return {_m};
    }
    std::vector<GfMatrix4d> Compute(const CameraUtilFraming&,
                                    CameraUtilConformWindowPolicy) override {
        return {_m};
    }

private:
    GfMatrix4d _m;
};

// The shadow map's view and projection for a distant light whose world
// transform is `light` (it shines along its -Z), covering a sphere at
// `centre` of `radius`.
GfMatrix4d distant_shadow_matrix(const GfMatrix4d& light, const GfVec3d& centre, double radius) {
    GfVec3d z = light.TransformDir(GfVec3d(0, 0, 1));
    if (z.GetLength() < 1e-12) z = GfVec3d(0, 0, 1);
    z.Normalize();
    // Any up that isn't along the light.
    GfVec3d up = std::abs(z[1]) < 0.99 ? GfVec3d(0, 1, 0) : GfVec3d(1, 0, 0);
    const GfVec3d eye = centre + z * (radius * 2.0);
    GfFrustum frustum;
    frustum.SetProjectionType(GfFrustum::Orthographic);
    frustum.SetWindow(GfRange2d(GfVec2d(-radius, -radius), GfVec2d(radius, radius)));
    frustum.SetNearFar(GfRange1d(radius * 0.5, radius * 3.5));
    const GfMatrix4d view = GfMatrix4d().SetLookAt(eye, centre, up);
    frustum.SetPositionAndRotationFromMatrix(view.GetInverse());
    return frustum.ComputeViewMatrix() * frustum.ComputeProjectionMatrix();
}

class ShadowSceneIndex;
TF_DECLARE_REF_PTRS(ShadowSceneIndex);

class ShadowSceneIndex : public HdSingleInputFilteringSceneIndexBase {
public:
    static ShadowSceneIndexRefPtr New(const HdSceneIndexBaseRefPtr& input) {
        return TfCreateRefPtr(new ShadowSceneIndex(input));
    }

    HdSceneIndexPrim GetPrim(const SdfPath& path) const override {
        HdSceneIndexPrim prim = _GetInputSceneIndex()->GetPrim(path);
        if (prim.primType != HdPrimTypeTokens->distantLight || !prim.dataSource) return prim;
        ShadowOptions options;
        {
            std::lock_guard<std::mutex> lock(state().mutex);
            options = state().options;
        }
        if (!options.enabled) return prim;
        GfMatrix4d xform(1.0);
        if (HdMatrixDataSourceHandle m = HdXformSchema::GetFromParent(prim.dataSource).GetMatrix()) {
            xform = m->GetTypedValue(0.0f);
        }
        // shadow:enable off on the light (UsdLuxShadowAPI) keeps it
        // shadowless.
        bool casts = true;
        if (HdContainerDataSourceHandle light = HdLightSchema::GetFromParent(prim.dataSource).GetContainer()) {
            if (auto v = HdSampledDataSource::Cast(light->Get(HdLightTokens->shadowEnable))) {
                casts = v->GetValue(0.0f).GetWithDefault<bool>(true);
            }
        }
        HdxShadowParams params;
        params.enabled = casts;
        params.resolution = options.resolution;
        params.bias = options.bias;
        params.blur = options.blur;
        params.shadowMatrix = std::make_shared<FixedShadowMatrix>(
            distant_shadow_matrix(xform, options.centre, options.radius));
        const HdRprimCollection casters(HdTokens->geometry,
                                        HdReprSelector(HdReprTokens->refined));
        HdContainerDataSourceHandle extra = HdRetainedContainerDataSource::New(
            HdLightSchemaTokens->light,
            HdRetainedContainerDataSource::New(
                HdLightTokens->hasShadow, HdRetainedTypedSampledDataSource<bool>::New(casts),
                HdLightTokens->shadowParams,
                HdRetainedTypedSampledDataSource<HdxShadowParams>::New(params),
                HdLightTokens->shadowCollection,
                HdRetainedTypedSampledDataSource<HdRprimCollection>::New(casters)));
        prim.dataSource = HdOverlayContainerDataSource::New(extra, prim.dataSource);
        return prim;
    }

    SdfPathVector GetChildPrimPaths(const SdfPath& path) const override {
        return _GetInputSceneIndex()->GetChildPrimPaths(path);
    }

protected:
    explicit ShadowSceneIndex(const HdSceneIndexBaseRefPtr& input)
        : HdSingleInputFilteringSceneIndexBase(input) {}

    void _PrimsAdded(const HdSceneIndexBase&,
                     const HdSceneIndexObserver::AddedPrimEntries& entries) override {
        _SendPrimsAdded(entries);
    }
    void _PrimsRemoved(const HdSceneIndexBase&,
                       const HdSceneIndexObserver::RemovedPrimEntries& entries) override {
        _SendPrimsRemoved(entries);
    }
    void _PrimsDirtied(const HdSceneIndexBase&,
                       const HdSceneIndexObserver::DirtiedPrimEntries& entries) override {
        _SendPrimsDirtied(entries);
    }
};

}  // namespace

void set_shadow_options(const ShadowOptions& options) {
    std::lock_guard<std::mutex> lock(state().mutex);
    state().options = options;
}

void register_shadow_scene_index() {
    static std::once_flag once;
    std::call_once(once, [] {
        // "GL" is Storm's display name.
        HdSceneIndexPluginRegistry::GetInstance().RegisterSceneIndexForRenderer(
            "GL",
            [](const std::string&, const HdSceneIndexBaseRefPtr& input,
               const HdContainerDataSourceHandle&) -> HdSceneIndexBaseRefPtr {
                return ShadowSceneIndex::New(input);
            },
            nullptr, 0, HdSceneIndexPluginRegistry::InsertionOrderAtEnd);
    });
}

}  // namespace operandi_hydra

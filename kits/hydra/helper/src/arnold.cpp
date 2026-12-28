// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Arnold 7.5.4.2, measured against Cycles and Storm:
//  - OpenPBR's `emission_luminance` is in nits, a thousand of them to 1.
//    The MaterialX graph other renderers follow takes it as it is.
//  - A picture read with its alpha has its colours multiplied by it
//    already, so blending it by that alpha darkens it twice.
//  - A picture's colours are converted to the space Arnold works in,
//    ACEScg unless it's told, and stay in it in the finished picture;
//    written-out colours aren't. Working in linear Rec.709, which the
//    snapshot's colours are in, leaves nothing to convert.
#include "arnold.h"

#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usdShade/shader.h>

#include <cstdlib>
#include <vector>

PXR_NAMESPACE_USING_DIRECTIVE

namespace operandi_hydra {

namespace {

constexpr float kNitsPerUnit = 1000.0f;
constexpr int kAlpha = 3;

const TfToken kOut("out"), kIn("in");

TfToken id_of(const UsdShadeShader& shader) {
    TfToken id;
    shader.GetIdAttr().Get(&id);
    return id;
}

// A node beside `shader`, called after it.
UsdShadeShader beside(const UsdShadeShader& shader, const std::string& what, const char* id) {
    UsdShadeShader made = UsdShadeShader::Define(
        shader.GetPrim().GetStage(),
        shader.GetPath().GetParentPath().AppendChild(
            TfToken(shader.GetPrim().GetName().GetString() + "_" + what)));
    made.CreateIdAttr().Set(TfToken(id));
    return made;
}

void glow_in_nits(const UsdShadeShader& surface) {
    UsdShadeInput input = surface.GetInput(TfToken("emission_luminance"));
    if (!input) return;
    const auto sources = input.GetConnectedSources();
    if (sources.empty()) {
        float strength = 0;
        if (input.Get(&strength)) input.Set(strength * kNitsPerUnit);
        return;
    }
    UsdShadeShader nits = beside(surface, "nits", "ND_multiply_float");
    nits.CreateInput(TfToken("in1"), SdfValueTypeNames->Float).ConnectToSource(sources[0]);
    nits.CreateInput(TfToken("in2"), SdfValueTypeNames->Float).Set(kNitsPerUnit);
    input.ConnectToSource(nits.CreateOutput(kOut, SdfValueTypeNames->Float));
}

// Whether `shader` reads a colour with alpha for its colour alone.
bool drops_alpha(const UsdShadeShader& shader) {
    const TfToken id = id_of(shader);
    if (id == "ND_convert_color4_color3") return true;
    int index = kAlpha;
    const UsdShadeInput input = shader.GetInput(TfToken("index"));
    return id == "ND_extract_color4" && input && input.Get(&index) && index != kAlpha;
}

// `picture` with its alpha divided out. An alpha of 0 divides by 1: there
// is no colour there, or Arnold dropped an alpha that was full everywhere.
// (ND_unpremult_color4 makes both black.)
UsdShadeOutput straight(const UsdShadeShader& picture) {
    const UsdShadeOutput read = picture.GetOutput(kOut);
    UsdShadeShader alpha = beside(picture, "alpha", "ND_extract_color4");
    alpha.CreateInput(kIn, SdfValueTypeNames->Color4f).ConnectToSource(read);
    alpha.CreateInput(TfToken("index"), SdfValueTypeNames->Int).Set(kAlpha);
    const UsdShadeOutput a = alpha.CreateOutput(kOut, SdfValueTypeNames->Float);
    UsdShadeShader by = beside(picture, "by", "ND_ifequal_float");
    by.CreateInput(TfToken("value1"), SdfValueTypeNames->Float).ConnectToSource(a);
    by.CreateInput(TfToken("value2"), SdfValueTypeNames->Float).Set(0.0f);
    by.CreateInput(TfToken("in1"), SdfValueTypeNames->Float).Set(1.0f);
    by.CreateInput(TfToken("in2"), SdfValueTypeNames->Float).ConnectToSource(a);
    UsdShadeShader divided = beside(picture, "straight", "ND_divide_color4FA");
    divided.CreateInput(TfToken("in1"), SdfValueTypeNames->Color4f).ConnectToSource(read);
    divided.CreateInput(TfToken("in2"), SdfValueTypeNames->Float)
        .ConnectToSource(by.CreateOutput(kOut, SdfValueTypeNames->Float));
    return divided.CreateOutput(kOut, SdfValueTypeNames->Color4f);
}

void straight_colours(const UsdShadeShader& picture, const std::vector<UsdShadeShader>& shaders) {
    UsdShadeOutput colours;
    for (const UsdShadeShader& reader : shaders) {
        UsdShadeInput input = reader.GetInput(kIn);
        if (!input || !drops_alpha(reader)) continue;
        const auto sources = input.GetConnectedSources();
        if (sources.empty() || sources[0].source.GetPath() != picture.GetPath()) continue;
        if (!colours) colours = straight(picture);
        input.ConnectToSource(colours);
    }
}

}  // namespace

bool arnold_workarounds(const std::string& renderer) {
    const char* wanted = std::getenv("OPERANDI_ARNOLD_WORKAROUNDS");
    if (wanted && *wanted) return std::string(wanted) != "0";
    return renderer == "arnold";
}

void arnold_material(const UsdShadeMaterial& material) {
    // Listed first: rewiring adds prims.
    std::vector<UsdShadeShader> shaders;
    for (const UsdPrim& prim : UsdPrimRange(material.GetPrim())) {
        if (UsdShadeShader shader{prim}) shaders.push_back(shader);
    }
    for (const UsdShadeShader& shader : shaders) {
        const TfToken id = id_of(shader);
        if (id == "ND_open_pbr_surface_surfaceshader") glow_in_nits(shader);
        else if (id == "ND_image_color4") straight_colours(shader, shaders);
    }
}

void arnold_settings(std::map<std::string, VtValue>* settings) {
    settings->emplace("arnold:global:color_space_linear", VtValue(std::string("lin_rec709")));
}

}  // namespace operandi_hydra

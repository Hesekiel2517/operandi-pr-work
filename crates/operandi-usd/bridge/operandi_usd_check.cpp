/* Operandi's own: conformance helpers for exported USD (issue #226).
 *
 * ou_validate runs OpenUSD's validation framework (UsdValidation, the
 * library behind `usdchecker`) over a file, so the conformance tests need
 * no Python, plus Operandi's extent rule (check_extents). ou_set_kind writes model kinds (the rule is in src/kind.rs).
 * ou_author_extents gives every Boundable prim the writers left without
 * one (point instancers, lights, skel roots) its extent.
 * OpenUSD is TOST-1.0 (Apache-2.0 with a different trademark section). */
#include "operandi_usd.h"

#include <pxr/base/js/json.h>
#include <pxr/base/tf/errorMark.h>
#include <pxr/base/tf/stringUtils.h>
#include <pxr/usd/kind/registry.h>
#include <pxr/usd/usd/modelAPI.h>
#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usdGeom/boundable.h>
#include <pxr/usd/usdSkel/root.h>
#include <pxr/usdValidation/usdValidation/context.h>
#include <pxr/usdValidation/usdValidation/error.h>
#include <pxr/usdValidation/usdValidation/registry.h>
#include <pxr/usdValidation/usdValidation/validator.h>

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <set>
#include <vector>
#include <string>

struct OuStage {
  pxr::UsdStageRefPtr stage;
  pxr::SdfLayerRefPtr layer;
};

namespace {

void put_text(char *out, size_t len, const std::string &text)
{
  if (out == nullptr || len == 0) {
    return;
  }
  const size_t n = std::min(len - 1, text.size());
  std::memcpy(out, text.data(), n);
  out[n] = '\0';
}

char *owned(const std::string &text)
{
  char *out = static_cast<char *>(std::malloc(text.size() + 1));
  if (out != nullptr) {
    std::memcpy(out, text.c_str(), text.size() + 1);
  }
  return out;
}

const char *type_name(pxr::UsdValidationErrorType type)
{
  switch (type) {
    case pxr::UsdValidationErrorType::Error:
      return "error";
    case pxr::UsdValidationErrorType::Warn:
      return "warning";
    case pxr::UsdValidationErrorType::Info:
      return "info";
    default:
      return "none";
  }
}

/* The times `prim`'s extent can change at: its own attributes' samples,
 * and for a SkelRoot (whose extent is its deformed meshes') every sample
 * below it. Empty when nothing is animated. */
std::set<double> extent_times(const pxr::UsdPrim &prim)
{
  std::set<double> times;
  auto add = [&](const pxr::UsdPrim &p) {
    for (const pxr::UsdAttribute &a : p.GetAttributes()) {
      std::vector<double> samples;
      if (a.GetTimeSamples(&samples)) {
        times.insert(samples.begin(), samples.end());
      }
    }
  };
  add(prim);
  if (prim.IsA<pxr::UsdSkelRoot>()) {
    /* Skeleton animations are bound by relationship and may sit anywhere
     * below the root. */
    for (const pxr::UsdPrim &p : pxr::UsdPrimRange::AllPrims(prim)) {
      add(p);
    }
  }
  return times;
}

bool close(const pxr::VtVec3fArray &a, const pxr::VtVec3fArray &b)
{
  if (a.size() != 2 || b.size() != 2) {
    return false;
  }
  for (size_t i = 0; i < 2; i++) {
    for (size_t j = 0; j < 3; j++) {
      const float scale = std::max(1.0f, std::abs(b[i][j]));
      if (std::abs(a[i][j] - b[i][j]) > 1e-4f * scale) {
        return false;
      }
    }
  }
  return true;
}

/* Operandi's own rule beside OpenUSD's validators ("operandi:ExtentChecker"):
 * every Boundable prim has an authored extent, equal to the one OpenUSD
 * computes at the default time and at every time its inputs change. */
void check_extents(const pxr::UsdStageRefPtr &stage, pxr::JsArray &out)
{
  auto report = [&](const pxr::UsdPrim &prim, const std::string &message) {
    pxr::JsObject item;
    item["validator"] = pxr::JsValue(std::string("operandi:ExtentChecker"));
    item["type"] = pxr::JsValue(std::string("error"));
    item["message"] = pxr::JsValue(message);
    pxr::JsArray sites;
    sites.push_back(pxr::JsValue(prim.GetPath().GetString()));
    item["sites"] = pxr::JsValue(sites);
    out.push_back(pxr::JsValue(item));
  };
  for (const pxr::UsdPrim &prim : stage->TraverseAll()) {
    pxr::UsdGeomBoundable boundable(prim);
    if (!boundable) {
      continue;
    }
    pxr::UsdAttribute attr = boundable.GetExtentAttr();
    if (!attr.HasAuthoredValue()) {
      report(prim, prim.GetTypeName().GetString() + " has no extent");
      continue;
    }
    std::set<double> times = extent_times(prim);
    std::vector<double> own;
    attr.GetTimeSamples(&own);
    times.insert(own.begin(), own.end());
    std::vector<pxr::UsdTimeCode> codes{pxr::UsdTimeCode::Default()};
    for (const double t : times) {
      codes.push_back(pxr::UsdTimeCode(t));
    }
    for (const pxr::UsdTimeCode &t : codes) {
      pxr::VtVec3fArray have, want;
      if (!pxr::UsdGeomBoundable::ComputeExtentFromPlugins(boundable, t, &want)) {
        continue;
      }
      if (!attr.Get(&have, t) || !close(have, want)) {
        report(prim,
               "extent at " + (t.IsDefault() ? std::string("the default time") :
                                               "time " + std::to_string(t.GetValue())) +
                   " isn't the one OpenUSD computes");
        break;
      }
    }
  }
}

}  // namespace

extern "C" {

int ou_author_extents(OuStage *stage, char *error, size_t error_len)
{
  pxr::TfErrorMark mark;
  try {
    if (stage == nullptr) {
      put_text(error, error_len, "no stage");
      return 0;
    }
    /* Deepest first, so a prim's extent can use its children's. */
    std::vector<pxr::UsdPrim> prims;
    for (const pxr::UsdPrim &prim : stage->stage->TraverseAll()) {
      prims.push_back(prim);
    }
    for (auto it = prims.rbegin(); it != prims.rend(); ++it) {
      pxr::UsdGeomBoundable boundable(*it);
      if (!boundable || boundable.GetExtentAttr().HasAuthoredValue()) {
        continue;
      }
      pxr::VtVec3fArray extent;
      if (!pxr::UsdGeomBoundable::ComputeExtentFromPlugins(
              boundable, pxr::UsdTimeCode::Default(), &extent))
      {
        continue;
      }
      pxr::UsdAttribute attr = boundable.CreateExtentAttr();
      attr.Set(extent);
      for (const double t : extent_times(*it)) {
        if (pxr::UsdGeomBoundable::ComputeExtentFromPlugins(boundable, pxr::UsdTimeCode(t), &extent)) {
          attr.Set(extent, pxr::UsdTimeCode(t));
        }
      }
    }
    mark.Clear();
    return 1;
  }
  catch (const std::exception &e) {
    put_text(error, error_len, std::string("Couldn't work out extents: ") + e.what());
  }
  catch (...) {
    put_text(error, error_len, "Couldn't work out extents");
  }
  mark.Clear();
  return 0;
}

char *ou_validate(const char *path, char *error, size_t error_len)
{
  pxr::TfErrorMark mark;
  try {
    if (path == nullptr) {
      put_text(error, error_len, "no path");
      return nullptr;
    }
    pxr::UsdStageRefPtr stage = pxr::UsdStage::Open(path);
    if (!stage) {
      std::string text = "Couldn't open the USD file";
      for (const pxr::TfError &e : mark) {
        text += "; " + e.GetCommentary();
      }
      mark.Clear();
      put_text(error, error_len, text);
      return nullptr;
    }
    const bool usdz = pxr::TfStringToLower(pxr::TfStringGetSuffix(path)) == "usdz";
    /* Every registered validator, as `usdchecker` runs them, except
     * suites (they repeat their members) and the USDZ packaging rules for
     * files that aren't packages. */
    pxr::UsdValidationRegistry &registry = pxr::UsdValidationRegistry::GetInstance();
    pxr::UsdValidationValidatorMetadataVector chosen;
    for (const pxr::UsdValidationValidatorMetadata &m : registry.GetAllValidatorMetadata()) {
      if (m.isSuite) {
        continue;
      }
      const bool usdz_rule = std::find(m.keywords.begin(),
                                       m.keywords.end(),
                                       pxr::TfToken("UsdzValidators")) != m.keywords.end();
      if (usdz_rule && !usdz) {
        continue;
      }
      chosen.push_back(m);
    }
    pxr::UsdValidationContext context(chosen);
    const pxr::UsdValidationErrorVector found = context.Validate(stage);

    pxr::JsArray out;
    for (const pxr::UsdValidationError &e : found) {
      if (e.HasNoError()) {
        continue;
      }
      pxr::JsObject item;
      const pxr::UsdValidationValidator *v = e.GetValidator();
      item["validator"] = pxr::JsValue(v ? v->GetMetadata().name.GetString() : std::string());
      item["type"] = pxr::JsValue(std::string(type_name(e.GetType())));
      item["message"] = pxr::JsValue(e.GetMessage());
      pxr::JsArray sites;
      for (const pxr::UsdValidationErrorSite &site : e.GetSites()) {
        if (site.IsProperty()) {
          sites.push_back(pxr::JsValue(site.GetProperty().GetPath().GetString()));
        }
        else if (site.IsPrim()) {
          sites.push_back(pxr::JsValue(site.GetPrim().GetPath().GetString()));
        }
      }
      item["sites"] = pxr::JsValue(sites);
      out.push_back(pxr::JsValue(item));
    }
    check_extents(stage, out);
    /* Composition and reading problems OpenUSD raised as plain errors. */
    for (const pxr::TfError &e : mark) {
      pxr::JsObject item;
      item["validator"] = pxr::JsValue(std::string("TfError"));
      item["type"] = pxr::JsValue(std::string("error"));
      item["message"] = pxr::JsValue(e.GetCommentary());
      item["sites"] = pxr::JsValue(pxr::JsArray());
      out.push_back(pxr::JsValue(item));
    }
    mark.Clear();
    return owned(pxr::JsWriteToString(pxr::JsValue(out)));
  }
  catch (const std::exception &e) {
    put_text(error, error_len, std::string("Validation failed: ") + e.what());
  }
  catch (...) {
    put_text(error, error_len, "Validation failed");
  }
  mark.Clear();
  return nullptr;
}

int ou_set_kind(OuStage *stage, const char *path, const char *kind, char *error, size_t error_len)
{
  try {
    if (stage == nullptr || path == nullptr || kind == nullptr) {
      put_text(error, error_len, "no stage, path or kind");
      return 0;
    }
    const pxr::TfToken token(kind);
    if (!pxr::KindRegistry::HasKind(token)) {
      put_text(error, error_len, std::string("unknown kind ") + kind);
      return 0;
    }
    pxr::UsdPrim prim = stage->stage->GetPrimAtPath(pxr::SdfPath(path));
    if (!prim) {
      put_text(error, error_len, std::string("no prim at ") + path);
      return 0;
    }
    if (!pxr::UsdModelAPI(prim).SetKind(token)) {
      put_text(error, error_len, std::string("couldn't set the kind of ") + path);
      return 0;
    }
    return 1;
  }
  catch (const std::exception &e) {
    put_text(error, error_len, std::string("Couldn't set a kind: ") + e.what());
  }
  catch (...) {
    put_text(error, error_len, "Couldn't set a kind");
  }
  return 0;
}

}  // extern "C"

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Finding OpenUSD's plugin descriptions at run time. OpenUSD looks for
// plugInfo.json files to learn which renderers, file formats and image
// readers exist; libusd_ms finds the ones in usd/ next to itself, and the
// rest (Storm itself, the EXR/PNG image plugins) the kit carries in
// usd-plugins/. Nothing comes from the environment unless it is set, so
// the helper is self-contained wherever the kit is.
//
// Other kits add render delegates (the Arnold kit): Operandi names their
// plug-in folders in OPERANDI_HYDRA_PLUGIN_PATHS and the libraries they
// need, which the user installs (Arnold's libai), in
// OPERANDI_HYDRA_LIBRARIES (docs/KITS.md, "Hydra plug-ins"). Those
// libraries are loaded first, globally, so a plug-in linked against one
// finds it already loaded and needs no path to it baked in.
#include "helper.h"

#include <pxr/base/plug/registry.h>

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <iterator>
#include <string>
#include <vector>

#ifdef __APPLE__
#include <mach-o/dyld.h>
#endif
#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <dlfcn.h>
#endif

namespace fs = std::filesystem;
PXR_NAMESPACE_USING_DIRECTIVE

namespace operandi_hydra {

namespace {

fs::path executable_path(const std::string& argv0) {
#ifdef __APPLE__
    char buffer[4096];
    uint32_t size = sizeof buffer;
    if (_NSGetExecutablePath(buffer, &size) == 0) {
        std::error_code ec;
        fs::path p = fs::canonical(buffer, ec);
        if (!ec) return p;
    }
#elif defined(_WIN32)
    wchar_t buffer[32768];
    const DWORD size = GetModuleFileNameW(nullptr, buffer, DWORD(std::size(buffer)));
    if (size > 0 && size < std::size(buffer)) {
        std::error_code ec;
        fs::path p = fs::canonical(fs::path(buffer), ec);
        if (!ec) return p;
    }
#endif
    std::error_code ec;
    fs::path p = fs::canonical(argv0, ec);
    return ec ? fs::path(argv0) : p;
}

#ifdef _WIN32
constexpr char kPathSeparator = ';';
#else
constexpr char kPathSeparator = ':';
#endif

// An environment variable's PATH-like list, empty entries left out.
std::vector<std::string> env_list(const char* name) {
    std::vector<std::string> out;
    const char* value = std::getenv(name);
    if (!value) return out;
    std::string item;
    for (const char* c = value;; ++c) {
        if (*c == kPathSeparator || *c == '\0') {
            if (!item.empty()) out.push_back(item);
            item.clear();
            if (*c == '\0') break;
        } else {
            item += *c;
        }
    }
    return out;
}

// Load a library other kits' plug-ins link against, so it is already
// there when they load. A failure is reported; the plug-in that needs it
// then fails to load and Hydra leaves its renderer out.
void preload_library(const std::string& path) {
#ifdef _WIN32
    // Its own folder first for the DLLs beside it (ai.dll's licensing
    // libraries), then the usual places.
    const fs::path file = fs::u8path(path);
    HMODULE module = LoadLibraryExW(file.wstring().c_str(), nullptr,
                                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    if (!module) {
        std::fprintf(stderr, "operandi-hydra: can't load %s (error %lu)\n", path.c_str(),
                     static_cast<unsigned long>(GetLastError()));
    }
#else
    if (!dlopen(path.c_str(), RTLD_NOW | RTLD_GLOBAL)) {
        const char* why = dlerror();
        std::fprintf(stderr, "operandi-hydra: can't load %s: %s\n", path.c_str(), why ? why : "");
    }
#endif
}

// Environment defaults for renderers other kits add, set only when the
// user hasn't set them. Arnold 7.5.4.2 crashed inside its usage
// analytics (ADP) in AiRenderBegin on Windows, so ADP is off; CER is
// Arnold's crash reporter, off so a crash never sends a report home.
struct EnvDefault {
    const char* name;
    const char* value;
};
constexpr EnvDefault kRendererEnvDefaults[] = {
    {"ARNOLD_ADP_DISABLE", "1"},
    {"ARNOLD_CER_ENABLED", "0"},
};

// Set `name` to `value` unless the environment already has it.
void set_env_default(const char* name, const char* value) {
    if (std::getenv(name)) return;
#ifdef _WIN32
    _putenv_s(name, value);
#else
    setenv(name, value, 0);
#endif
}

}  // namespace

std::string kit_dir(const std::string& exe) {
    if (const char* dir = std::getenv("OPERANDI_KIT_DIR"); dir && *dir) return dir;
    // <kit>/bin/<platform>/operandi-hydra
    return executable_path(exe).parent_path().parent_path().parent_path().string();
}

void setup_plugins(const std::string& exe) {
    // Before any renderer library or plug-in loads and reads them.
    for (const EnvDefault& e : kRendererEnvDefaults) set_env_default(e.name, e.value);
    const fs::path kit = kit_dir(exe);
    // MaterialX's standard library (node definitions Storm compiles
    // MaterialX materials with). Must be set before OpenUSD reads it.
    const fs::path mtlx = kit / "materialx" / "libraries";
    if (!std::getenv("PXR_MTLX_STDLIB_SEARCH_PATHS") && fs::is_directory(mtlx)) {
#ifdef _WIN32
        _putenv_s("PXR_MTLX_STDLIB_SEARCH_PATHS", mtlx.string().c_str());
#else
        setenv("PXR_MTLX_STDLIB_SEARCH_PATHS", mtlx.c_str(), 1);
#endif
    }
    std::vector<std::string> folders;
    // Storm, Hio's image plugins and the shader registries.
    if (fs::is_directory(kit / "usd-plugins")) folders.push_back((kit / "usd-plugins").string());
    // Inside Operandi.app the app's own OpenUSD descriptions are in
    // Contents/Resources/usd, two folders above the kit.
    const fs::path app_usd = kit.parent_path().parent_path() / "usd";
    if (fs::is_regular_file(app_usd / "plugInfo.json")) folders.push_back(app_usd.string());
    // A standalone kit carries them in lib/usd (found by libusd_ms
    // itself; registering twice is harmless).
    if (fs::is_regular_file(kit / "lib" / "usd" / "plugInfo.json")) {
        folders.push_back((kit / "lib" / "usd").string());
    }
    // On Windows the DLLs sit beside the helper, and their usd/ with them.
    const fs::path beside = executable_path(exe).parent_path() / "usd";
    if (fs::is_regular_file(beside / "plugInfo.json")) folders.push_back(beside.string());
    for (const std::string& library : env_list("OPERANDI_HYDRA_LIBRARIES")) preload_library(library);
    for (const std::string& folder : env_list("OPERANDI_HYDRA_PLUGIN_PATHS")) {
        if (fs::is_directory(fs::u8path(folder))) folders.push_back(folder);
    }
    if (!folders.empty()) PlugRegistry::GetInstance().RegisterPlugins(folders);
}

}  // namespace operandi_hydra

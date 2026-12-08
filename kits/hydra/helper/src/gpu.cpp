// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// The graphics device Hydra draws with. On the Mac that is Metal, which
// needs nothing set up first. Elsewhere OpenUSD's default is OpenGL
// (HgiGL), which draws into whatever OpenGL context is current on the
// calling thread, so the helper makes one first: on Linux a headless EGL
// context (Mesa's "surfaceless" platform, so no window, X server or
// Wayland compositor is needed; just read/write access to a render node,
// /dev/dri/renderD*, which members of the `render` group have).
//
// libEGL is opened at run time with dlopen rather than linked, so the
// helper builds without EGL's development headers and still starts (and
// says why it can't draw) on a machine without EGL.
//
// On Windows the context is WGL's, on a hidden window that is never shown
// (WGL has no window-free context). When OpenGL 4.5 can't start there (no
// vendor OpenGL driver, e.g. Microsoft's basic display adapter or a remote
// session without the GPU), the helper tries Vulkan (HgiVulkan) instead.
#include "helper.h"

#include <pxr/imaging/hgi/hgi.h>
#include <pxr/imaging/hgi/tokens.h>

#if defined(__linux__)
#include <dlfcn.h>
#endif

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
// Only the types: the Vulkan loader is opened at run time.
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#endif

#include <cstdint>
#include <string>

PXR_NAMESPACE_USING_DIRECTIVE

namespace operandi_hydra {

namespace {

#if defined(__linux__)
// The few EGL types and values used here (EGL 1.5 and the
// EGL_MESA_platform_surfaceless / EGL_KHR_create_context extensions),
// declared locally so no EGL headers are needed to build.
using EGLDisplay = void*;
using EGLConfig = void*;
using EGLContext = void*;
using EGLSurface = void*;
using EGLint = int32_t;
using EGLBoolean = unsigned int;
using EGLenum = unsigned int;

constexpr EGLint EGL_NONE = 0x3038;
constexpr EGLint EGL_SURFACE_TYPE = 0x3033;
constexpr EGLint EGL_RENDERABLE_TYPE = 0x3040;
constexpr EGLint EGL_OPENGL_BIT = 0x0008;
constexpr EGLint EGL_PBUFFER_BIT = 0x0001;
constexpr EGLint EGL_WIDTH = 0x3057;
constexpr EGLint EGL_HEIGHT = 0x3056;
constexpr EGLenum EGL_OPENGL_API = 0x30A2;
constexpr EGLint EGL_CONTEXT_MAJOR_VERSION = 0x3098;
constexpr EGLint EGL_CONTEXT_MINOR_VERSION = 0x30FB;
constexpr EGLint EGL_CONTEXT_OPENGL_PROFILE_MASK = 0x30FD;
constexpr EGLint EGL_CONTEXT_OPENGL_COMPATIBILITY_PROFILE_BIT = 0x00000002;
constexpr EGLenum EGL_PLATFORM_SURFACELESS_MESA = 0x31DD;
constexpr EGLenum EGL_PLATFORM_DEVICE_EXT = 0x313F;
EGLDisplay const EGL_NO_DISPLAY = nullptr;
EGLContext const EGL_NO_CONTEXT = nullptr;
EGLSurface const EGL_NO_SURFACE = nullptr;

struct Egl {
    EGLDisplay (*GetPlatformDisplay)(EGLenum, void*, const intptr_t*) = nullptr;
    EGLDisplay (*GetDisplay)(void*) = nullptr;
    EGLBoolean (*Initialize)(EGLDisplay, EGLint*, EGLint*) = nullptr;
    EGLBoolean (*BindAPI)(EGLenum) = nullptr;
    EGLBoolean (*ChooseConfig)(EGLDisplay, const EGLint*, EGLConfig*, EGLint, EGLint*) = nullptr;
    EGLContext (*CreateContext)(EGLDisplay, EGLConfig, EGLContext, const EGLint*) = nullptr;
    EGLBoolean (*MakeCurrent)(EGLDisplay, EGLSurface, EGLSurface, EGLContext) = nullptr;
    EGLSurface (*CreatePbufferSurface)(EGLDisplay, EGLConfig, const EGLint*) = nullptr;
    EGLint (*GetError)() = nullptr;
};

template <typename F>
bool load(void* lib, const char* name, F* out) {
    *out = reinterpret_cast<F>(dlsym(lib, name));
    return *out != nullptr;
}

std::string hex(EGLint code) {
    char text[16];
    snprintf(text, sizeof text, "0x%04X", unsigned(code));
    return text;
}

// Make a headless OpenGL 4.5 compatibility context current on this
// thread (Storm's OpenGL path needs 4.5; usdview uses the compatibility
// profile too). The context lives as long as the process.
bool make_headless_gl_context(std::string* error) {
    void* lib = dlopen("libEGL.so.1", RTLD_NOW | RTLD_LOCAL);
    if (!lib) {
        *error = "OpenGL can't start: libEGL.so.1 isn't installed (Mesa's EGL, e.g. the "
                 "libegl1 package)";
        return false;
    }
    Egl egl;
    if (!load(lib, "eglGetDisplay", &egl.GetDisplay) ||
        !load(lib, "eglInitialize", &egl.Initialize) || !load(lib, "eglBindAPI", &egl.BindAPI) ||
        !load(lib, "eglChooseConfig", &egl.ChooseConfig) ||
        !load(lib, "eglCreateContext", &egl.CreateContext) ||
        !load(lib, "eglMakeCurrent", &egl.MakeCurrent) ||
        !load(lib, "eglCreatePbufferSurface", &egl.CreatePbufferSurface) ||
        !load(lib, "eglGetError", &egl.GetError)) {
        *error = "OpenGL can't start: libEGL.so.1 lacks the EGL 1.4 calls";
        return false;
    }
    load(lib, "eglGetPlatformDisplay", &egl.GetPlatformDisplay);

    // Surfaceless first (Mesa: a GPU without a window system); then the
    // first EGL device (NVIDIA's driver); then the default display, which
    // needs a running X server or Wayland compositor.
    EGLDisplay display = EGL_NO_DISPLAY;
    EGLint major = 0;
    EGLint minor = 0;
    auto try_display = [&](EGLDisplay d) {
        if (d != EGL_NO_DISPLAY && egl.Initialize(d, &major, &minor)) display = d;
    };
    if (egl.GetPlatformDisplay) {
        try_display(egl.GetPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA, nullptr, nullptr));
        if (display == EGL_NO_DISPLAY) {
            using QueryDevices = EGLBoolean (*)(EGLint, void**, EGLint*);
            QueryDevices query = nullptr;
            void* devices[8] = {};
            EGLint count = 0;
            if (load(lib, "eglQueryDevicesEXT", &query) && query(8, devices, &count) &&
                count > 0) {
                try_display(egl.GetPlatformDisplay(EGL_PLATFORM_DEVICE_EXT, devices[0], nullptr));
            }
        }
    }
    if (display == EGL_NO_DISPLAY) try_display(egl.GetDisplay(nullptr));
    if (display == EGL_NO_DISPLAY) {
        *error = "OpenGL can't start: no EGL display (" + hex(egl.GetError()) +
                 "). Is this user in the `render` group (access to /dev/dri/renderD*)?";
        return false;
    }
    if (!egl.BindAPI(EGL_OPENGL_API)) {
        *error = "OpenGL can't start: this EGL has no desktop OpenGL (" + hex(egl.GetError()) +
                 ")";
        return false;
    }
    // Hydra draws into its own framebuffers, but a few of Storm's passes
    // touch the default framebuffer too, which is incomplete (a GL error)
    // without a surface: a 1x1 off-screen surface stands in for a window.
    const EGLint config_attributes[] = {EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT, EGL_SURFACE_TYPE,
                                        EGL_PBUFFER_BIT, EGL_NONE};
    EGLConfig config = nullptr;
    EGLint configs = 0;
    if (!egl.ChooseConfig(display, config_attributes, &config, 1, &configs) || configs < 1) {
        const EGLint any[] = {EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT, EGL_NONE};
        if (!egl.ChooseConfig(display, any, &config, 1, &configs) || configs < 1) {
            config = nullptr;  // EGL_KHR_no_config_context
        }
    }
    const EGLint context_attributes[] = {
        EGL_CONTEXT_MAJOR_VERSION, 4, EGL_CONTEXT_MINOR_VERSION, 5,
        EGL_CONTEXT_OPENGL_PROFILE_MASK, EGL_CONTEXT_OPENGL_COMPATIBILITY_PROFILE_BIT,
        EGL_NONE};
    EGLContext context = egl.CreateContext(display, config, EGL_NO_CONTEXT, context_attributes);
    if (context == EGL_NO_CONTEXT) {
        *error = "OpenGL can't start: this graphics driver has no OpenGL 4.5 (" +
                 hex(egl.GetError()) + ")";
        return false;
    }
    EGLSurface surface = EGL_NO_SURFACE;
    if (config) {
        const EGLint size[] = {EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE};
        surface = egl.CreatePbufferSurface(display, config, size);
    }
    if (!egl.MakeCurrent(display, surface, surface, context)) {
        *error = "OpenGL can't start: a context without a window isn't supported here (" +
                 hex(egl.GetError()) + ")";
        return false;
    }
    return true;
}
#endif

#if defined(_WIN32)
// WGL_ARB_create_context and WGL_ARB_create_context_profile values.
constexpr int WGL_CONTEXT_MAJOR_VERSION_ARB = 0x2091;
constexpr int WGL_CONTEXT_MINOR_VERSION_ARB = 0x2092;
constexpr int WGL_CONTEXT_PROFILE_MASK_ARB = 0x9126;
constexpr int WGL_CONTEXT_COMPATIBILITY_PROFILE_BIT_ARB = 0x00000002;
using CreateContextAttribs = HGLRC(WINAPI*)(HDC, HGLRC, const int*);

std::string error_code() {
    return "error " + std::to_string(unsigned(GetLastError()));
}

// Make an OpenGL 4.5 compatibility context current on this thread, on a
// hidden 1x1 window (Hydra draws into its own framebuffers; the window's
// default framebuffer only stands in, as the EGL surface does on Linux).
// The window and context live as long as the process.
bool make_hidden_window_gl_context(std::string* error) {
    const HINSTANCE instance = GetModuleHandleW(nullptr);
    WNDCLASSW wc = {};
    wc.style = CS_OWNDC;
    wc.lpfnWndProc = DefWindowProcW;
    wc.hInstance = instance;
    wc.lpszClassName = L"OperandiHydraGL";
    if (!RegisterClassW(&wc) && GetLastError() != ERROR_CLASS_ALREADY_EXISTS) {
        *error = "OpenGL can't start: no window class (" + error_code() + ")";
        return false;
    }
    // Never shown: WS_POPUP without WS_VISIBLE.
    HWND window = CreateWindowExW(0, wc.lpszClassName, L"operandi-hydra", WS_POPUP, 0, 0, 1, 1,
                                  nullptr, nullptr, instance, nullptr);
    if (!window) {
        *error = "OpenGL can't start: no hidden window (" + error_code() + ")";
        return false;
    }
    HDC dc = GetDC(window);
    PIXELFORMATDESCRIPTOR pfd = {};
    pfd.nSize = sizeof pfd;
    pfd.nVersion = 1;
    pfd.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    pfd.iPixelType = PFD_TYPE_RGBA;
    pfd.cColorBits = 32;
    pfd.cDepthBits = 24;
    pfd.cStencilBits = 8;
    pfd.iLayerType = PFD_MAIN_PLANE;
    const int format = ChoosePixelFormat(dc, &pfd);
    if (!format || !SetPixelFormat(dc, format, &pfd)) {
        *error = "OpenGL can't start: no OpenGL pixel format (" + error_code() + ")";
        return false;
    }
    // A plain context first: wglCreateContextAttribsARB, which asks for a
    // version, is only reachable through a current context.
    HGLRC legacy = wglCreateContext(dc);
    if (!legacy || !wglMakeCurrent(dc, legacy)) {
        *error = "OpenGL can't start: no OpenGL context (" + error_code() + ")";
        return false;
    }
    const auto create = reinterpret_cast<CreateContextAttribs>(
        reinterpret_cast<void*>(wglGetProcAddress("wglCreateContextAttribsARB")));
    if (!create) {
        wglMakeCurrent(nullptr, nullptr);
        wglDeleteContext(legacy);
        *error = "OpenGL can't start: this graphics driver has no modern OpenGL (Microsoft's "
                 "basic display driver, or a session without the graphics card?)";
        return false;
    }
    const int attributes[] = {WGL_CONTEXT_MAJOR_VERSION_ARB, 4, WGL_CONTEXT_MINOR_VERSION_ARB, 5,
                              WGL_CONTEXT_PROFILE_MASK_ARB,
                              WGL_CONTEXT_COMPATIBILITY_PROFILE_BIT_ARB, 0};
    HGLRC context = create(dc, nullptr, attributes);
    wglMakeCurrent(nullptr, nullptr);
    wglDeleteContext(legacy);
    if (!context) {
        *error = "OpenGL can't start: this graphics driver has no OpenGL 4.5";
        return false;
    }
    if (!wglMakeCurrent(dc, context)) {
        *error = "OpenGL can't start: the OpenGL 4.5 context won't start (" + error_code() + ")";
        return false;
    }
    return true;
}

// Whether a Vulkan driver with a graphics card is installed. Asked before
// HgiVulkan starts: without one, HgiVulkan fails its own checks and goes
// on with a broken device (it crashes rather than saying so).
bool vulkan_has_a_device() {
    HMODULE loader = LoadLibraryW(L"vulkan-1.dll");
    if (!loader) return false;
    const auto get = reinterpret_cast<PFN_vkGetInstanceProcAddr>(
        reinterpret_cast<void*>(GetProcAddress(loader, "vkGetInstanceProcAddr")));
    const auto create = get ? reinterpret_cast<PFN_vkCreateInstance>(
                                  get(nullptr, "vkCreateInstance"))
                            : nullptr;
    if (!create) return false;
    VkApplicationInfo app = {};
    app.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO;
    app.apiVersion = VK_API_VERSION_1_2;
    VkInstanceCreateInfo info = {};
    info.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO;
    info.pApplicationInfo = &app;
    VkInstance instance = VK_NULL_HANDLE;
    if (create(&info, nullptr, &instance) != VK_SUCCESS) return false;
    const auto enumerate = reinterpret_cast<PFN_vkEnumeratePhysicalDevices>(
        get(instance, "vkEnumeratePhysicalDevices"));
    const auto destroy =
        reinterpret_cast<PFN_vkDestroyInstance>(get(instance, "vkDestroyInstance"));
    uint32_t devices = 0;
    const bool any = enumerate && enumerate(instance, &devices, nullptr) == VK_SUCCESS &&
                     devices > 0;
    if (destroy) destroy(instance, nullptr);
    return any;
}
#endif

}  // namespace

HgiUniquePtr make_hgi(std::string* error) {
#if defined(__linux__)
    // One context per process, made on the first call's thread (the
    // helper draws on one thread).
    static std::string gl_error;
    static const bool gl = make_headless_gl_context(&gl_error);
    if (!gl) {
        *error = gl_error;
        return nullptr;
    }
#elif defined(_WIN32)
    // OpenGL first (as usdview); Vulkan only when OpenGL can't start.
    static std::string gl_error;
    static const bool gl = make_hidden_window_gl_context(&gl_error);
    if (!gl) {
        if (vulkan_has_a_device()) {
            HgiUniquePtr vulkan = Hgi::CreateNamedHgi(HgiTokens->Vulkan);
            if (vulkan && vulkan->IsBackendSupported()) return vulkan;
        }
        *error = gl_error + ". Vulkan can't start either (no Vulkan graphics driver).";
        return nullptr;
    }
#endif
    HgiUniquePtr hgi = Hgi::CreatePlatformDefaultHgi();
    if (!hgi || !hgi->IsBackendSupported()) {
        *error = "This computer's graphics card can't run Hydra (no supported Hgi backend)";
        return nullptr;
    }
    return hgi;
}

}  // namespace operandi_hydra

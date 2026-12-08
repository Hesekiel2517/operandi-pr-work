# Hydra renderer kit

Operandi's bundled renderer kit for Hydra, OpenUSD's renderer interface.
Its helper, `operandi-hydra`, renders with **Storm** (OpenUSD's own fast
Hydra renderer) without a window: on the Mac through Metal, on Linux
(x86_64) through OpenGL in a headless EGL context, on Windows (x64)
through OpenGL on a hidden window, or Vulkan when OpenGL 4.5 can't start
(`src/gpu.cpp`); and with
any other Hydra render delegate whose plug-in is installed on its plugin
path (`usd-plugins/`): `operandi-hydra list` names them, with their
settings and outputs, and Operandi offers one Renderer entry each.

- `helper/`: the helper, C++ against OpenUSD from Blender's library pack.
  Apache-2.0 (`LICENSE`), a separate program from Operandi (GPL v3). It
  must never include code from `crates/operandi-usd/bridge`.
- `scripts/build-hydra-helper.sh` builds it and lays the kit out in
  `development/hydra/kit/hydra`; `scripts/test-hydra-helper.sh` is its
  smoke test. On Linux it needs `cmake`, a C++17 compiler and `patchelf`,
  and the kit carries its own `lib/` (libusd_ms and what it loads, from
  the pack).
- On Windows run it from Git Bash with Visual Studio 2022's C++ build
  tools installed (it finds their CMake itself). The helper is
  `bin/windows-x86_64/operandi-hydra.exe`, with `usd_ms.dll` and every
  DLL it loads (MaterialX, OpenImageIO, TBB, Python's...) beside it,
  gathered from the pack by `scripts/gather-cycles-libs.py`, and
  OpenUSD's plugin descriptions in `usd/` there. Storm needs a graphics
  driver with OpenGL 4.5 or Vulkan: Microsoft's basic display adapter
  (a VM without GPU drivers) has neither, and the helper says so.
- Testing tip (Windows VM without a GPU): Mesa's software OpenGL
  (mesa-dist-win, MIT) lets Storm draw on the CPU. Copy its x64
  `opengl32.dll` and `libgallium_wgl.dll` beside the helper in the
  git-ignored `development/hydra/kit/hydra/bin/windows-x86_64/` (a rebuild
  of the kit removes them) and set `GALLIUM_DRIVER=llvmpipe`. Testing
  only: never commit or ship them.
- The Windows release and test zip carry the kit in `kits/hydra` beside
  `Operandi.exe`, and the Linux AppImage in `usr/lib/operandi/kits/hydra`
  (`scripts/build-release.sh`; the app looks there).
- Running Operandi from a Linux or Windows checkout: point Operandi at the built kit with
  `OPERANDI_BUNDLED_KITS=development/hydra/kit` (the folder that holds
  `hydra/`), e.g. `OPERANDI_BUNDLED_KITS=$PWD/development/hydra/kit cargo
  run --profile qa -p operandi-app`.

```
operandi-hydra usd <file.usd> <out.exr|out.png> [--width W] [--height H] [--camera /Path]
                   [--set key=value ...]   (a render delegate setting, e.g. nsi:global:shadingsamples=32)
operandi-hydra stats <image>
operandi-hydra list
operandi-hydra render <snapshot folder> <output folder>   (helper protocol 2)
```

The plan this follows is "Hydra in Operandi: plan v2" (steps H0 to H6).

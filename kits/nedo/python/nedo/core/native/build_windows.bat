@echo off
rem Rebuild the NeDO kernel for Windows (the kit already ships prebuilt DLLs).
rem Needs MinGW-w64 gcc (e.g. from https://winlibs.com) on PATH.
cd /d "%~dp0"
gcc -O3 -ffast-math -fopenmp -shared -static nedo_core.c -o libnedo_core_amd64.dll
gcc -O3 -ffast-math -fopenmp -march=x86-64-v3 -shared -static nedo_core.c -o libnedo_core_amd64_avx2.dll
echo Done.

"""ctypes bridge to optional compiled libnedo_core shared library with automatic NumPy fallback."""
from __future__ import annotations

import ctypes
from pathlib import Path
import platform
import subprocess

import numpy as np

from .collision import ContactPairs, ContactSnapshot
from .network import History, LearnedOptimizer, MeshGraph


_C_F32_P = ctypes.POINTER(ctypes.c_float)
_C_I32_P = ctypes.POINTER(ctypes.c_int32)
_C_I64_P = ctypes.POINTER(ctypes.c_int64)
_C_U8_P = ctypes.POINTER(ctypes.c_uint8)


def native_lib_path() -> Path:
    sys_name = platform.system()
    if sys_name == "Darwin":
        ext = "dylib"
    elif sys_name == "Windows":
        ext = "dll"
    else:
        ext = "so"
    arch = platform.machine().lower()
    if arch == "amd64":
        arch = "x86_64"
    if arch == "arm64":
        arch = "aarch64"
    # Changed for Operandi: a built library sits in the kit's
    # bin/<os>-<arch>/ (scripts/build-nedo-kit.sh); next to the source
    # when it was compiled on this computer.
    kit_bin = Path(__file__).resolve().parents[3] / "bin" / f"{_os_tag(sys_name)}-{arch}"
    base = kit_bin if kit_bin.is_dir() else Path(__file__).resolve().parent / "native"
    if sys_name == "Windows" and _cpu_has_avx2():
        fast = base / f"libnedo_core_{arch}_avx2.{ext}"
        if fast.exists():
            return fast
    return base / f"libnedo_core_{arch}.{ext}"


def _os_tag(sys_name: str) -> str:
    return {"Darwin": "macos", "Windows": "windows"}.get(sys_name, "linux")


def _cpu_has_avx2() -> bool:
    """Windows: PF_AVX2_INSTRUCTIONS_AVAILABLE (40) via IsProcessorFeaturePresent."""
    try:
        return bool(ctypes.windll.kernel32.IsProcessorFeaturePresent(40))
    except Exception:
        return False


def _build_commands(src: Path, dst: Path) -> list:
    """Compiler command lines to try, best first."""
    sys_name = platform.system()
    s, d = str(src), str(dst)
    if sys_name == "Darwin":
        # Accelerate BLAS + GCD threads (no OpenMP needed on macOS)
        return [["clang", "-O3", "-ffast-math", "-fblocks", "-shared", "-fPIC", s, "-o", d,
                 "-framework", "Accelerate", "-lm"]]
    if sys_name == "Linux":
        return [["cc", "-O3", "-ffast-math", "-fopenmp", "-shared", "-fPIC", s, "-o", d, "-lm"],
                ["cc", "-O3", "-ffast-math", "-shared", "-fPIC", s, "-o", d, "-lm"]]
    if sys_name == "Windows":
        return [["gcc", "-O3", "-ffast-math", "-fopenmp", "-shared", "-static", s, "-o", d],
                ["clang", "-O3", "-ffast-math", "-fopenmp", "-shared", s, "-o", d],
                ["clang", "-O3", "-ffast-math", "-shared", s, "-o", d]]
    return []


def compile_native_library() -> tuple[bool, str]:
    """Compile nedo_core.c into a platform shared library. Returns (success, message)."""
    src = Path(__file__).resolve().parent / "native" / "nedo_core.c"
    dst = native_lib_path()
    if not src.exists():
        return False, f"Source not found: {src}"
    cmds = _build_commands(src, dst)
    if not cmds:
        return False, f"Unsupported platform: {platform.system()}"
    errors = []
    for cmd in cmds:
        try:
            res = subprocess.run(cmd, capture_output=True, text=True, check=False)
        except FileNotFoundError:
            errors.append(f"{cmd[0]}: not found")
            continue
        except Exception as exc:
            errors.append(str(exc))
            continue
        if res.returncode == 0 and dst.exists():
            global _CACHED_BACKEND, _TRIED_LOAD
            _CACHED_BACKEND = None
            _TRIED_LOAD = False
            return True, f"Built {dst.name} ({' '.join(cmd[:4])} ...)"
        errors.append(f"{cmd[0]} failed: {res.stderr.strip()[:300]}")
    return False, "No C compiler worked; using the NumPy fallback. " + " | ".join(errors)


class NativeBackend:
    def __init__(self, lib_path: Path):
        self.lib = ctypes.CDLL(str(lib_path))
        self.lib_path = lib_path

        self.lib.nedo_backend_info.restype = ctypes.c_char_p
        self._weight_ptrs: dict = {}
        self.can_set_threads = hasattr(self.lib, "nedo_set_num_threads")
        self.can_query_tris = hasattr(self.lib, "nedo_grid_build")
        self.can_query2 = False
        if self.can_query_tris:
            self.lib.nedo_grid_build.restype = ctypes.c_void_p
            self.lib.nedo_grid_build.argtypes = [ctypes.c_int, _C_F32_P, ctypes.c_int, _C_I32_P, ctypes.c_float, ctypes.c_float]
            self.can_query2 = hasattr(self.lib, "nedo_grid_query2")
            if self.can_query2:
                self.lib.nedo_grid_query2.restype = ctypes.c_int
                self.lib.nedo_grid_query2.argtypes = [ctypes.c_void_p, ctypes.c_int, _C_F32_P, ctypes.c_float,
                                                      ctypes.c_float, _C_F32_P, _C_I32_P, _C_F32_P]
            self.lib.nedo_grid_query.restype = ctypes.c_int
            self.lib.nedo_grid_query.argtypes = [ctypes.c_void_p, ctypes.c_int, _C_F32_P, ctypes.c_float,
                                                 _C_F32_P, _C_F32_P, _C_I32_P, _C_F32_P]
            self.lib.nedo_grid_free.argtypes = [ctypes.c_void_p]
        if hasattr(self.lib, "nedo_closest_tris"):
            self.lib.nedo_closest_tris.restype = ctypes.c_int
            self.lib.nedo_closest_tris.argtypes = [
                ctypes.c_int, _C_F32_P, ctypes.c_int, _C_F32_P, ctypes.c_int, _C_I32_P,
                ctypes.c_float, ctypes.c_float, _C_F32_P, _C_F32_P, _C_I32_P, _C_F32_P]
        if self.can_set_threads:
            self.lib.nedo_set_num_threads.argtypes = [ctypes.c_int]
            self.lib.nedo_get_num_threads.restype = ctypes.c_int
        self.name = self.lib.nedo_backend_info().decode("utf-8", errors="replace")

        self.lib.nedo_vertex_grad.argtypes = [
            ctypes.c_int, _C_F32_P, _C_F32_P, _C_F32_P, _C_F32_P,
            ctypes.c_float, _C_F32_P, _C_F32_P,
            ctypes.c_int, _C_F32_P, _C_F32_P, _C_F32_P,
            ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
            _C_F32_P,
        ]
        self.lib.nedo_vertex_grad.restype = None

        self.lib.nedo_cloth_elasticity_grad.argtypes = [
            _C_F32_P, ctypes.c_int, _C_I32_P, _C_F32_P, _C_F32_P,
            ctypes.c_int, _C_I32_P, _C_F32_P,
            ctypes.c_float, ctypes.c_float, ctypes.c_float,
            _C_F32_P,
        ]
        self.lib.nedo_cloth_elasticity_grad.restype = None

        self.lib.nedo_tet_elasticity_grad.argtypes = [
            _C_F32_P, ctypes.c_int, _C_I32_P, _C_F32_P, _C_F32_P,
            ctypes.c_float, ctypes.c_float, _C_F32_P,
        ]
        self.lib.nedo_tet_elasticity_grad.restype = None

        self.lib.nedo_detect_self_contacts.argtypes = [
            ctypes.c_int, _C_F32_P,
            ctypes.c_int, _C_I32_P,
            ctypes.c_int, _C_I32_P,
            ctypes.c_int, _C_I64_P,
            ctypes.c_int, _C_I64_P,
            ctypes.c_float, ctypes.c_int,
            _C_I32_P, _C_I32_P, _C_I32_P, _C_I32_P, _C_I32_P,
        ]
        self.lib.nedo_detect_self_contacts.restype = None

        self.lib.nedo_cloth_contact_grad.argtypes = [
            _C_F32_P, _C_F32_P, _C_I32_P, _C_I32_P,
            ctypes.c_int, _C_I32_P, _C_I32_P,
            ctypes.c_int, _C_I32_P, _C_I32_P,
            ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float,
            ctypes.c_float, ctypes.c_float, _C_F32_P,
        ]
        self.lib.nedo_cloth_contact_grad.restype = None

        self.lib.nedo_dat_project.argtypes = [
            ctypes.c_int, _C_F32_P, _C_F32_P, _C_F32_P, _C_I32_P, _C_I32_P,
            ctypes.c_int, _C_I32_P, _C_I32_P,
            ctypes.c_int, _C_I32_P, _C_I32_P,
            ctypes.c_float, ctypes.c_float, _C_F32_P,
        ]
        self.lib.nedo_dat_project.restype = ctypes.c_int

        self.lib.nedo_network_forward_d1.argtypes = [
            ctypes.c_int, ctypes.c_int,
            _C_F32_P, _C_F32_P, _C_F32_P, _C_F32_P, _C_U8_P,
            _C_I32_P, _C_I32_P,
            *([_C_F32_P] * 24),
            _C_F32_P, _C_F32_P, _C_F32_P,
        ]
        self.lib.nedo_network_forward_d1.restype = ctypes.c_int

        # Reusable contact candidate buffers
        self._max_pairs = 65536
        self._vt_v_buf = np.empty(self._max_pairs, dtype=np.int32)
        self._vt_f_buf = np.empty(self._max_pairs, dtype=np.int32)
        self._ee_a_buf = np.empty(self._max_pairs, dtype=np.int32)
        self._ee_b_buf = np.empty(self._max_pairs, dtype=np.int32)
        self._counts_buf = np.zeros(2, dtype=np.int32)

    @staticmethod
    def _f32(arr: np.ndarray | None) -> ctypes.POINTER(ctypes.c_float):
        if arr is None or arr.size == 0:
            return ctypes.cast(0, _C_F32_P)
        return arr.ctypes.data_as(_C_F32_P)

    @staticmethod
    def _i32(arr: np.ndarray | None) -> ctypes.POINTER(ctypes.c_int32):
        if arr is None or arr.size == 0:
            return ctypes.cast(0, _C_I32_P)
        return arr.ctypes.data_as(_C_I32_P)

    @staticmethod
    def _i64(arr: np.ndarray | None) -> ctypes.POINTER(ctypes.c_int64):
        if arr is None or arr.size == 0:
            return ctypes.cast(0, _C_I64_P)
        return arr.ctypes.data_as(_C_I64_P)

    def closest_tris(self, pts, verts, tris, radius, cell):
        """Native collider query: (hit, closest, face_normal, face_idx, dist) like TriSoup.closest."""
        pts = np.ascontiguousarray(pts, dtype=np.float32)
        verts = np.ascontiguousarray(verts, dtype=np.float32)
        tris = np.ascontiguousarray(tris, dtype=np.int32)
        n = len(pts)
        cp = np.zeros((n, 3), np.float32)
        fn = np.zeros((n, 3), np.float32)
        fi = np.empty(n, np.int32)
        d = np.empty(n, np.float32)
        rc = self.lib.nedo_closest_tris(n, self._f32(pts), len(verts), self._f32(verts), len(tris), self._i32(tris),
                                        float(radius), float(cell), self._f32(cp), self._f32(fn), self._i32(fi), self._f32(d))
        if rc < 0:
            raise MemoryError("nedo_closest_tris failed")
        return fi >= 0, cp, fn, fi.astype(np.int64), d

    def grid(self, verts, tris, radius, cell):
        return NativeTriGrid(self, verts, tris, radius, cell)

    def set_threads(self, n: int) -> None:
        if self.can_set_threads:
            self.lib.nedo_set_num_threads(int(n))

    def get_threads(self) -> int:
        return int(self.lib.nedo_get_num_threads()) if self.can_set_threads else 0

    def supports_network(self, net: LearnedOptimizer) -> bool:
        return net.depth == 1

    def vertex_gradient(
        self,
        x: np.ndarray,
        inertial: np.ndarray,
        current: np.ndarray,
        mass: np.ndarray,
        dt: float,
        gravity_vec: np.ndarray,
        wind_force: np.ndarray | None,
        body_points: np.ndarray | None,
        body_disp: np.ndarray | None,
        body_normals: np.ndarray | None,
        body_radius: float,
        body_stiffness: float,
        friction: float,
        friction_eps: float,
        out_grad: np.ndarray,
    ) -> None:
        if body_points is not None and body_points.size > 0:
            if body_points.ndim == 2:
                bp = np.ascontiguousarray(body_points[:, None, :], dtype=np.float32)
                bd = np.ascontiguousarray(body_disp[:, None, :], dtype=np.float32)
                bn = np.ascontiguousarray(body_normals[:, None, :], dtype=np.float32)
                k = 1
            else:
                bp = np.ascontiguousarray(body_points, dtype=np.float32)
                bd = np.ascontiguousarray(body_disp, dtype=np.float32)
                bn = np.ascontiguousarray(body_normals, dtype=np.float32)
                k = bp.shape[1]
        else:
            bp = bd = bn = None
            k = 0
        self.lib.nedo_vertex_grad(
            len(x), self._f32(x), self._f32(inertial), self._f32(current), self._f32(mass),
            float(dt), self._f32(gravity_vec), self._f32(wind_force),
            k, self._f32(bp), self._f32(bd), self._f32(bn),
            float(body_radius), float(body_stiffness), float(friction), float(friction_eps),
            self._f32(out_grad),
        )

    def cloth_elasticity_gradient(
        self,
        x: np.ndarray,
        faces: np.ndarray,
        dm_inv: np.ndarray,
        area: np.ndarray,
        hinges: np.ndarray,
        bending_weight: np.ndarray,
        mu: float,
        bulk: float,
        slope: float,
        grad: np.ndarray,
    ) -> None:
        self.lib.nedo_cloth_elasticity_grad(
            self._f32(x),
            len(faces), self._i32(faces), self._f32(dm_inv), self._f32(area),
            len(hinges), self._i32(hinges), self._f32(bending_weight),
            float(mu), float(bulk), float(slope), self._f32(grad),
        )

    def tet_gradient(
        self,
        x: np.ndarray,
        tets: np.ndarray,
        dm_inv: np.ndarray,
        volume: np.ndarray,
        mu: float,
        lam: float,
        grad: np.ndarray,
    ) -> None:
        self.lib.nedo_tet_elasticity_grad(
            self._f32(x), len(tets), self._i32(tets), self._f32(dm_inv), self._f32(volume),
            float(mu), float(lam), self._f32(grad),
        )

    def detect_self_contacts(
        self,
        positions: np.ndarray,
        faces: np.ndarray,
        edges: np.ndarray,
        vt_filter: np.ndarray,
        ee_filter: np.ndarray,
        query_radius: float,
    ) -> ContactPairs:
        while True:
            self.lib.nedo_detect_self_contacts(
                len(positions), self._f32(positions),
                len(faces), self._i32(faces),
                len(edges), self._i32(edges),
                len(vt_filter), self._i64(vt_filter),
                len(ee_filter), self._i64(ee_filter),
                float(query_radius), self._max_pairs,
                self._i32(self._vt_v_buf), self._i32(self._vt_f_buf),
                self._i32(self._ee_a_buf), self._i32(self._ee_b_buf),
                self._i32(self._counts_buf),
            )
            n_vt = int(self._counts_buf[0])
            n_ee = int(self._counts_buf[1])
            # a full buffer means pairs were dropped (and the cloth could pass through itself there):
            # grow it and detect again
            if max(n_vt, n_ee) < self._max_pairs or self._max_pairs >= (1 << 25):
                break
            self._max_pairs *= 4
            self._vt_v_buf = np.empty(self._max_pairs, dtype=np.int32)
            self._vt_f_buf = np.empty(self._max_pairs, dtype=np.int32)
            self._ee_a_buf = np.empty(self._max_pairs, dtype=np.int32)
            self._ee_b_buf = np.empty(self._max_pairs, dtype=np.int32)
        return ContactPairs(
            self._vt_v_buf[:n_vt].copy(),
            self._vt_f_buf[:n_vt].copy(),
            self._ee_a_buf[:n_ee].copy(),
            self._ee_b_buf[:n_ee].copy(),
        )

    def cloth_contact_gradient(
        self,
        x: np.ndarray,
        current: np.ndarray,
        faces: np.ndarray,
        edges: np.ndarray,
        pairs: ContactPairs,
        radius: float,
        stiffness: float,
        friction: float,
        friction_eps: float,
        dt: float,
        edge_eps: float,
        grad: np.ndarray,
    ) -> None:
        self.lib.nedo_cloth_contact_grad(
            self._f32(x), self._f32(current), self._i32(faces), self._i32(edges),
            len(pairs.vertex_ids), self._i32(pairs.vertex_ids), self._i32(pairs.face_ids),
            len(pairs.edge_a), self._i32(pairs.edge_a), self._i32(pairs.edge_b),
            float(radius), float(stiffness), float(friction), float(friction_eps),
            float(dt), float(edge_eps), self._f32(grad),
        )

    def dat_project(
        self,
        snapshot: ContactSnapshot,
        proposed: np.ndarray,
        current: np.ndarray,
        faces: np.ndarray,
        edges: np.ndarray,
        query_radius: float,
        gamma: float,
    ) -> tuple[np.ndarray, bool]:
        out = np.empty_like(current, dtype=np.float32)
        pairs = snapshot.contacts
        refresh = self.lib.nedo_dat_project(
            len(current),
            self._f32(snapshot.reference), self._f32(proposed), self._f32(current),
            self._i32(faces), self._i32(edges),
            len(pairs.vertex_ids), self._i32(pairs.vertex_ids), self._i32(pairs.face_ids),
            len(pairs.edge_a), self._i32(pairs.edge_a), self._i32(pairs.edge_b),
            float(query_radius), float(gamma), self._f32(out),
        )
        return out, bool(refresh)

    def network_forward(
        self,
        net: LearnedOptimizer,
        grad: np.ndarray,
        history: History,
        pinned: np.ndarray,
        graph: MeshGraph,
    ) -> tuple[np.ndarray, History]:
        n = len(grad)
        raw_grad = np.empty((n, 3), dtype=np.float32)
        update = np.empty((n, 3), dtype=np.float32)
        log_scale = np.empty((1, 3), dtype=np.float32)
        pin_u8 = np.ascontiguousarray(pinned, dtype=np.uint8)

        wp = self._weight_ptrs.get(id(net))
        if wp is None or wp[0] is not net:
            b0w = net.blocks[0]
            arrs = [net.enc_w0, net.enc_b0, net.enc_w2, net.enc_b2,
                    b0w["norm1_w"], b0w["norm1_b"], b0w["proj_w"], b0w["proj_b"],
                    b0w["norm2_w"], b0w["norm2_b"], b0w["mlp_w0"], b0w["mlp_b0"],
                    b0w["mlp_w2"], b0w["mlp_b2"], net.out_norm_w, net.out_norm_b,
                    net.dir_w0, net.dir_b0, net.dir_w2, net.dir_b2,
                    net.scl_w0, net.scl_b0, net.scl_w2, net.scl_b2]
            arrs = [np.ascontiguousarray(x, dtype=np.float32) for x in arrs]
            wp = (net, arrs, [self._f32(x) for x in arrs])
            self._weight_ptrs[id(net)] = wp
        rc = self.lib.nedo_network_forward_d1(
            n, net.width,
            self._f32(grad),
            self._f32(history.last_gradient),
            self._f32(history.last_update),
            self._f32(history.log_scale),
            pin_u8.ctypes.data_as(_C_U8_P),
            self._i32(graph.neighbors),
            self._i32(graph.row_ptr),
            *wp[2],
            self._f32(raw_grad),
            self._f32(update),
            self._f32(log_scale),
        )
        if rc != 0:
            return net.forward(grad, history, pinned, graph)
        return update, History(raw_grad, update, log_scale)


class NativeTriGrid:
    """Triangle grid kept in C memory; build once for static colliders, query every substep."""

    def __init__(self, nb: "NativeBackend", verts, tris, radius, cell):
        self.nb = nb
        v = np.ascontiguousarray(verts, dtype=np.float32)
        t = np.ascontiguousarray(tris, dtype=np.int32)
        self.radius = float(radius)
        self.h = nb.lib.nedo_grid_build(len(v), nb._f32(v), len(t), nb._i32(t), self.radius, float(cell))
        if not self.h:
            raise MemoryError("nedo_grid_build failed")

    def closest(self, pts, radius):
        nb = self.nb
        pts = np.ascontiguousarray(pts, dtype=np.float32)
        n = len(pts)
        cp = np.zeros((n, 3), np.float32)
        fn = np.zeros((n, 3), np.float32)
        fi = np.empty(n, np.int32)
        d = np.empty(n, np.float32)
        nb.lib.nedo_grid_query(self.h, n, nb._f32(pts), float(min(radius, self.radius)),
                               nb._f32(cp), nb._f32(fn), nb._i32(fi), nb._f32(d))
        return fi >= 0, cp, fn, fi.astype(np.int64), d

    def closest2(self, pts, radius, opp_cos=-0.3):
        """Two slots per point: closest triangle, and closest one facing against it (-1 = none)."""
        nb = self.nb
        pts = np.ascontiguousarray(pts, dtype=np.float32)
        n = len(pts)
        cp = np.zeros((n, 2, 3), np.float32)
        fi = np.empty((n, 2), np.int32)
        d = np.empty((n, 2), np.float32)
        nb.lib.nedo_grid_query2(self.h, n, nb._f32(pts), float(min(radius, self.radius)), float(opp_cos),
                                nb._f32(cp), nb._i32(fi), nb._f32(d))
        return fi, cp, d

    def __del__(self):
        try:
            if self.h:
                self.nb.lib.nedo_grid_free(self.h)
                self.h = None
        except Exception:
            pass


_CACHED_BACKEND: NativeBackend | None = None
_TRIED_LOAD = False


def get_native_backend(force_reload: bool = False) -> NativeBackend | None:
    global _CACHED_BACKEND, _TRIED_LOAD
    if _CACHED_BACKEND is not None and not force_reload:
        return _CACHED_BACKEND
    if _TRIED_LOAD and not force_reload:
        return None
    _TRIED_LOAD = True
    path = native_lib_path()
    if not path.exists() and platform.system() != "Windows":
        # macOS / Linux: no prebuilt library ships, build it once from nedo_core.c
        try:
            ok, msg = compile_native_library()
            print("[NeDO] " + msg)
        except Exception as exc:
            print("[NeDO] native build failed: %s" % exc)
        _TRIED_LOAD = True
    if not path.exists():
        return None
    try:
        _CACHED_BACKEND = NativeBackend(path)
        return _CACHED_BACKEND
    except Exception:
        return None

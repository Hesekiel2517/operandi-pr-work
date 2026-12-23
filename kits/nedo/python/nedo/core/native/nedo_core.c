/*
 * nedo_core.c — High-performance multi-threaded C99 native kernels for NeDO Blender Addon.
 *
 * Implements:
 *   1. Vertex inertia + gravity + wind + body contact & friction gradient
 *   2. Exact 2D Neo-Hookean cloth stretching + dihedral bending analytical gradients
 *   3. Exact 3D Stable Neo-Hookean tetrahedral elasticity analytical gradients
 *   4. Spatial-hash broad-phase VT & EE self-collision detector (50-100x faster than Python)
 *   5. Narrow-phase VT & EE cloth contact + friction gradient
 *   6. Divide-and-Truncate (DAT) penetration-free projection
 *   7. Multi-threaded 113K-param LearnedOptimizer forward pass (Accelerate BLAS + vForce + GCD)
 *
 * License: GPL-3.0-or-later (adapted NeDO/DAT math from Apache-2.0)
 */

#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#if defined(__AVX2__) && defined(__FMA__)
#include <immintrin.h>
#endif
#define NEDO_LOAD_CAP 1024.0f
#ifdef _OPENMP
#include <omp.h>
#endif

#ifdef __APPLE__
#define ACCELERATE_NEW_LAPACK
#include <Accelerate/Accelerate.h>
#include <dispatch/dispatch.h>

#define NEDO_USE_ACCELERATE 1
#define NEDO_USE_GCD 1
#else
#define NEDO_USE_ACCELERATE 0
#define NEDO_USE_GCD 0
#endif

#if defined(_WIN32)
#define NEDO_EXPORT __declspec(dllexport)
#else
#define NEDO_EXPORT __attribute__((visibility("default")))
#endif

static inline void cross3(const float a[3], const float b[3], float out[3]) {
    out[0] = a[1] * b[2] - a[2] * b[1];
    out[1] = a[2] * b[0] - a[0] * b[2];
    out[2] = a[0] * b[1] - a[1] * b[0];
}

static inline float dot3(const float a[3], const float b[3]) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

static inline float clampf(float v, float lo, float hi) {
    return v < lo ? lo : (v > hi ? hi : v);
}

static inline void normal_deriv(const float n[3], float inv_len, const float g[3], float out[3]) {
    float ng = dot3(n, g);
    out[0] = (g[0] - n[0] * ng) * inv_len;
    out[1] = (g[1] - n[1] * ng) * inv_len;
    out[2] = (g[2] - n[2] * ng) * inv_len;
}

/* =========================================================================
 * 1. Vertex Gradient: Inertia + Gravity + Wind + Body Contact & Friction
 * ========================================================================= */
NEDO_EXPORT void nedo_vertex_grad(
    int N,
    const float *x,
    const float *inertial,
    const float *current,
    const float *mass,
    float dt,
    const float *gravity_vec,
    const float *wind_force, /* nullable */
    int num_colliders,
    const float *body_points,  /* (N, K, 3) nullable */
    const float *body_disp,    /* (N, K, 3) nullable */
    const float *body_normals, /* (N, K, 3) nullable */
    float body_radius,
    float body_stiffness,
    float friction,
    float friction_eps,
    float *out_grad
) {
    const float inv_dt2 = 1.0f / (dt * dt);
    const float gx = gravity_vec[0], gy = gravity_vec[1], gz = gravity_vec[2];
    const float eps = friction_eps * dt;
    const float inv_eps = 1.0f / (eps > 1e-12f ? eps : 1e-12f);
    const float k_over_r = body_stiffness / (body_radius > 1e-8f ? body_radius : 1e-8f);
    const int do_body = (num_colliders > 0 && body_points != NULL && body_stiffness > 0.0f);

    for (int i = 0; i < N; ++i) {
        float m = mass[i];
        float m_inv_dt2 = m * inv_dt2;
        const float *xi = x + i * 3;
        const float *ini = inertial + i * 3;
        float g0 = m_inv_dt2 * (xi[0] - ini[0]) - m * gx;
        float g1 = m_inv_dt2 * (xi[1] - ini[1]) - m * gy;
        float g2 = m_inv_dt2 * (xi[2] - ini[2]) - m * gz;

        if (wind_force) {
            g0 -= wind_force[i * 3 + 0];
            g1 -= wind_force[i * 3 + 1];
            g2 -= wind_force[i * 3 + 2];
        }

        if (do_body) {
            const float *ci = current + i * 3;
            float dx_v = xi[0] - ci[0], dy_v = xi[1] - ci[1], dz_v = xi[2] - ci[2];
            for (int c = 0; c < num_colliders; ++c) {
                size_t idx = ((size_t)i * num_colliders + c) * 3;
                const float *pt = body_points + idx;
                const float *nm = body_normals + idx;
                float gap = (xi[0] - pt[0]) * nm[0] + (xi[1] - pt[1]) * nm[1] + (xi[2] - pt[2]) * nm[2];
                float pen = body_radius - gap;
                if (pen > 0.0f) {
                    float load = k_over_r * pen * pen;
                    /* the cubic contact energy grows without bound with depth: a light cloth vertex
                       found centimetres inside a fast collider (a swinging leg, fur cards) gets a
                       gradient the optimizer cannot step on and the cloth explodes. Cap the push at
                       NEDO_LOAD_CAP x the vertex's own inertia (m/dt^2 * pen); normal, shallow
                       contacts never reach it */
                    float cap = NEDO_LOAD_CAP * m_inv_dt2 * pen;
                    if (load > cap) load = cap;
                    g0 -= load * nm[0];
                    g1 -= load * nm[1];
                    g2 -= load * nm[2];

                    if (friction > 0.0f) {
                        const float *dp = body_disp + idx;
                        float rx = dx_v - dp[0], ry = dy_v - dp[1], rz = dz_v - dp[2];
                        float rn = rx * nm[0] + ry * nm[1] + rz * nm[2];
                        float tx = rx - rn * nm[0];
                        float ty = ry - rn * nm[1];
                        float tz = rz - rn * nm[2];
                        float dist = sqrtf(tx * tx + ty * ty + tz * tz);
                        if (dist > 1e-12f) {
                            float fl = friction * load;
                            float deriv = fl;
                            if (dist < eps) {
                                float r = dist * inv_eps;
                                deriv = fl * r * (2.0f - r);
                            }
                            float s = deriv / dist;
                            float fx = s * tx, fy = s * ty, fz = s * tz;
                            float fn = fx * nm[0] + fy * nm[1] + fz * nm[2];
                            g0 += fx - fn * nm[0];
                            g1 += fy - fn * nm[1];
                            g2 += fz - fn * nm[2];
                        }
                    }
                }
            }
        }

        out_grad[i * 3 + 0] = g0;
        out_grad[i * 3 + 1] = g1;
        out_grad[i * 3 + 2] = g2;
    }
}

/* =========================================================================
 * 2. Cloth 2D Neo-Hookean Stretching + Dihedral Bending Gradient
 * ========================================================================= */
NEDO_EXPORT void nedo_cloth_elasticity_grad(
    const float *x,
    int num_faces,
    const int32_t *faces,
    const float *dm_inv,
    const float *area,
    int num_hinges,
    const int32_t *hinges,
    const float *bending_weight,
    float mu,
    float bulk,
    float slope,
    float *grad
) {
    for (int f = 0; f < num_faces; ++f) {
        float ar = area[f];
        if (ar <= 0.0f) continue;

        int i0 = faces[f * 3 + 0];
        int i1 = faces[f * 3 + 1];
        int i2 = faces[f * 3 + 2];

        const float *x0 = x + i0 * 3;
        const float *x1 = x + i1 * 3;
        const float *x2 = x + i2 * 3;

        float a[3] = { x1[0] - x0[0], x1[1] - x0[1], x1[2] - x0[2] };
        float b[3] = { x2[0] - x0[0], x2[1] - x0[1], x2[2] - x0[2] };

        const float *dm = dm_inv + f * 4;
        float dm00 = dm[0], dm01 = dm[1], dm10 = dm[2], dm11 = dm[3];

        float f0[3] = {
            a[0] * dm00 + b[0] * dm10,
            a[1] * dm00 + b[1] * dm10,
            a[2] * dm00 + b[2] * dm10
        };
        float f1[3] = {
            a[0] * dm01 + b[0] * dm11,
            a[1] * dm01 + b[1] * dm11,
            a[2] * dm01 + b[2] * dm11
        };

        float cr[3];
        cross3(f0, f1, cr);
        float det = dot3(cr, cr);
        float ratio = sqrtf(det > 1e-20f ? det : 1e-20f);
        float deriv = (det < 1e-20f) ? slope : (bulk * (ratio - 1.0f) - mu) / (2.0f * ratio);
        float d2 = 2.0f * deriv;

        float f1xc[3], cxf0[3];
        cross3(f1, cr, f1xc);
        cross3(cr, f0, cxf0);

        float p0[3] = {
            ar * (mu * f0[0] + d2 * f1xc[0]),
            ar * (mu * f0[1] + d2 * f1xc[1]),
            ar * (mu * f0[2] + d2 * f1xc[2])
        };
        float p1[3] = {
            ar * (mu * f1[0] + d2 * cxf0[0]),
            ar * (mu * f1[1] + d2 * cxf0[1]),
            ar * (mu * f1[2] + d2 * cxf0[2])
        };

        float g1[3] = {
            p0[0] * dm00 + p1[0] * dm01,
            p0[1] * dm00 + p1[1] * dm01,
            p0[2] * dm00 + p1[2] * dm01
        };
        float g2[3] = {
            p0[0] * dm10 + p1[0] * dm11,
            p0[1] * dm10 + p1[1] * dm11,
            p0[2] * dm10 + p1[2] * dm11
        };

        float *gi0 = grad + i0 * 3;
        float *gi1 = grad + i1 * 3;
        float *gi2 = grad + i2 * 3;

        gi0[0] -= g1[0] + g2[0];
        gi0[1] -= g1[1] + g2[1];
        gi0[2] -= g1[2] + g2[2];

        gi1[0] += g1[0];
        gi1[1] += g1[1];
        gi1[2] += g1[2];

        gi2[0] += g2[0];
        gi2[1] += g2[1];
        gi2[2] += g2[2];
    }

    for (int h = 0; h < num_hinges; ++h) {
        float w = bending_weight[h];
        if (w <= 0.0f) continue;

        int h0 = hinges[h * 4 + 0];
        int h1 = hinges[h * 4 + 1];
        int h2 = hinges[h * 4 + 2];
        int h3 = hinges[h * 4 + 3];

        const float *x0 = x + h0 * 3;
        const float *x1 = x + h1 * 3;
        const float *x2 = x + h2 * 3;
        const float *x3 = x + h3 * 3;

        float a[3] = { x2[0] - x0[0], x2[1] - x0[1], x2[2] - x0[2] };
        float b[3] = { x3[0] - x0[0], x3[1] - x0[1], x3[2] - x0[2] };
        float c[3] = { x3[0] - x1[0], x3[1] - x1[1], x3[2] - x1[2] };
        float d[3] = { x2[0] - x1[0], x2[1] - x1[1], x2[2] - x1[2] };
        float edge[3] = { x3[0] - x2[0], x3[1] - x2[1], x3[2] - x2[2] };

        float first[3], second[3];
        cross3(a, b, first);
        cross3(c, d, second);

        float al = sqrtf(dot3(first, first));
        float bl = sqrtf(dot3(second, second));
        float el = sqrtf(dot3(edge, edge));
        if (al < 1e-6f || bl < 1e-6f || el < 1e-6f) continue;

        float inv_al = 1.0f / al;
        float inv_bl = 1.0f / bl;
        float inv_el = 1.0f / el;

        float n1[3] = { first[0] * inv_al, first[1] * inv_al, first[2] * inv_al };
        float n2[3] = { second[0] * inv_bl, second[1] * inv_bl, second[2] * inv_bl };
        float tang[3] = { edge[0] * inv_el, edge[1] * inv_el, edge[2] * inv_el };

        float cr[3];
        cross3(n1, n2, cr);
        float cosine = dot3(n1, n2);
        float sine = dot3(tang, cr);
        float angle = atan2f(sine, cosine);

        float denom = cosine * cosine + sine * sine;
        if (denom < 1e-12f) denom = 1e-12f;
        float scale = w * angle / denom;
        float dc = -sine * scale;
        float ds = cosine * scale;

        float n2xt[3], txn1[3];
        cross3(n2, tang, n2xt);
        cross3(tang, n1, txn1);

        float v1[3] = { dc * n2[0] + ds * n2xt[0], dc * n2[1] + ds * n2xt[1], dc * n2[2] + ds * n2xt[2] };
        float v2[3] = { dc * n1[0] + ds * txn1[0], dc * n1[1] + ds * txn1[1], dc * n1[2] + ds * txn1[2] };
        float ve[3] = { ds * cr[0], ds * cr[1], ds * cr[2] };

        float g1[3], g2[3], ge[3];
        normal_deriv(n1, inv_al, v1, g1);
        normal_deriv(n2, inv_bl, v2, g2);
        normal_deriv(tang, inv_el, ve, ge);

        float ga[3], gb[3], gc[3], gd[3];
        cross3(b, g1, ga);
        cross3(g1, a, gb);
        cross3(d, g2, gc);
        cross3(g2, c, gd);

        float *gh0 = grad + h0 * 3;
        float *gh1 = grad + h1 * 3;
        float *gh2 = grad + h2 * 3;
        float *gh3 = grad + h3 * 3;

        for (int k = 0; k < 3; ++k) {
            gh0[k] += -ga[k] - gb[k];
            gh1[k] += -gc[k] - gd[k];
            gh2[k] += ga[k] + gd[k] - ge[k];
            gh3[k] += gb[k] + gc[k] + ge[k];
        }
    }
}

/* =========================================================================
 * 3. Volumetric 3D Stable Neo-Hookean Tetrahedral Elasticity Gradient
 * ========================================================================= */
NEDO_EXPORT void nedo_tet_elasticity_grad(
    const float *x,
    int num_tets,
    const int32_t *tets,
    const float *dm_inv,
    const float *volume,
    float mu,
    float lam,
    float *grad
) {
    float shift = 1.0f + mu / (lam > 1e-8f ? lam : 1e-8f);
    for (int t = 0; t < num_tets; ++t) {
        int i0 = tets[t * 4 + 0];
        int i1 = tets[t * 4 + 1];
        int i2 = tets[t * 4 + 2];
        int i3 = tets[t * 4 + 3];

        const float *x0 = x + i0 * 3;
        const float *x1 = x + i1 * 3;
        const float *x2 = x + i2 * 3;
        const float *x3 = x + i3 * 3;

        float ds[3][3];
        for (int r = 0; r < 3; ++r) {
            ds[r][0] = x1[r] - x0[r];
            ds[r][1] = x2[r] - x0[r];
            ds[r][2] = x3[r] - x0[r];
        }

        const float *dm = dm_inv + t * 9;
        float f[3][3];
        for (int r = 0; r < 3; ++r) {
            for (int c = 0; c < 3; ++c) {
                f[r][c] = ds[r][0] * dm[0 * 3 + c] + ds[r][1] * dm[1 * 3 + c] + ds[r][2] * dm[2 * 3 + c];
            }
        }

        float f0[3] = { f[0][0], f[1][0], f[2][0] };
        float f1[3] = { f[0][1], f[1][1], f[2][1] };
        float f2[3] = { f[0][2], f[1][2], f[2][2] };
        float c0[3], c1[3], c2[3];
        cross3(f1, f2, c0);
        cross3(f2, f0, c1);
        cross3(f0, f1, c2);

        float pressure = lam * (dot3(f0, c0) - shift);
        float vol = volume[t];

        float s[3][3];
        for (int r = 0; r < 3; ++r) {
            s[r][0] = vol * (mu * f0[r] + pressure * c0[r]);
            s[r][1] = vol * (mu * f1[r] + pressure * c1[r]);
            s[r][2] = vol * (mu * f2[r] + pressure * c2[r]);
        }

        float gj[3], gk[3], gl[3];
        for (int r = 0; r < 3; ++r) {
            gj[r] = s[r][0] * dm[0] + s[r][1] * dm[1] + s[r][2] * dm[2];
            gk[r] = s[r][0] * dm[3] + s[r][1] * dm[4] + s[r][2] * dm[5];
            gl[r] = s[r][0] * dm[6] + s[r][1] * dm[7] + s[r][2] * dm[8];
        }

        float *g0 = grad + i0 * 3;
        float *g1 = grad + i1 * 3;
        float *g2 = grad + i2 * 3;
        float *g3 = grad + i3 * 3;

        for (int r = 0; r < 3; ++r) {
            g0[r] -= gj[r] + gk[r] + gl[r];
            g1[r] += gj[r];
            g2[r] += gk[r];
            g3[r] += gl[r];
        }
    }
}

/* =========================================================================
 * 4. C99 Spatial-Hash Broad-Phase + VT/EE Contact Gradient + DAT Projection
 * ========================================================================= */
static inline uint32_t hash_cell(int cx, int cy, int cz, uint32_t mask) {
    uint32_t h = (uint32_t)cx * 73856093u ^ (uint32_t)cy * 19349663u ^ (uint32_t)cz * 83492791u;
    return h & mask;
}

static inline int binary_search_i64(const int64_t *arr, int n, int64_t key) {
    int lo = 0, hi = n - 1;
    while (lo <= hi) {
        int mid = (lo + hi) >> 1;
        int64_t v = arr[mid];
        if (v == key) return 1;
        if (v < key) lo = mid + 1;
        else hi = mid - 1;
    }
    return 0;
}

static inline void tri_closest_point(
    const float a[3], const float b[3], const float c[3], const float p[3],
    float closest[3], float bary[3]
) {
    float ab[3] = { b[0] - a[0], b[1] - a[1], b[2] - a[2] };
    float ac[3] = { c[0] - a[0], c[1] - a[1], c[2] - a[2] };
    float ap[3] = { p[0] - a[0], p[1] - a[1], p[2] - a[2] };
    float d1 = dot3(ab, ap), d2 = dot3(ac, ap);
    if (d1 <= 0.0f && d2 <= 0.0f) {
        closest[0] = a[0]; closest[1] = a[1]; closest[2] = a[2];
        bary[0] = 1.0f; bary[1] = 0.0f; bary[2] = 0.0f;
        return;
    }
    float bp[3] = { p[0] - b[0], p[1] - b[1], p[2] - b[2] };
    float d3 = dot3(ab, bp), d4 = dot3(ac, bp);
    if (d3 >= 0.0f && d4 <= d3) {
        closest[0] = b[0]; closest[1] = b[1]; closest[2] = b[2];
        bary[0] = 0.0f; bary[1] = 1.0f; bary[2] = 0.0f;
        return;
    }
    float vc = d1 * d4 - d3 * d2;
    if (vc <= 0.0f && d1 >= 0.0f && d3 <= 0.0f) {
        float v = d1 / (d1 - d3 > 1e-12f ? d1 - d3 : 1e-12f);
        closest[0] = a[0] + v * ab[0]; closest[1] = a[1] + v * ab[1]; closest[2] = a[2] + v * ab[2];
        bary[0] = 1.0f - v; bary[1] = v; bary[2] = 0.0f;
        return;
    }
    float cp[3] = { p[0] - c[0], p[1] - c[1], p[2] - c[2] };
    float d5 = dot3(ab, cp), d6 = dot3(ac, cp);
    if (d6 >= 0.0f && d5 <= d6) {
        closest[0] = c[0]; closest[1] = c[1]; closest[2] = c[2];
        bary[0] = 0.0f; bary[1] = 0.0f; bary[2] = 1.0f;
        return;
    }
    float vb = d5 * d2 - d1 * d6;
    if (vb <= 0.0f && d2 >= 0.0f && d6 <= 0.0f) {
        float w = d2 / (d2 - d6 > 1e-12f ? d2 - d6 : 1e-12f);
        closest[0] = a[0] + w * ac[0]; closest[1] = a[1] + w * ac[1]; closest[2] = a[2] + w * ac[2];
        bary[0] = 1.0f - w; bary[1] = 0.0f; bary[2] = w;
        return;
    }
    float va = d3 * d6 - d5 * d4;
    if (va <= 0.0f && (d4 - d3) >= 0.0f && (d5 - d6) >= 0.0f) {
        float denom = (d4 - d3) + (d5 - d6);
        float w = (d4 - d3) / (denom > 1e-12f ? denom : 1e-12f);
        closest[0] = b[0] + w * (c[0] - b[0]);
        closest[1] = b[1] + w * (c[1] - b[1]);
        closest[2] = b[2] + w * (c[2] - b[2]);
        bary[0] = 0.0f; bary[1] = 1.0f - w; bary[2] = w;
        return;
    }
    float denom = va + vb + vc;
    float inv_d = 1.0f / (denom > 1e-12f ? denom : 1e-12f);
    float v = vb * inv_d, w = vc * inv_d, u = 1.0f - v - w;
    closest[0] = u * a[0] + v * b[0] + w * c[0];
    closest[1] = u * a[1] + v * b[1] + w * c[1];
    closest[2] = u * a[2] + v * b[2] + w * c[2];
    bary[0] = u; bary[1] = v; bary[2] = w;
}

static inline void edge_edge_closest_st(
    const float a0[3], const float a1[3], const float b0[3], const float b1[3],
    float eps, float *out_s, float *out_t
) {
    float d1[3] = { a1[0] - a0[0], a1[1] - a0[1], a1[2] - a0[2] };
    float d2[3] = { b1[0] - b0[0], b1[1] - b0[1], b1[2] - b0[2] };
    float r[3]  = { a0[0] - b0[0], a0[1] - b0[1], a0[2] - b0[2] };
    float a = dot3(d1, d1), e = dot3(d2, d2), f = dot3(d2, r), c = dot3(d1, r), b = dot3(d1, d2);
    /* eps guards degenerate (zero-length) edges, as in Warp's closest_point_edge_edge. It used to be
       compared with a*e - b*b, which for centimetre-scale edges (a*e ~ 1e-6) is always below 1e-5:
       every edge pair was then treated as parallel (s = 0), so edge-edge contacts and DAT used the
       wrong closest points and cloth could slide through itself. Parallel is now judged relative. */
    float denom = a * e - b * b;
    float s;
    if (a <= eps * eps) s = 0.0f;
    else if (e <= eps * eps) s = clampf(-c / a, 0.0f, 1.0f);
    else s = (denom > 1e-7f * a * e) ? clampf((b * f - c * e) / denom, 0.0f, 1.0f) : 0.0f;
    float t = (b * s + f) / (e > 1e-12f ? e : 1e-12f);
    if (t < 0.0f) {
        t = 0.0f;
        s = clampf(-c / (a > 1e-12f ? a : 1e-12f), 0.0f, 1.0f);
    } else if (t > 1.0f) {
        t = 1.0f;
        s = clampf((b - c) / (a > 1e-12f ? a : 1e-12f), 0.0f, 1.0f);
    }
    *out_s = s;
    *out_t = t;
}

/* ---- self-contact broad phase -------------------------------------------------------------
   Uniform grid stored as a hashed CSR table. Every primitive (a triangle grown by the query
   radius, or an edge grown by half of it) is inserted into each cell its box covers, so a query
   only looks at the one cell a vertex is in (VT) or the cells an edge covers (EE, with each pair
   kept only in the cell holding the low corner of the two boxes' overlap, so it is found once).
   The old version hashed by vertex / edge midpoint and had to scan 27 cells of an edge-sized
   grid per primitive: in stacked layers that was tens of millions of box tests per call.
   Work is split into fixed per-thread ranges and the results are joined in range order, so the
   pair list is the same on every run with the same thread count. */

typedef struct { int32_t id, cx, cy, cz; } NedoGEntry;

typedef struct {
    uint32_t mask;
    int32_t *start;       /* table size + 1 */
    NedoGEntry *ent;
} NedoGrid;

/* The grid's arrays are kept between calls (two slots: the VT and the EE grid) and only grown:
   fresh multi-megabyte blocks every call cost more in page faults and clearing than the search. */
static int32_t *g_sgrid_start[2] = {NULL, NULL};
static size_t g_sgrid_start_cap[2] = {0, 0};
static NedoGEntry *g_sgrid_ent[2] = {NULL, NULL};
static size_t g_sgrid_ent_cap[2] = {0, 0};

static void nedo_sgrid_free(NedoGrid *g) { g->start = NULL; g->ent = NULL; }

/* boxes: n x 6 (lo xyz, hi xyz). Returns 0 on allocation failure. */
static int nedo_sgrid_build(NedoGrid *g, int n, const float *box, float inv_cell, int slot) {
    g->start = NULL; g->ent = NULL;
    int64_t total = 0;
    for (int i = 0; i < n; ++i) {
        const float *b = box + (size_t)i * 6;
        int64_t sx = (int64_t)floorf(b[3] * inv_cell) - (int64_t)floorf(b[0] * inv_cell) + 1;
        int64_t sy = (int64_t)floorf(b[4] * inv_cell) - (int64_t)floorf(b[1] * inv_cell) + 1;
        int64_t sz = (int64_t)floorf(b[5] * inv_cell) - (int64_t)floorf(b[2] * inv_cell) + 1;
        total += sx * sy * sz;
    }
    if (total > (int64_t)1 << 28) return 0;
    uint32_t tsz = 1024u;   /* about one bucket per entry: short chains, a small table to clear */
    while ((int64_t)tsz < total + 16 && tsz < (1u << 24)) tsz <<= 1;
    g->mask = tsz - 1u;
    if (g_sgrid_start_cap[slot] < (size_t)tsz + 1) {
        free(g_sgrid_start[slot]);
        g_sgrid_start[slot] = (int32_t *)malloc(((size_t)tsz + 1) * sizeof(int32_t));
        g_sgrid_start_cap[slot] = g_sgrid_start[slot] ? (size_t)tsz + 1 : 0;
    }
    if (g_sgrid_ent_cap[slot] < (size_t)(total > 0 ? total : 1)) {
        free(g_sgrid_ent[slot]);
        size_t cap = (size_t)total + (size_t)total / 4 + 1024;
        g_sgrid_ent[slot] = (NedoGEntry *)malloc(cap * sizeof(NedoGEntry));
        g_sgrid_ent_cap[slot] = g_sgrid_ent[slot] ? cap : 0;
    }
    if (!g_sgrid_start[slot] || !g_sgrid_ent[slot]) return 0;
    g->start = g_sgrid_start[slot];
    g->ent = g_sgrid_ent[slot];
    memset(g->start, 0, ((size_t)tsz + 1) * sizeof(int32_t));
    for (int pass = 0; pass < 2; ++pass) {
        for (int i = 0; i < n; ++i) {
            const float *b = box + (size_t)i * 6;
            int lx = (int)floorf(b[0] * inv_cell), hx = (int)floorf(b[3] * inv_cell);
            int ly = (int)floorf(b[1] * inv_cell), hy = (int)floorf(b[4] * inv_cell);
            int lz = (int)floorf(b[2] * inv_cell), hz = (int)floorf(b[5] * inv_cell);
            for (int cx = lx; cx <= hx; ++cx)
                for (int cy = ly; cy <= hy; ++cy)
                    for (int cz = lz; cz <= hz; ++cz) {
                        uint32_t h = hash_cell(cx, cy, cz, g->mask);
                        if (pass == 0) g->start[h + 1]++;
                        else {
                            NedoGEntry *e = &g->ent[g->start[h]++];
                            e->id = i; e->cx = cx; e->cy = cy; e->cz = cz;
                        }
                    }
        }
        if (pass == 0) for (uint32_t h = 0; h < tsz; ++h) g->start[h + 1] += g->start[h];
    }
    /* pass 1 advanced each start to the next bucket's start: shift back */
    for (uint32_t h = tsz; h > 0; --h) g->start[h] = g->start[h - 1];
    g->start[0] = 0;
    return 1;
}

/* Parallel build of the same grid for big meshes: entries are written in primitive order, then
   sorted by bucket with a stable LSD radix sort (per-thread histograms, 8 bits a pass), so every
   bucket lists its entries in the same order as the serial build - same pairs in the same order,
   whatever the thread count. */
static uint32_t *g_rk[2][2] = {{NULL, NULL}, {NULL, NULL}};
static NedoGEntry *g_re[2][2] = {{NULL, NULL}, {NULL, NULL}};
static size_t g_rcap[2] = {0, 0};
static int32_t *g_rcnt[2] = {NULL, NULL};
static size_t g_rcnt_cap[2] = {0, 0};

static int nedo_sgrid_build_par(NedoGrid *g, int n, const float *box, float inv_cell, int slot) {
#ifndef _OPENMP
    return nedo_sgrid_build(g, n, box, inv_cell, slot);
#else
    int nt = omp_get_max_threads();
    if (nt < 2 || n < 20000) return nedo_sgrid_build(g, n, box, inv_cell, slot);
    if (nt > 64) nt = 64;
    g->start = NULL; g->ent = NULL;
    if (g_rcnt_cap[slot] < (size_t)n + 1) {
        free(g_rcnt[slot]);
        g_rcnt[slot] = (int32_t *)malloc(((size_t)n + 1) * sizeof(int32_t));
        g_rcnt_cap[slot] = g_rcnt[slot] ? (size_t)n + 1 : 0;
    }
    int32_t *off = g_rcnt[slot];
    if (!off) return 0;
    #pragma omp parallel for schedule(static) num_threads(nt)
    for (int i = 0; i < n; ++i) {
        const float *b = box + (size_t)i * 6;
        int sx = (int)floorf(b[3] * inv_cell) - (int)floorf(b[0] * inv_cell) + 1;
        int sy = (int)floorf(b[4] * inv_cell) - (int)floorf(b[1] * inv_cell) + 1;
        int sz = (int)floorf(b[5] * inv_cell) - (int)floorf(b[2] * inv_cell) + 1;
        int64_t c = (int64_t)sx * sy * sz;
        off[i + 1] = c > (1 << 20) ? (1 << 20) : (int32_t)c;
    }
    off[0] = 0;
    int64_t total = 0;
    for (int i = 0; i < n; ++i) { total += off[i + 1]; off[i + 1] = (int32_t)(total > INT32_MAX ? INT32_MAX : total); }
    if (total > (int64_t)1 << 28) return 0;
    uint32_t tsz = 1024u;
    while ((int64_t)tsz < total + 16 && tsz < (1u << 24)) tsz <<= 1;
    g->mask = tsz - 1u;
    size_t need = (size_t)(total > 0 ? total : 1);
    if (g_rcap[slot] < need) {
        for (int k = 0; k < 2; ++k) { free(g_rk[slot][k]); free(g_re[slot][k]); }
        size_t cap = need + need / 4 + 1024;
        int ok = 1;
        for (int k = 0; k < 2; ++k) {
            g_rk[slot][k] = (uint32_t *)malloc(cap * sizeof(uint32_t));
            g_re[slot][k] = (NedoGEntry *)malloc(cap * sizeof(NedoGEntry));
            if (!g_rk[slot][k] || !g_re[slot][k]) ok = 0;
        }
        g_rcap[slot] = ok ? cap : 0;
        if (!ok) return 0;
    }
    if (g_sgrid_start_cap[slot] < (size_t)tsz + 1) {
        free(g_sgrid_start[slot]);
        g_sgrid_start[slot] = (int32_t *)malloc(((size_t)tsz + 1) * sizeof(int32_t));
        g_sgrid_start_cap[slot] = g_sgrid_start[slot] ? (size_t)tsz + 1 : 0;
    }
    if (!g_sgrid_start[slot]) return 0;
    uint32_t *ka = g_rk[slot][0], *kb = g_rk[slot][1];
    NedoGEntry *ea = g_re[slot][0], *eb = g_re[slot][1];
    #pragma omp parallel for schedule(static) num_threads(nt)
    for (int i = 0; i < n; ++i) {
        const float *b = box + (size_t)i * 6;
        int lx = (int)floorf(b[0] * inv_cell), hx = (int)floorf(b[3] * inv_cell);
        int ly = (int)floorf(b[1] * inv_cell), hy = (int)floorf(b[4] * inv_cell);
        int lz = (int)floorf(b[2] * inv_cell), hz = (int)floorf(b[5] * inv_cell);
        int64_t w = off[i], end = off[i + 1];
        for (int cx = lx; cx <= hx; ++cx)
            for (int cy = ly; cy <= hy; ++cy)
                for (int cz = lz; cz <= hz && w < end; ++cz, ++w) {
                    ka[w] = hash_cell(cx, cy, cz, g->mask);
                    ea[w].id = i; ea[w].cx = cx; ea[w].cy = cy; ea[w].cz = cz;
                }
    }
    int bits = 0;
    while ((1u << bits) < tsz) ++bits;
    static int32_t hist[64][256];
    for (int shift = 0; shift < bits; shift += 8) {
        #pragma omp parallel num_threads(nt)
        {
            int t = omp_get_thread_num();
            int64_t lo = total * t / nt, hi = total * (t + 1) / nt;
            int32_t *hh = hist[t];
            memset(hh, 0, 256 * sizeof(int32_t));
            for (int64_t i = lo; i < hi; ++i) hh[(ka[i] >> shift) & 255u]++;
            #pragma omp barrier
            #pragma omp single
            {
                int32_t run = 0;
                for (int d = 0; d < 256; ++d)
                    for (int tt = 0; tt < nt; ++tt) { int32_t c = hist[tt][d]; hist[tt][d] = run; run += c; }
            }
            for (int64_t i = lo; i < hi; ++i) {
                int32_t dst = hh[(ka[i] >> shift) & 255u]++;
                kb[dst] = ka[i];
                eb[dst] = ea[i];
            }
        }
        uint32_t *tk = ka; ka = kb; kb = tk;
        NedoGEntry *te = ea; ea = eb; eb = te;
    }
    int32_t *start = g_sgrid_start[slot];
    #pragma omp parallel for schedule(static) num_threads(nt)
    for (int64_t i = 0; i < total; ++i) {
        uint32_t k = ka[i];
        uint32_t prev = i ? ka[i - 1] + 1u : 0u;
        if (i == 0 || ka[i - 1] != k)
            for (uint32_t bkt = prev; bkt <= k; ++bkt) start[bkt] = (int32_t)i;
    }
    {
        uint32_t last = total ? ka[total - 1] + 1u : 0u;
        for (uint32_t bkt = last; bkt <= tsz; ++bkt) start[bkt] = (int32_t)total;
    }
    g->start = start;
    g->ent = ea;
    return 1;
#endif
}

typedef struct { int32_t *a, *b; int n, cap; } NedoPairBuf;

static inline void nedo_pair_push(NedoPairBuf *p, int32_t a, int32_t b) {
    if (p->n == p->cap) {
        int cap = p->cap ? p->cap * 2 : 1024;
        int32_t *na = (int32_t *)realloc(p->a, (size_t)cap * sizeof(int32_t));
        int32_t *nb = (int32_t *)realloc(p->b, (size_t)cap * sizeof(int32_t));
        if (!na || !nb) { if (na) p->a = na; if (nb) p->b = nb; return; }
        p->a = na; p->b = nb; p->cap = cap;
    }
    p->a[p->n] = a; p->b[p->n] = b; p->n++;
}

/* join per-thread lists in thread order; returns the count, capped at max_pairs */
static int nedo_pair_join(NedoPairBuf *bufs, int nb, int max_pairs, int32_t *out_a, int32_t *out_b) {
    int n = 0;
    for (int t = 0; t < nb; ++t) {
        int c = bufs[t].n;
        if (n + c > max_pairs) c = max_pairs - n;
        if (c > 0) {
            memcpy(out_a + n, bufs[t].a, (size_t)c * sizeof(int32_t));
            memcpy(out_b + n, bufs[t].b, (size_t)c * sizeof(int32_t));
            n += c;
        }
        free(bufs[t].a); free(bufs[t].b);
    }
    return n;
}

NEDO_EXPORT void nedo_detect_self_contacts(
    int num_verts,
    const float *pos,
    int num_faces,
    const int32_t *faces,
    int num_edges,
    const int32_t *edges,
    int num_vt_filter,
    const int64_t *vt_filter,
    int num_ee_filter,
    const int64_t *ee_filter,
    float query_radius,
    int max_pairs,
    int32_t *out_vt_v,
    int32_t *out_vt_f,
    int32_t *out_ee_a,
    int32_t *out_ee_b,
    int32_t *out_counts /* [vt_count, ee_count] */
) {
    out_counts[0] = 0;
    out_counts[1] = 0;
    if (num_faces <= 0 || query_radius <= 0.0f || num_verts <= 0) return;
    const float q = query_radius, r2 = q * q, hq = 0.5f * q;

    /* cell: twice the query radius or the mean edge, and never so small that the longest edge
       covers more than ~16 cells along an axis (a stretched edge would flood the table) */
    double sum_len = 0.0; float max_len = 0.0f;
    for (int e = 0; e < num_edges; ++e) {
        const float *a = pos + edges[e * 2 + 0] * 3, *b = pos + edges[e * 2 + 1] * 3;
        float dx = a[0] - b[0], dy = a[1] - b[1], dz = a[2] - b[2];
        float l = sqrtf(dx * dx + dy * dy + dz * dz);
        sum_len += l; if (l > max_len) max_len = l;
    }
    float mean_len = num_edges > 0 ? (float)(sum_len / num_edges) : q;
    float cell = 2.0f * q;
    if (cell < mean_len) cell = mean_len;
    if (cell < max_len / 16.0f) cell = max_len / 16.0f;
    if (cell < 1e-4f) cell = 1e-4f;
    const float inv_cell = 1.0f / cell;

    int nthreads = 1;
#ifdef _OPENMP
    nthreads = omp_get_max_threads();
    if (nthreads < 1) nthreads = 1;
    if (num_verts < 4096) nthreads = 1;
#endif

    /* ---- VT: triangles grown by q, each vertex looks in its own cell ---- */
    static float *g_box = NULL;
    static size_t g_box_cap = 0;
    size_t box_need = (size_t)(num_faces > num_edges ? num_faces : num_edges) * 6;
    if (g_box_cap < box_need) {
        free(g_box);
        g_box = (float *)malloc(box_need * sizeof(float));
        g_box_cap = g_box ? box_need : 0;
    }
    float *box = g_box;
    if (!box) return;
    for (int f = 0; f < num_faces; ++f) {
        const float *p0 = pos + faces[f * 3 + 0] * 3, *p1 = pos + faces[f * 3 + 1] * 3, *p2 = pos + faces[f * 3 + 2] * 3;
        float *b = box + (size_t)f * 6;
        for (int k = 0; k < 3; ++k) {
            float mn = p0[k] < p1[k] ? p0[k] : p1[k]; if (p2[k] < mn) mn = p2[k];
            float mx = p0[k] > p1[k] ? p0[k] : p1[k]; if (p2[k] > mx) mx = p2[k];
            b[k] = mn - q; b[k + 3] = mx + q;
        }
    }
    NedoGrid g;
    if (nedo_sgrid_build_par(&g, num_faces, box, inv_cell, 0)) {
        NedoPairBuf *bufs = (NedoPairBuf *)calloc((size_t)nthreads, sizeof(NedoPairBuf));
        if (bufs) {
#ifdef _OPENMP
            #pragma omp parallel num_threads(nthreads)
#endif
            {
                int t = 0;
#ifdef _OPENMP
                t = omp_get_thread_num();
#endif
                int v0 = (int)((int64_t)num_verts * t / nthreads), v1 = (int)((int64_t)num_verts * (t + 1) / nthreads);
                NedoPairBuf *pb = &bufs[t];
                for (int v = v0; v < v1 && pb->n < max_pairs; ++v) {
                    const float *pv = pos + v * 3;
                    int cx = (int)floorf(pv[0] * inv_cell), cy = (int)floorf(pv[1] * inv_cell), cz = (int)floorf(pv[2] * inv_cell);
                    uint32_t h = hash_cell(cx, cy, cz, g.mask);
                    for (int k = g.start[h]; k < g.start[h + 1]; ++k) {
                        const NedoGEntry *en = &g.ent[k];
                        if (en->cx != cx || en->cy != cy || en->cz != cz) continue;
                        int f = en->id;
                        const float *b = box + (size_t)f * 6;
                        if (pv[0] < b[0] || pv[0] > b[3] || pv[1] < b[1] || pv[1] > b[4] || pv[2] < b[2] || pv[2] > b[5]) continue;
                        int i0 = faces[f * 3 + 0], i1 = faces[f * 3 + 1], i2 = faces[f * 3 + 2];
                        if (v == i0 || v == i1 || v == i2) continue;
                        float cpt[3], bry[3];
                        tri_closest_point(pos + i0 * 3, pos + i1 * 3, pos + i2 * 3, pv, cpt, bry);
                        float dx = pv[0] - cpt[0], dy = pv[1] - cpt[1], dz = pv[2] - cpt[2];
                        if (dx * dx + dy * dy + dz * dz > r2) continue;
                        if (num_vt_filter > 0) {
                            int64_t key = (int64_t)v * (int64_t)num_faces + (int64_t)f;
                            if (binary_search_i64(vt_filter, num_vt_filter, key)) continue;
                        }
                        nedo_pair_push(pb, v, f);
                    }
                }
            }
            out_counts[0] = nedo_pair_join(bufs, nthreads, max_pairs, out_vt_v, out_vt_f);
            free(bufs);
        }
        nedo_sgrid_free(&g);
    }

    /* ---- EE: edges grown by q/2; a pair within q has overlapping grown boxes ---- */
    for (int e = 0; e < num_edges; ++e) {
        const float *a = pos + edges[e * 2 + 0] * 3, *b = pos + edges[e * 2 + 1] * 3;
        float *bx = box + (size_t)e * 6;
        for (int k = 0; k < 3; ++k) {
            bx[k] = (a[k] < b[k] ? a[k] : b[k]) - hq;
            bx[k + 3] = (a[k] > b[k] ? a[k] : b[k]) + hq;
        }
    }
    if (num_edges > 0 && nedo_sgrid_build_par(&g, num_edges, box, inv_cell, 1)) {
        NedoPairBuf *bufs = (NedoPairBuf *)calloc((size_t)nthreads, sizeof(NedoPairBuf));
        if (bufs) {
#ifdef _OPENMP
            #pragma omp parallel num_threads(nthreads)
#endif
            {
                int t = 0;
#ifdef _OPENMP
                t = omp_get_thread_num();
#endif
                int e0 = (int)((int64_t)num_edges * t / nthreads), e1 = (int)((int64_t)num_edges * (t + 1) / nthreads);
                NedoPairBuf *pb = &bufs[t];
                for (int e = e0; e < e1 && pb->n < max_pairs; ++e) {
                    const float *be = box + (size_t)e * 6;
                    int ea = edges[e * 2 + 0], eb = edges[e * 2 + 1];
                    const float *a0 = pos + ea * 3, *a1 = pos + eb * 3;
                    int lx = (int)floorf(be[0] * inv_cell), hx = (int)floorf(be[3] * inv_cell);
                    int ly = (int)floorf(be[1] * inv_cell), hy = (int)floorf(be[4] * inv_cell);
                    int lz = (int)floorf(be[2] * inv_cell), hz = (int)floorf(be[5] * inv_cell);
                    for (int cx = lx; cx <= hx; ++cx)
                    for (int cy = ly; cy <= hy; ++cy)
                    for (int cz = lz; cz <= hz; ++cz) {
                        uint32_t h = hash_cell(cx, cy, cz, g.mask);
                        for (int k = g.start[h]; k < g.start[h + 1]; ++k) {
                            const NedoGEntry *en = &g.ent[k];
                            int o = en->id;
                            if (o <= e || en->cx != cx || en->cy != cy || en->cz != cz) continue;
                            const float *bo = box + (size_t)o * 6;
                            float m0 = be[0] > bo[0] ? be[0] : bo[0];
                            float m1 = be[1] > bo[1] ? be[1] : bo[1];
                            float m2 = be[2] > bo[2] ? be[2] : bo[2];
                            if (m0 > (be[3] < bo[3] ? be[3] : bo[3]) || m1 > (be[4] < bo[4] ? be[4] : bo[4]) ||
                                m2 > (be[5] < bo[5] ? be[5] : bo[5])) continue;
                            /* count the pair only in the cell holding the overlap's low corner */
                            if ((int)floorf(m0 * inv_cell) != cx || (int)floorf(m1 * inv_cell) != cy ||
                                (int)floorf(m2 * inv_cell) != cz) continue;
                            int oa = edges[o * 2 + 0], ob = edges[o * 2 + 1];
                            if (oa == ea || oa == eb || ob == ea || ob == eb) continue;
                            const float *b0 = pos + oa * 3, *b1 = pos + ob * 3;
                            float es, et;
                            edge_edge_closest_st(a0, a1, b0, b1, 1e-6f, &es, &et);
                            float dx = (a0[0] + es * (a1[0] - a0[0])) - (b0[0] + et * (b1[0] - b0[0]));
                            float dy = (a0[1] + es * (a1[1] - a0[1])) - (b0[1] + et * (b1[1] - b0[1]));
                            float dz = (a0[2] + es * (a1[2] - a0[2])) - (b0[2] + et * (b1[2] - b0[2]));
                            if (dx * dx + dy * dy + dz * dz > r2) continue;
                            if (num_ee_filter > 0) {
                                int64_t key = (int64_t)e * (int64_t)num_edges + (int64_t)o;
                                if (binary_search_i64(ee_filter, num_ee_filter, key)) continue;
                            }
                            nedo_pair_push(pb, e, o);
                        }
                    }
                }
            }
            out_counts[1] = nedo_pair_join(bufs, nthreads, max_pairs, out_ee_a, out_ee_b);
            free(bufs);
        }
        nedo_sgrid_free(&g);
    }
}

static inline void scatter_contact_force(
    const float sep[3], const int ids[4], const float w[4],
    const float *x, const float *current,
    float radius, float k_over_r, float friction, float eps, float inv_eps,
    float *grad
) {
    float dist = sqrtf(dot3(sep, sep));
    if (dist <= 1e-9f || dist >= radius) return;
    float inv_d = 1.0f / dist;
    float n[3] = { sep[0] * inv_d, sep[1] * inv_d, sep[2] * inv_d };
    float pen = radius - dist;
    float load = k_over_r * pen * pen;
    float force[3] = { -load * n[0], -load * n[1], -load * n[2] };

    if (friction > 0.0f) {
        float rel[3] = { 0.0f, 0.0f, 0.0f };
        for (int c = 0; c < 4; ++c) {
            const float *xc = x + ids[c] * 3;
            const float *cc = current + ids[c] * 3;
            rel[0] += w[c] * (xc[0] - cc[0]);
            rel[1] += w[c] * (xc[1] - cc[1]);
            rel[2] += w[c] * (xc[2] - cc[2]);
        }
        float rn = dot3(rel, n);
        float tang[3] = { rel[0] - rn * n[0], rel[1] - rn * n[1], rel[2] - rn * n[2] };
        float td = sqrtf(dot3(tang, tang));
        if (td > 1e-12f) {
            float fl = friction * load;
            float deriv = fl;
            if (td < eps) {
                float r = td * inv_eps;
                deriv = fl * r * (2.0f - r);
            }
            float s = deriv / td;
            float fg[3] = { s * tang[0], s * tang[1], s * tang[2] };
            float fn = dot3(fg, n);
            force[0] += fg[0] - fn * n[0];
            force[1] += fg[1] - fn * n[1];
            force[2] += fg[2] - fn * n[2];
        }
    }

    for (int c = 0; c < 4; ++c) {
        float *gc = grad + ids[c] * 3;
        gc[0] += w[c] * force[0];
        gc[1] += w[c] * force[1];
        gc[2] += w[c] * force[2];
    }
}

NEDO_EXPORT void nedo_cloth_contact_grad(
    const float *x,
    const float *current,
    const int32_t *faces,
    const int32_t *edges,
    int vt_count,
    const int32_t *vt_v,
    const int32_t *vt_f,
    int ee_count,
    const int32_t *ee_a,
    const int32_t *ee_b,
    float radius,
    float stiffness,
    float friction,
    float friction_eps,
    float dt,
    float edge_eps,
    float *grad
) {
    if (stiffness <= 0.0f || radius <= 0.0f) return;
    float eps = friction_eps * dt;
    float inv_eps = 1.0f / (eps > 1e-12f ? eps : 1e-12f);
    float k_over_r = stiffness / (radius > 1e-8f ? radius : 1e-8f);
    float r2 = radius * radius;

    for (int p = 0; p < vt_count; ++p) {
        int v = vt_v[p], f = vt_f[p];
        int f0 = faces[f * 3 + 0], f1 = faces[f * 3 + 1], f2 = faces[f * 3 + 2];
        const float *pv = x + v * 3;
        const float *a = x + f0 * 3, *b = x + f1 * 3, *c = x + f2 * 3;
        float d2 = 0.0f;
        for (int k = 0; k < 3; ++k) {
            float mn = a[k] < b[k] ? a[k] : b[k]; if (c[k] < mn) mn = c[k];
            float mx = a[k] > b[k] ? a[k] : b[k]; if (c[k] > mx) mx = c[k];
            float g = pv[k] < mn ? (mn - pv[k]) : (pv[k] > mx ? (pv[k] - mx) : 0.0f);
            d2 += g * g;
        }
        if (d2 >= r2) continue;
        float cl[3], bary[3];
        tri_closest_point(a, b, c, pv, cl, bary);
        float sep[3] = { pv[0] - cl[0], pv[1] - cl[1], pv[2] - cl[2] };
        int ids[4] = { v, f0, f1, f2 };
        float w[4] = { 1.0f, -bary[0], -bary[1], -bary[2] };
        scatter_contact_force(sep, ids, w, x, current, radius, k_over_r, friction, eps, inv_eps, grad);
    }

    for (int p = 0; p < ee_count; ++p) {
        int ea = ee_a[p], eb = ee_b[p];
        int i0 = edges[ea * 2 + 0], i1 = edges[ea * 2 + 1];
        int j0 = edges[eb * 2 + 0], j1 = edges[eb * 2 + 1];
        const float *a0 = x + i0 * 3, *a1 = x + i1 * 3, *b0 = x + j0 * 3, *b1 = x + j1 * 3;
        float d2 = 0.0f;
        for (int k = 0; k < 3; ++k) {
            float mn0 = a0[k] < a1[k] ? a0[k] : a1[k], mx0 = a0[k] > a1[k] ? a0[k] : a1[k];
            float mn1 = b0[k] < b1[k] ? b0[k] : b1[k], mx1 = b0[k] > b1[k] ? b0[k] : b1[k];
            float g = mn0 > mx1 ? (mn0 - mx1) : (mn1 > mx0 ? (mn1 - mx0) : 0.0f);
            d2 += g * g;
        }
        if (d2 >= r2) continue;
        float s, t;
        edge_edge_closest_st(a0, a1, b0, b1, edge_eps, &s, &t);
        float sep[3] = {
            (a0[0] + s * (a1[0] - a0[0])) - (b0[0] + t * (b1[0] - b0[0])),
            (a0[1] + s * (a1[1] - a0[1])) - (b0[1] + t * (b1[1] - b0[1])),
            (a0[2] + s * (a1[2] - a0[2])) - (b0[2] + t * (b1[2] - b0[2]))
        };
        int ids[4] = { i0, i1, j0, j1 };
        float w[4] = { 1.0f - s, s, t - 1.0f, -t };
        scatter_contact_force(sep, ids, w, x, current, radius, k_over_r, friction, eps, inv_eps, grad);
    }
}

static inline void dat_clip_vertex(
    int id, const float pos[3], const float dvec[3],
    const float n[3], float plane_d, float sign, float gamma, float *fractions
) {
    float s0 = sign * (dot3(n, pos) - plane_d) - 1e-6f;
    float s1 = s0 + sign * dot3(n, dvec);
    if (s0 >= 0.0f && s1 < 0.0f) {
        float denom = s0 - s1;
        float t = clampf(s0 / (denom > 1e-12f ? denom : 1e-12f) * gamma, 0.0f, 1.0f);
        if (t < fractions[id]) fractions[id] = t;
    }
}

NEDO_EXPORT int nedo_dat_project(
    int N,
    const float *reference,
    const float *proposed,
    const float *current,
    const int32_t *faces,
    const int32_t *edges,
    int vt_count,
    const int32_t *vt_v,
    const int32_t *vt_f,
    int ee_count,
    const int32_t *ee_a,
    const int32_t *ee_b,
    float query_radius,
    float gamma,
    float *out_positions
) {
    float *disp = (float *)malloc((size_t)N * 3 * sizeof(float));
    float *frac = (float *)malloc((size_t)N * sizeof(float));
    if (!disp || !frac) {
        free(disp); free(frac);
        memcpy(out_positions, proposed, (size_t)N * 3 * sizeof(float));
        return 0;
    }
    for (int i = 0; i < N; ++i) {
        disp[i * 3 + 0] = proposed[i * 3 + 0] - current[i * 3 + 0];
        disp[i * 3 + 1] = proposed[i * 3 + 1] - current[i * 3 + 1];
        disp[i * 3 + 2] = proposed[i * 3 + 2] - current[i * 3 + 2];
        frac[i] = 1.0f;
    }

    for (int p = 0; p < vt_count; ++p) {
        int v = vt_v[p], f = vt_f[p];
        int f0 = faces[f * 3 + 0], f1 = faces[f * 3 + 1], f2 = faces[f * 3 + 2];
        const float *pv = current + v * 3;
        const float *p0 = current + f0 * 3, *p1 = current + f1 * 3, *p2 = current + f2 * 3;
        float cl[3], bary[3];
        tri_closest_point(p0, p1, p2, pv, cl, bary);
        float axis[3] = { pv[0] - cl[0], pv[1] - cl[1], pv[2] - cl[2] };
        float alen = sqrtf(dot3(axis, axis));
        if (alen <= 1e-8f) continue;
        float inv_a = 1.0f / alen;
        float n[3] = { axis[0] * inv_a, axis[1] * inv_a, axis[2] * inv_a };
        float pr0 = dot3(n, p0), pr1 = dot3(n, p1), pr2 = dot3(n, p2);
        float neg_max = pr0 > pr1 ? pr0 : pr1; if (pr2 > neg_max) neg_max = pr2;
        float gap = dot3(n, pv) - neg_max;
        if (gap <= 1e-7f) continue;

        const float *dv = disp + v * 3;
        const float *d0 = disp + f0 * 3, *d1 = disp + f1 * 3, *d2 = disp + f2 * 3;
        float v_app = -dot3(n, dv); if (v_app < 0.0f) v_app = 0.0f;
        float t0 = dot3(n, d0), t1 = dot3(n, d1), t2 = dot3(n, d2);
        float t_app = t0 > t1 ? t0 : t1; if (t2 > t_app) t_app = t2; if (t_app < 0.0f) t_app = 0.0f;
        float tot = v_app + t_app;
        float ratio = tot > 0.0f ? clampf(t_app / tot, 0.05f, 0.95f) : 0.5f;
        float plane_d = neg_max + ratio * gap;

        dat_clip_vertex(v,  pv, dv, n, plane_d,  1.0f, gamma, frac);
        dat_clip_vertex(f0, p0, d0, n, plane_d, -1.0f, gamma, frac);
        dat_clip_vertex(f1, p1, d1, n, plane_d, -1.0f, gamma, frac);
        dat_clip_vertex(f2, p2, d2, n, plane_d, -1.0f, gamma, frac);
    }

    for (int p = 0; p < ee_count; ++p) {
        int ea = ee_a[p], eb = ee_b[p];
        int i0 = edges[ea * 2 + 0], i1 = edges[ea * 2 + 1];
        int j0 = edges[eb * 2 + 0], j1 = edges[eb * 2 + 1];
        const float *pa0 = current + i0 * 3, *pa1 = current + i1 * 3;
        const float *pb0 = current + j0 * 3, *pb1 = current + j1 * 3;
        float s, t;
        edge_edge_closest_st(pa0, pa1, pb0, pb1, 1e-5f, &s, &t);
        float axis[3] = {
            (pa0[0] + s * (pa1[0] - pa0[0])) - (pb0[0] + t * (pb1[0] - pb0[0])),
            (pa0[1] + s * (pa1[1] - pa0[1])) - (pb0[1] + t * (pb1[1] - pb0[1])),
            (pa0[2] + s * (pa1[2] - pa0[2])) - (pb0[2] + t * (pb1[2] - pb0[2]))
        };
        float alen = sqrtf(dot3(axis, axis));
        if (alen <= 1e-8f) continue;
        float inv_a = 1.0f / alen;
        float n[3] = { axis[0] * inv_a, axis[1] * inv_a, axis[2] * inv_a };
        float pa0n = dot3(n, pa0), pa1n = dot3(n, pa1);
        float pb0n = dot3(n, pb0), pb1n = dot3(n, pb1);
        float pos_min = pa0n < pa1n ? pa0n : pa1n;
        float neg_max = pb0n > pb1n ? pb0n : pb1n;
        float gap = pos_min - neg_max;
        if (gap <= 1e-7f) continue;

        const float *da0 = disp + i0 * 3, *da1 = disp + i1 * 3;
        const float *db0 = disp + j0 * 3, *db1 = disp + j1 * 3;
        float a0a = -dot3(n, da0), a1a = -dot3(n, da1);
        float a_app = a0a > a1a ? a0a : a1a; if (a_app < 0.0f) a_app = 0.0f;
        float b0a = dot3(n, db0), b1a = dot3(n, db1);
        float b_app = b0a > b1a ? b0a : b1a; if (b_app < 0.0f) b_app = 0.0f;
        float tot = a_app + b_app;
        float ratio = tot > 0.0f ? clampf(b_app / tot, 0.05f, 0.95f) : 0.5f;
        float plane_d = neg_max + ratio * gap;

        dat_clip_vertex(i0, pa0, da0, n, plane_d,  1.0f, gamma, frac);
        dat_clip_vertex(i1, pa1, da1, n, plane_d,  1.0f, gamma, frac);
        dat_clip_vertex(j0, pb0, db0, n, plane_d, -1.0f, gamma, frac);
        dat_clip_vertex(j1, pb1, db1, n, plane_d, -1.0f, gamma, frac);
    }

    float radius = gamma * query_radius * 0.5f;
    float r2 = radius * radius;
    float refresh_lim = radius * (1.0f - 1e-6f);
    int needs_refresh = 0;

    for (int i = 0; i < N; ++i) {
        float f_i = frac[i];
        float dir[3] = { disp[i * 3 + 0] * f_i, disp[i * 3 + 1] * f_i, disp[i * 3 + 2] * f_i };
        float off[3] = {
            current[i * 3 + 0] - reference[i * 3 + 0],
            current[i * 3 + 1] - reference[i * 3 + 1],
            current[i * 3 + 2] - reference[i * 3 + 2]
        };
        float toff[3] = { off[0] + dir[0], off[1] + dir[1], off[2] + dir[2] };
        float budget = 1.0f;
        if (dot3(toff, toff) > r2) {
            float a = dot3(dir, dir);
            if (a > 0.0f) {
                float b = 2.0f * dot3(off, dir);
                float c = dot3(off, off) - r2;
                float disc = sqrtf(b * b - 4.0f * a * c > 0.0f ? b * b - 4.0f * a * c : 0.0f);
                float root = (b >= 0.0f)
                    ? (-2.0f * c / (b + disc > 1e-30f ? b + disc : 1e-30f))
                    : ((-b + disc) / (2.0f * a > 1e-30f ? 2.0f * a : 1e-30f));
                budget = clampf(root, 0.0f, 1.0f);
            }
        }
        float px = current[i * 3 + 0] + dir[0] * budget;
        float py = current[i * 3 + 1] + dir[1] * budget;
        float pz = current[i * 3 + 2] + dir[2] * budget;
        out_positions[i * 3 + 0] = px;
        out_positions[i * 3 + 1] = py;
        out_positions[i * 3 + 2] = pz;
        float rx = px - reference[i * 3 + 0], ry = py - reference[i * 3 + 1], rz = pz - reference[i * 3 + 2];
        if (budget < 1.0f || sqrtf(rx * rx + ry * ry + rz * rz) >= refresh_lim) {
            needs_refresh = 1;
        }
    }

    free(disp);
    free(frac);
    return needs_refresh;
}

/* =========================================================================
 * 5. Multi-Threaded Neural Network Forward Pass (113K-param LearnedOptimizer)
 * ========================================================================= */

/* Branch-free expf (Cephes-style, ~1 ulp on [-87, 88]) so GCC can vectorise the
   activation loops; libm's expf/tanhf are scalar calls on Windows. */
static inline float nedo_expf(float x) {
    x = x < -87.0f ? -87.0f : (x > 88.0f ? 88.0f : x);
    float fx = __builtin_floorf(x * 1.44269504088896341f + 0.5f);
    float r = x - fx * 0.693359375f;
    r = r + fx * 2.12194440e-4f;
    float r2 = r * r;
    float y = 1.9875691500e-4f;
    y = y * r + 1.3981999507e-3f;
    y = y * r + 8.3334519073e-3f;
    y = y * r + 4.1665795894e-2f;
    y = y * r + 1.6666665459e-1f;
    y = y * r + 5.0000001201e-1f;
    y = y * r2 + r + 1.0f;
    int32_t e = ((int32_t)fx + 127) << 23;
    float scale;
    memcpy(&scale, &e, sizeof(scale));
    return y * scale;
}

static inline float nedo_tanhf(float x) {
    float c = x > 9.0f ? 9.0f : (x < -9.0f ? -9.0f : x);
    return 1.0f - 2.0f / (nedo_expf(2.0f * c) + 1.0f);
}

static void sgemm_nn(int M, int N, int K, const float *A, const float *B, float *C) {
#if NEDO_USE_ACCELERATE
    cblas_sgemm(CblasRowMajor, CblasNoTrans, CblasNoTrans, M, N, K, 1.0f, A, K, B, N, 0.0f, C, N);
#else
    /* Register-blocked kernel. With AVX2/FMA (the _avx2 build): 6 rows of A x 16 columns of B
       per tile, the 6x16 accumulator block held in 12 YMM registers. Otherwise, or at the edges,
       a plain 4x32 block the compiler vectorises. */
    const int MB = 4, NB = 32;
    if (N <= 4) {   /* thin heads (the 3-wide direction output): plain dot products per row */
        #pragma omp parallel for schedule(static) if(M >= 1024)
        for (int i = 0; i < M; ++i) {
            const float *ar = A + (size_t)i * K;
            for (int j = 0; j < N; ++j) {
                float acc = 0.0f;
                for (int k = 0; k < K; ++k) acc += ar[k] * B[(size_t)k * N + j];
                C[(size_t)i * N + j] = acc;
            }
        }
        return;
    }
#if defined(__AVX2__) && defined(__FMA__)
    if (N % 16 == 0 && M >= 6) {
        const int mt6 = M / 6;
        #pragma omp parallel for schedule(static) if(M >= 128)
        for (int t = 0; t < mt6; ++t) {
            const int i0 = t * 6;
            const float *a0 = A + (size_t)(i0 + 0) * K, *a1 = A + (size_t)(i0 + 1) * K;
            const float *a2 = A + (size_t)(i0 + 2) * K, *a3 = A + (size_t)(i0 + 3) * K;
            const float *a4 = A + (size_t)(i0 + 4) * K, *a5 = A + (size_t)(i0 + 5) * K;
            for (int j0 = 0; j0 < N; j0 += 16) {
                __m256 c00 = _mm256_setzero_ps(), c01 = _mm256_setzero_ps();
                __m256 c10 = _mm256_setzero_ps(), c11 = _mm256_setzero_ps();
                __m256 c20 = _mm256_setzero_ps(), c21 = _mm256_setzero_ps();
                __m256 c30 = _mm256_setzero_ps(), c31 = _mm256_setzero_ps();
                __m256 c40 = _mm256_setzero_ps(), c41 = _mm256_setzero_ps();
                __m256 c50 = _mm256_setzero_ps(), c51 = _mm256_setzero_ps();
                const float *bp = B + j0;
                for (int k = 0; k < K; ++k, bp += N) {
                    const __m256 b0 = _mm256_loadu_ps(bp), b1 = _mm256_loadu_ps(bp + 8);
                    __m256 x;
                    x = _mm256_broadcast_ss(a0 + k); c00 = _mm256_fmadd_ps(x, b0, c00); c01 = _mm256_fmadd_ps(x, b1, c01);
                    x = _mm256_broadcast_ss(a1 + k); c10 = _mm256_fmadd_ps(x, b0, c10); c11 = _mm256_fmadd_ps(x, b1, c11);
                    x = _mm256_broadcast_ss(a2 + k); c20 = _mm256_fmadd_ps(x, b0, c20); c21 = _mm256_fmadd_ps(x, b1, c21);
                    x = _mm256_broadcast_ss(a3 + k); c30 = _mm256_fmadd_ps(x, b0, c30); c31 = _mm256_fmadd_ps(x, b1, c31);
                    x = _mm256_broadcast_ss(a4 + k); c40 = _mm256_fmadd_ps(x, b0, c40); c41 = _mm256_fmadd_ps(x, b1, c41);
                    x = _mm256_broadcast_ss(a5 + k); c50 = _mm256_fmadd_ps(x, b0, c50); c51 = _mm256_fmadd_ps(x, b1, c51);
                }
                float *cp = C + (size_t)i0 * N + j0;
                _mm256_storeu_ps(cp, c00); _mm256_storeu_ps(cp + 8, c01); cp += N;
                _mm256_storeu_ps(cp, c10); _mm256_storeu_ps(cp + 8, c11); cp += N;
                _mm256_storeu_ps(cp, c20); _mm256_storeu_ps(cp + 8, c21); cp += N;
                _mm256_storeu_ps(cp, c30); _mm256_storeu_ps(cp + 8, c31); cp += N;
                _mm256_storeu_ps(cp, c40); _mm256_storeu_ps(cp + 8, c41); cp += N;
                _mm256_storeu_ps(cp, c50); _mm256_storeu_ps(cp + 8, c51);
            }
        }
        const int done = mt6 * 6;
        if (done < M) sgemm_nn(M - done, N, K, A + (size_t)done * K, B, C + (size_t)done * N);
        return;
    }
#endif
    /* Register-blocked kernel: 4 rows of A x 32 columns of B per tile, so B rows are reused
       from cache and the 4x32 accumulator block stays in vector registers (AVX2/FMA build). */
    const int mtiles = (M + MB - 1) / MB;
    #pragma omp parallel for schedule(static) if(M >= 128)
    for (int t = 0; t < mtiles; ++t) {
        const int i0 = t * MB;
        const int mr = (M - i0) < MB ? (M - i0) : MB;
        for (int j0 = 0; j0 < N; j0 += NB) {
            const int nr = (N - j0) < NB ? (N - j0) : NB;
            if (mr == MB && nr == NB) {
                float acc0[32] = {0}, acc1[32] = {0}, acc2[32] = {0}, acc3[32] = {0};
                const float *a0 = A + (size_t)(i0 + 0) * K;
                const float *a1 = A + (size_t)(i0 + 1) * K;
                const float *a2 = A + (size_t)(i0 + 2) * K;
                const float *a3 = A + (size_t)(i0 + 3) * K;
                for (int k = 0; k < K; ++k) {
                    const float *bk = B + (size_t)k * N + j0;
                    const float x0 = a0[k], x1 = a1[k], x2 = a2[k], x3 = a3[k];
                    for (int j = 0; j < 32; ++j) {
                        const float bv = bk[j];
                        acc0[j] += x0 * bv; acc1[j] += x1 * bv;
                        acc2[j] += x2 * bv; acc3[j] += x3 * bv;
                    }
                }
                float *c0 = C + (size_t)(i0 + 0) * N + j0;
                float *c1 = C + (size_t)(i0 + 1) * N + j0;
                float *c2 = C + (size_t)(i0 + 2) * N + j0;
                float *c3 = C + (size_t)(i0 + 3) * N + j0;
                for (int j = 0; j < 32; ++j) { c0[j] = acc0[j]; c1[j] = acc1[j]; c2[j] = acc2[j]; c3[j] = acc3[j]; }
            } else {
                for (int r = 0; r < mr; ++r) {
                    const float *ar = A + (size_t)(i0 + r) * K;
                    float *cr = C + (size_t)(i0 + r) * N + j0;
                    for (int j = 0; j < nr; ++j) cr[j] = 0.0f;
                    for (int k = 0; k < K; ++k) {
                        const float x = ar[k];
                        const float *bk = B + (size_t)k * N + j0;
                        for (int j = 0; j < nr; ++j) cr[j] += x * bk[j];
                    }
                }
            }
        }
    }
#endif
}

static inline float silu_f(float v) {
    if (v > 40.0f) return v;
    if (v < -40.0f) return 0.0f;
    return v / (1.0f + expf(-v));
}

static float *g_scratch = NULL;
static size_t g_scratch_cap = 0;

static float *ensure_scratch(size_t floats_needed) {
    if (floats_needed > g_scratch_cap) {
        size_t new_cap = floats_needed + (floats_needed >> 2) + 4096;
        float *p = (float *)realloc(g_scratch, new_cap * sizeof(float));
        if (!p) return NULL;
        g_scratch = p;
        g_scratch_cap = new_cap;
    }
    return g_scratch;
}

static void silu_range(int start, int end, int W, float *data, const float *bias, float *tmp) {
    int count = (end - start) * W;
    float *base = data + (size_t)start * W;
    float *tbase = tmp + (size_t)start * W;
    for (int i = start; i < end; ++i) {
        float *row = data + (size_t)i * W;
        float *trow = tmp + (size_t)i * W;
        for (int j = 0; j < W; ++j) {
            float v = row[j] + bias[j];
            row[j] = v;
            float c = v > 40.0f ? 40.0f : (v < -40.0f ? -40.0f : v);
            trow[j] = -c;
        }
    }
#if NEDO_USE_ACCELERATE
    vvexpf(tbase, tbase, &count);
    for (int k = 0; k < count; ++k) base[k] = base[k] / (1.0f + tbase[k]);
#else
    for (int k = 0; k < count; ++k) base[k] = base[k] / (1.0f + nedo_expf(tbase[k]));
#endif
}

static void gelu_range(int start, int end, int W, float *data, const float *bias, float *tmp) {
    int count = (end - start) * W;
    float *base = data + (size_t)start * W;
    float *tbase = tmp + (size_t)start * W;
    const float c = 0.7978845608028654f;
    for (int i = start; i < end; ++i) {
        float *row = data + (size_t)i * W;
        float *trow = tmp + (size_t)i * W;
        for (int j = 0; j < W; ++j) {
            float v = row[j] + bias[j];
            row[j] = v;
            trow[j] = c * (v + 0.044715f * v * v * v);
        }
    }
#if NEDO_USE_ACCELERATE
    vvtanhf(tbase, tbase, &count);
    for (int k = 0; k < count; ++k) base[k] = 0.5f * base[k] * (1.0f + tbase[k]);
#else
    for (int k = 0; k < count; ++k) base[k] = 0.5f * base[k] * (1.0f + nedo_tanhf(tbase[k]));
#endif
}

static void layer_norm_range(
    int start, int end, int W, const float *in, const float *gamma, const float *beta, float *out
) {
    const float inv_w = 1.0f / (float)W;
    for (int i = start; i < end; ++i) {
        const float *row = in + (size_t)i * W;
        float *dst = out + (size_t)i * W;
        float mean = 0.0f;
        for (int j = 0; j < W; ++j) mean += row[j];
        mean *= inv_w;
        float var = 0.0f;
        for (int j = 0; j < W; ++j) {
            float d = row[j] - mean;
            var += d * d;
        }
        float inv_std = 1.0f / sqrtf(var * inv_w + 1e-5f);
        for (int j = 0; j < W; ++j) {
            dst[j] = (row[j] - mean) * inv_std * gamma[j] + beta[j];
        }
    }
}

#if NEDO_USE_GCD
static void parallel_for_chunks(int N, void (^body)(int start, int end)) {
#if NEDO_USE_GCD
    if (N >= 1024) {
        const int chunks = 8;
        int per = (N + chunks - 1) / chunks;
        dispatch_apply((size_t)chunks, dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^(size_t c) {
            int s = (int)c * per;
            int e = s + per;
            if (e > N) e = N;
            if (s < e) body(s, e);
        });
        return;
    }
#endif
    body(0, N);
}
#endif

static int nedo_num_threads(void) {
#ifdef _OPENMP
    return omp_get_max_threads();
#else
    return 1;
#endif
}

#if NEDO_USE_GCD
#define NEDO_PFOR(NN, s, e, ...) parallel_for_chunks((NN), ^(int s, int e) __VA_ARGS__)
#else
#define NEDO_PFOR(NN, s, e, ...) do { \
    int _pn = (NN); \
    int _pch = 1; \
    if (_pn >= 512) { _pch = nedo_num_threads() * 2; if (_pch < 1) _pch = 1; } \
    int _pper = (_pn + _pch - 1) / _pch; \
    _Pragma("omp parallel for schedule(static) if(_pch > 1)") \
    for (int _pc = 0; _pc < _pch; ++_pc) { \
        int s = _pc * _pper; int e = s + _pper; if (e > _pn) e = _pn; \
        if (s < e) __VA_ARGS__ \
    } \
} while (0)
#endif

NEDO_EXPORT int nedo_network_forward_d1(
    int N, int W,
    const float *grad_in,
    const float *last_grad,
    const float *last_update,
    const float *log_scale_in,
    const uint8_t *pinned,
    const int32_t *neighbors,
    const int32_t *row_ptr,
    const float *enc_w0, const float *enc_b0,
    const float *enc_w2, const float *enc_b2,
    const float *b0_n1_w, const float *b0_n1_b,
    const float *b0_proj_w, const float *b0_proj_b,
    const float *b0_n2_w, const float *b0_n2_b,
    const float *b0_mlp_w0, const float *b0_mlp_b0,
    const float *b0_mlp_w2, const float *b0_mlp_b2,
    const float *out_n_w, const float *out_n_b,
    const float *dir_w0, const float *dir_b0,
    const float *dir_w2, const float *dir_b2,
    const float *scl_w0, const float *scl_b0,
    const float *scl_w2, const float *scl_b2,
    float *raw_grad_out,
    float *update_out,
    float *log_scale_out
) {
    const float tiny = 1.17549435e-38f;
    float peak = 0.0f;
    int free_verts = 0;
    for (int i = 0; i < N; ++i) {
        if (pinned[i]) {
            raw_grad_out[i * 3 + 0] = 0.0f;
            raw_grad_out[i * 3 + 1] = 0.0f;
            raw_grad_out[i * 3 + 2] = 0.0f;
        } else {
            free_verts++;
            for (int c = 0; c < 3; ++c) {
                float v = grad_in[i * 3 + c];
                raw_grad_out[i * 3 + c] = v;
                float av = fabsf(v);
                if (av > peak) peak = av;
            }
        }
    }

    float denom_peak = peak > 0.0f ? peak : 1.0f;
    double sum_sq = 0.0;
    for (int i = 0; i < N * 3; ++i) {
        float s = raw_grad_out[i] / denom_peak;
        sum_sq += (double)s * (double)s;
    }
    int free_count = free_verts * 3;
    if (free_count < 1) free_count = 1;
    double mean_sq = sum_sq / (double)free_count;
    if (mean_sq < (double)tiny) mean_sq = (double)tiny;
    float grad_rms = peak * (float)sqrt(mean_sq);
    if (grad_rms < tiny) grad_rms = tiny;
    float inv_grms = 1.0f / grad_rms;

    float inv_uscale[3];
    for (int c = 0; c < 3; ++c) {
        float us = expf(log_scale_in[c]);
        if (us < tiny) us = tiny;
        inv_uscale[c] = 1.0f / us;
    }

    size_t sz_feat = (size_t)N * 9;
    size_t sz_w = (size_t)N * (size_t)W;
    size_t sz_4w = (size_t)N * (size_t)(4 * W);
    /* Extra sz_4w slice for thread-safe vForce scratch */
    float *buf = ensure_scratch(sz_feat + sz_w * 3 + sz_4w * 2 + (size_t)N * 3 + (size_t)W * 2);
    if (!buf) return -1;

    float *feat = buf;
    float *h = feat + sz_feat;
    float *tmp1 = h + sz_w;
    float *tmp2 = tmp1 + sz_w;
    float *mlp_mid = tmp2 + sz_w;
    float *vforce_tmp = mlp_mid + sz_4w;
    float *dir_out = vforce_tmp + sz_4w;
    float *pooled = dir_out + (size_t)N * 3;
    float *scl_mid = pooled + (size_t)W;

    float iu0 = inv_uscale[0], iu1 = inv_uscale[1], iu2 = inv_uscale[2];
    NEDO_PFOR(N, s, e, {
        float iu[3] = { iu0, iu1, iu2 };
        for (int i = s; i < e; ++i) {
            float *f = feat + (size_t)i * 9;
            int is_pin = pinned[i] ? 1 : 0;
            for (int c = 0; c < 3; ++c) {
                float rg = raw_grad_out[i * 3 + c];
                float lg = is_pin ? 0.0f : last_grad[i * 3 + c];
                float lu = is_pin ? 0.0f : last_update[i * 3 + c];
                f[c]     = 10.0f * tanhf((rg * inv_grms) * 0.1f);
                f[3 + c] = 10.0f * tanhf((lg * inv_grms) * 0.1f);
                f[6 + c] = 10.0f * tanhf((lu * iu[c]) * 0.1f);
            }
        }
    });

    /* Input encoder */
    sgemm_nn(N, W, 9, feat, enc_w0, tmp1);
    NEDO_PFOR(N, s, e, { silu_range(s, e, W, tmp1, enc_b0, vforce_tmp); });
    sgemm_nn(N, W, W, tmp1, enc_w2, h);
    NEDO_PFOR(N, s, e, {
        for (int i = s; i < e; ++i) {
            float *row = h + (size_t)i * W;
            for (int j = 0; j < W; ++j) row[j] += enc_b2[j];
        }
    });

    /* Block 0: LayerNorm -> CSR Neighbor Mean -> Projection -> Residual */
    NEDO_PFOR(N, s, e, { layer_norm_range(s, e, W, h, b0_n1_w, b0_n1_b, tmp1); });
    NEDO_PFOR(N, s, e, {
        for (int i = s; i < e; ++i) {
            int start = row_ptr[i];
            int end = row_ptr[i + 1];
            float inv_deg = 1.0f / (float)(end > start ? (end - start) : 1);
            float *dst = tmp2 + (size_t)i * W;
            memset(dst, 0, (size_t)W * sizeof(float));
            for (int edge = start; edge < end; ++edge) {
                const float *src = tmp1 + (size_t)neighbors[edge] * W;
                for (int j = 0; j < W; ++j) dst[j] += src[j];
            }
            for (int j = 0; j < W; ++j) dst[j] *= inv_deg;
        }
    });
    sgemm_nn(N, W, W, tmp2, b0_proj_w, tmp1);
    NEDO_PFOR(N, s, e, {
        for (int i = s; i < e; ++i) {
            float *hi = h + (size_t)i * W;
            const float *pi = tmp1 + (size_t)i * W;
            for (int j = 0; j < W; ++j) hi[j] += pi[j] + b0_proj_b[j];
        }
    });

    /* Block 0 MLP */
    NEDO_PFOR(N, s, e, { layer_norm_range(s, e, W, h, b0_n2_w, b0_n2_b, tmp1); });
    sgemm_nn(N, 4 * W, W, tmp1, b0_mlp_w0, mlp_mid);
    NEDO_PFOR(N, s, e, { gelu_range(s, e, 4 * W, mlp_mid, b0_mlp_b0, vforce_tmp); });
    sgemm_nn(N, W, 4 * W, mlp_mid, b0_mlp_w2, tmp1);
    NEDO_PFOR(N, s, e, {
        for (int i = s; i < e; ++i) {
            float *hi = h + (size_t)i * W;
            const float *mi = tmp1 + (size_t)i * W;
            for (int j = 0; j < W; ++j) hi[j] += mi[j] + b0_mlp_b2[j];
        }
    });

    /* Output LayerNorm */
    NEDO_PFOR(N, s, e, { layer_norm_range(s, e, W, h, out_n_w, out_n_b, tmp1); });

    /* Direction head */
    sgemm_nn(N, W, W, tmp1, dir_w0, tmp2);
    NEDO_PFOR(N, s, e, { silu_range(s, e, W, tmp2, dir_b0, vforce_tmp); });
    sgemm_nn(N, 3, W, tmp2, dir_w2, dir_out);

    /* Scale head on mean-pooled features */
    memset(pooled, 0, (size_t)W * sizeof(float));
    float inv_n = 1.0f / (float)(N > 0 ? N : 1);
    for (int i = 0; i < N; ++i) {
        const float *row = tmp1 + (size_t)i * W;
        for (int j = 0; j < W; ++j) pooled[j] += row[j];
    }
    for (int j = 0; j < W; ++j) pooled[j] *= inv_n;

    sgemm_nn(1, W, W, pooled, scl_w0, scl_mid);
    for (int j = 0; j < W; ++j) scl_mid[j] = silu_f(scl_mid[j] + scl_b0[j]);

    float ctrl_raw[3];
    sgemm_nn(1, 3, W, scl_mid, scl_w2, ctrl_raw);
    float se0, se1, se2;
    {
        float scale_exp[3];
        for (int c = 0; c < 3; ++c) {
            float ctrl = 2.0f * tanhf((ctrl_raw[c] + scl_b2[c]) * 0.5f) - 1.0f;
            float ls = log_scale_in[c] + ctrl;
            if (ls < -20.0f) ls = -20.0f;
            log_scale_out[c] = ls;
            scale_exp[c] = expf(ls);
        }
        se0 = scale_exp[0]; se1 = scale_exp[1]; se2 = scale_exp[2];
    }

    NEDO_PFOR(N, s, e, {
        float se[3] = { se0, se1, se2 };
        for (int i = s; i < e; ++i) {
            for (int c = 0; c < 3; ++c) {
                float d = tanhf(dir_out[i * 3 + c] + dir_b2[c]);
                update_out[i * 3 + c] = se[c] * d;
            }
        }
    });

    return 0;
}

NEDO_EXPORT void nedo_set_num_threads(int n) {
#ifdef _OPENMP
    omp_set_num_threads(n > 0 ? n : omp_get_num_procs());
#else
    (void)n;
#endif
}

NEDO_EXPORT int nedo_get_num_threads(void) {
#ifdef _OPENMP
    return omp_get_max_threads();
#else
    return 1;
#endif
}

NEDO_EXPORT const char *nedo_backend_info(void) {
#if NEDO_USE_ACCELERATE && NEDO_USE_GCD
    return "Native C99 + Accelerate BLAS + GCD Multi-Core";
#elif NEDO_USE_ACCELERATE
    return "Native C99 + Apple Accelerate BLAS";
#elif defined(_OPENMP)
    return "Native C99 + OpenMP Multi-Core";
#else
    return "Native C99";
#endif
}

/* =========================================================================
 * 8. Collider proximity query (replaces the NumPy grid + closest-point pass)
 *    For each point: closest point on any triangle within `radius`.
 * ========================================================================= */
typedef struct { int64_t key; int32_t tri; } nedo_cell_entry;

static int nedo_cmp_entry(const void *a, const void *b) {
    int64_t ka = ((const nedo_cell_entry *)a)->key, kb = ((const nedo_cell_entry *)b)->key;
    return (ka > kb) - (ka < kb);
}

static inline int64_t nedo_cell_key(int64_t i, int64_t j, int64_t k) {
    return ((i + (1 << 20)) << 42) | ((j + (1 << 20)) << 21) | (k + (1 << 20));
}

static inline void nedo_closest_on_tri(const float *p, const float *a, const float *b, const float *c, float *out) {
    float ab[3], ac[3], ap[3];
    for (int i = 0; i < 3; ++i) { ab[i] = b[i] - a[i]; ac[i] = c[i] - a[i]; ap[i] = p[i] - a[i]; }
    float d1 = ab[0]*ap[0] + ab[1]*ap[1] + ab[2]*ap[2];
    float d2 = ac[0]*ap[0] + ac[1]*ap[1] + ac[2]*ap[2];
    if (d1 <= 0.0f && d2 <= 0.0f) { for (int i = 0; i < 3; ++i) out[i] = a[i]; return; }
    float bp[3]; for (int i = 0; i < 3; ++i) bp[i] = p[i] - b[i];
    float d3 = ab[0]*bp[0] + ab[1]*bp[1] + ab[2]*bp[2];
    float d4 = ac[0]*bp[0] + ac[1]*bp[1] + ac[2]*bp[2];
    if (d3 >= 0.0f && d4 <= d3) { for (int i = 0; i < 3; ++i) out[i] = b[i]; return; }
    float vc = d1 * d4 - d3 * d2;
    if (vc <= 0.0f && d1 >= 0.0f && d3 <= 0.0f) {
        float v = d1 / fmaxf(d1 - d3, 1e-12f);
        for (int i = 0; i < 3; ++i) out[i] = a[i] + v * ab[i]; return;
    }
    float cp[3]; for (int i = 0; i < 3; ++i) cp[i] = p[i] - c[i];
    float d5 = ab[0]*cp[0] + ab[1]*cp[1] + ab[2]*cp[2];
    float d6 = ac[0]*cp[0] + ac[1]*cp[1] + ac[2]*cp[2];
    if (d6 >= 0.0f && d5 <= d6) { for (int i = 0; i < 3; ++i) out[i] = c[i]; return; }
    float vb = d5 * d2 - d1 * d6;
    if (vb <= 0.0f && d2 >= 0.0f && d6 <= 0.0f) {
        float w = d2 / fmaxf(d2 - d6, 1e-12f);
        for (int i = 0; i < 3; ++i) out[i] = a[i] + w * ac[i]; return;
    }
    float va = d3 * d6 - d5 * d4;
    if (va <= 0.0f && (d4 - d3) >= 0.0f && (d5 - d6) >= 0.0f) {
        float w = (d4 - d3) / fmaxf((d4 - d3) + (d5 - d6), 1e-12f);
        for (int i = 0; i < 3; ++i) out[i] = b[i] + w * (c[i] - b[i]); return;
    }
    float denom = 1.0f / fmaxf(va + vb + vc, 1e-12f);
    float v = vb * denom, w = vc * denom;
    for (int i = 0; i < 3; ++i) out[i] = a[i] + ab[i] * v + ac[i] * w;
}

typedef struct {
    int T, nbig; int64_t total; float cell, inv, radius;
    float *verts; int32_t *tris; float *fn;
    nedo_cell_entry *ent; int32_t *big;
} nedo_tri_grid;

NEDO_EXPORT void nedo_grid_free(void *h) {
    nedo_tri_grid *g = (nedo_tri_grid *)h;
    if (!g) return;
    free(g->verts); free(g->tris); free(g->fn); free(g->ent); free(g->big); free(g);
}

/* Build a reusable triangle grid (copies the mesh). radius = max query radius. */
NEDO_EXPORT void *nedo_grid_build(int V, const float *verts, int T, const int32_t *tris, float radius, float cell) {
    if (cell < 1e-4f) cell = 1e-4f;
    nedo_tri_grid *g = (nedo_tri_grid *)calloc(1, sizeof(nedo_tri_grid));
    if (!g) return NULL;
    g->T = T; g->cell = cell; g->inv = 1.0f / cell; g->radius = radius;
    g->verts = (float *)malloc((size_t)(V > 0 ? V : 1) * 3 * sizeof(float));
    g->tris = (int32_t *)malloc((size_t)(T > 0 ? T : 1) * 3 * sizeof(int32_t));
    g->fn = (float *)malloc((size_t)(T > 0 ? T : 1) * 3 * sizeof(float));
    int32_t *lo3 = (int32_t *)malloc((size_t)(T > 0 ? T : 1) * 6 * sizeof(int32_t));
    int32_t *cnt = (int32_t *)malloc((size_t)(T > 0 ? T : 1) * sizeof(int32_t));
    if (!g->verts || !g->tris || !g->fn || !lo3 || !cnt) { free(lo3); free(cnt); nedo_grid_free(g); return NULL; }
    memcpy(g->verts, verts, (size_t)V * 3 * sizeof(float));
    memcpy(g->tris, tris, (size_t)T * 3 * sizeof(int32_t));
    const float inv = g->inv;
    int64_t total = 0; int nbig = 0;
    for (int t = 0; t < T; ++t) {
        const float *a = verts + 3 * tris[3*t], *b = verts + 3 * tris[3*t+1], *c = verts + 3 * tris[3*t+2];
        float u[3] = {b[0]-a[0], b[1]-a[1], b[2]-a[2]}, v[3] = {c[0]-a[0], c[1]-a[1], c[2]-a[2]}, n[3];
        cross3(u, v, n);
        float ln = sqrtf(n[0]*n[0] + n[1]*n[1] + n[2]*n[2]); ln = ln > 1e-12f ? 1.0f / ln : 0.0f;
        g->fn[3*t] = n[0] * ln; g->fn[3*t+1] = n[1] * ln; g->fn[3*t+2] = n[2] * ln;
        int64_t span = 1;
        for (int k = 0; k < 3; ++k) {
            float mn = fminf(a[k], fminf(b[k], c[k])) - radius, mx = fmaxf(a[k], fmaxf(b[k], c[k])) + radius;
            int32_t l = (int32_t)floorf(mn * inv), h = (int32_t)floorf(mx * inv);
            lo3[6*t+k] = l; lo3[6*t+3+k] = h;
            span *= (int64_t)(h - l + 1);
        }
        if (span > 512) { cnt[t] = -1; nbig++; } else { cnt[t] = (int32_t)span; total += span; }
    }
    g->ent = (nedo_cell_entry *)malloc((size_t)(total > 0 ? total : 1) * sizeof(nedo_cell_entry));
    g->big = (int32_t *)malloc((size_t)(nbig > 0 ? nbig : 1) * sizeof(int32_t));
    if (!g->ent || !g->big) { free(lo3); free(cnt); nedo_grid_free(g); return NULL; }
    int64_t e = 0; int nb = 0;
    for (int t = 0; t < T; ++t) {
        if (cnt[t] < 0) { g->big[nb++] = t; continue; }
        for (int32_t i = lo3[6*t]; i <= lo3[6*t+3]; ++i)
            for (int32_t j = lo3[6*t+1]; j <= lo3[6*t+4]; ++j)
                for (int32_t k = lo3[6*t+2]; k <= lo3[6*t+5]; ++k) {
                    g->ent[e].key = nedo_cell_key(i, j, k); g->ent[e].tri = t; ++e;
                }
    }
    qsort(g->ent, (size_t)total, sizeof(nedo_cell_entry), nedo_cmp_entry);
    g->total = total; g->nbig = nb;
    free(lo3); free(cnt);
    return g;
}

/* Query a grid; radius must be <= the build radius. Returns hit count. */
NEDO_EXPORT int nedo_grid_query(void *h, int N, const float *pts, float radius,
                                float *out_cp, float *out_fn, int32_t *out_face, float *out_dist) {
    nedo_tri_grid *g = (nedo_tri_grid *)h;
    if (!g) return -1;
    const float inv = g->inv;
    const nedo_cell_entry *ent = g->ent;
    const int64_t total = g->total;
    int hits = 0;
    #pragma omp parallel for schedule(dynamic, 64) reduction(+:hits) if(N >= 4096)
    for (int i = 0; i < N; ++i) {
        const float *p = pts + 3 * i;
        float best = radius * radius, bcp[3] = {0, 0, 0};
        int32_t bf = -1;
        int64_t key = nedo_cell_key((int64_t)floorf(p[0] * inv), (int64_t)floorf(p[1] * inv), (int64_t)floorf(p[2] * inv));
        int64_t lo = 0, hi = total;
        while (lo < hi) { int64_t m = (lo + hi) >> 1; if (ent[m].key < key) lo = m + 1; else hi = m; }
        for (int pass = 0; pass < 2; ++pass) {
            int64_t s = pass == 0 ? lo : 0, end = pass == 0 ? total : g->nbig;
            for (int64_t q = s; q < end; ++q) {
                int32_t t;
                if (pass == 0) { if (ent[q].key != key) break; t = ent[q].tri; }
                else t = g->big[q];
                const int32_t *tv = g->tris + 3 * t;
                float cp[3];
                nedo_closest_on_tri(p, g->verts + 3 * tv[0], g->verts + 3 * tv[1], g->verts + 3 * tv[2], cp);
                float dx = p[0]-cp[0], dy = p[1]-cp[1], dz = p[2]-cp[2];
                float d2 = dx*dx + dy*dy + dz*dz;
                if (d2 <= best) { best = d2; bf = t; bcp[0] = cp[0]; bcp[1] = cp[1]; bcp[2] = cp[2]; }
            }
        }
        out_face[i] = bf;
        if (bf >= 0) {
            for (int k = 0; k < 3; ++k) { out_cp[3*i+k] = bcp[k]; out_fn[3*i+k] = g->fn[3*bf+k]; }
            out_dist[i] = sqrtf(best);
            hits++;
        } else {
            out_dist[i] = 1e30f;
        }
    }
    return hits;
}

/* Two-sided query (deformable bodies): per point the closest triangle (slot 0) and the closest
   triangle whose normal faces against it (slot 1: the other side of a pinch). out_* hold 2 entries
   per point; out_face = -1 for an empty slot. Returns the number of filled slots. */
NEDO_EXPORT int nedo_grid_query2(void *h, int N, const float *pts, float radius, float opp_cos,
                                 float *out_cp, int32_t *out_face, float *out_dist) {
    nedo_tri_grid *g = (nedo_tri_grid *)h;
    if (!g) return -1;
    const float inv = g->inv;
    const nedo_cell_entry *ent = g->ent;
    const int64_t total = g->total;
    int hits = 0;
    #pragma omp parallel for schedule(dynamic, 64) reduction(+:hits) if(N >= 2048)
    for (int i = 0; i < N; ++i) {
        const float *p = pts + 3 * i;
        int64_t key = nedo_cell_key((int64_t)floorf(p[0] * inv), (int64_t)floorf(p[1] * inv), (int64_t)floorf(p[2] * inv));
        int64_t lo = 0, hi = total;
        while (lo < hi) { int64_t m = (lo + hi) >> 1; if (ent[m].key < key) lo = m + 1; else hi = m; }
        float best[2] = {radius * radius, radius * radius}, bcp[2][3] = {{0, 0, 0}, {0, 0, 0}};
        int32_t bf[2] = {-1, -1};
        for (int slot = 0; slot < 2; ++slot) {
            if (slot == 1 && bf[0] < 0) break;
            const float *n0 = slot == 1 ? g->fn + 3 * bf[0] : NULL;
            for (int pass = 0; pass < 2; ++pass) {
                int64_t s0 = pass == 0 ? lo : 0, end = pass == 0 ? total : g->nbig;
                for (int64_t q = s0; q < end; ++q) {
                    int32_t t;
                    if (pass == 0) { if (ent[q].key != key) break; t = ent[q].tri; }
                    else t = g->big[q];
                    if (n0) {
                        const float *n1 = g->fn + 3 * t;
                        if (n0[0]*n1[0] + n0[1]*n1[1] + n0[2]*n1[2] >= opp_cos) continue;
                    }
                    const int32_t *tv = g->tris + 3 * t;
                    float cp[3];
                    nedo_closest_on_tri(p, g->verts + 3 * tv[0], g->verts + 3 * tv[1], g->verts + 3 * tv[2], cp);
                    float dx = p[0]-cp[0], dy = p[1]-cp[1], dz = p[2]-cp[2];
                    float d2 = dx*dx + dy*dy + dz*dz;
                    if (d2 <= best[slot]) { best[slot] = d2; bf[slot] = t; bcp[slot][0] = cp[0]; bcp[slot][1] = cp[1]; bcp[slot][2] = cp[2]; }
                }
            }
        }
        for (int slot = 0; slot < 2; ++slot) {
            out_face[2*i+slot] = bf[slot];
            if (bf[slot] >= 0) {
                for (int k = 0; k < 3; ++k) out_cp[6*i+3*slot+k] = bcp[slot][k];
                out_dist[2*i+slot] = sqrtf(best[slot]);
                hits++;
            } else out_dist[2*i+slot] = 1e30f;
        }
    }
    return hits;
}

/* Returns number of hits; out_face[i] = -1 when nothing is within radius. */
NEDO_EXPORT int nedo_closest_tris(
    int N, const float *pts, int V, const float *verts, int T, const int32_t *tris,
    float radius, float cell,
    float *out_cp, float *out_fn, int32_t *out_face, float *out_dist
) {
    (void)V;
    if (cell < 1e-4f) cell = 1e-4f;
    const float inv = 1.0f / cell;
    /* count cell entries */
    int64_t total = 0;
    int nbig = 0;
    int32_t *cnt = (int32_t *)malloc((size_t)(T > 0 ? T : 1) * sizeof(int32_t));
    int32_t *lo3 = (int32_t *)malloc((size_t)(T > 0 ? T : 1) * 6 * sizeof(int32_t));
    if (!cnt || !lo3) { free(cnt); free(lo3); return -1; }
    for (int t = 0; t < T; ++t) {
        const float *a = verts + 3 * tris[3*t], *b = verts + 3 * tris[3*t+1], *c = verts + 3 * tris[3*t+2];
        int64_t span = 1;
        for (int k = 0; k < 3; ++k) {
            float mn = fminf(a[k], fminf(b[k], c[k])) - radius, mx = fmaxf(a[k], fmaxf(b[k], c[k])) + radius;
            int32_t l = (int32_t)floorf(mn * inv), h = (int32_t)floorf(mx * inv);
            lo3[6*t+k] = l; lo3[6*t+3+k] = h;
            span *= (int64_t)(h - l + 1);
        }
        if (span > 512) { cnt[t] = -1; nbig++; } else { cnt[t] = (int32_t)span; total += span; }
    }
    nedo_cell_entry *ent = (nedo_cell_entry *)malloc((size_t)(total > 0 ? total : 1) * sizeof(nedo_cell_entry));
    int32_t *big = (int32_t *)malloc((size_t)(nbig > 0 ? nbig : 1) * sizeof(int32_t));
    if (!ent || !big) { free(cnt); free(lo3); free(ent); free(big); return -1; }
    int64_t e = 0; int nb = 0;
    for (int t = 0; t < T; ++t) {
        if (cnt[t] < 0) { big[nb++] = t; continue; }
        for (int32_t i = lo3[6*t]; i <= lo3[6*t+3]; ++i)
            for (int32_t j = lo3[6*t+1]; j <= lo3[6*t+4]; ++j)
                for (int32_t k = lo3[6*t+2]; k <= lo3[6*t+5]; ++k) {
                    ent[e].key = nedo_cell_key(i, j, k); ent[e].tri = t; ++e;
                }
    }
    qsort(ent, (size_t)total, sizeof(nedo_cell_entry), nedo_cmp_entry);

    int hits = 0;
    #pragma omp parallel for schedule(dynamic, 64) reduction(+:hits) if(N >= 2048)
    for (int i = 0; i < N; ++i) {
        const float *p = pts + 3 * i;
        float best = radius * radius, bcp[3] = {0, 0, 0};
        int32_t bf = -1;
        int64_t key = nedo_cell_key((int64_t)floorf(p[0] * inv), (int64_t)floorf(p[1] * inv), (int64_t)floorf(p[2] * inv));
        /* lower bound */
        int64_t lo = 0, hi = total;
        while (lo < hi) { int64_t m = (lo + hi) >> 1; if (ent[m].key < key) lo = m + 1; else hi = m; }
        for (int pass = 0; pass < 2; ++pass) {
            int64_t s = pass == 0 ? lo : 0, end = pass == 0 ? total : nb;
            for (int64_t q = s; q < end; ++q) {
                int32_t t;
                if (pass == 0) { if (ent[q].key != key) break; t = ent[q].tri; }
                else t = big[q];
                const float *a = verts + 3 * tris[3*t], *b = verts + 3 * tris[3*t+1], *c = verts + 3 * tris[3*t+2];
                float cp[3];
                nedo_closest_on_tri(p, a, b, c, cp);
                float dx = p[0]-cp[0], dy = p[1]-cp[1], dz = p[2]-cp[2];
                float d2 = dx*dx + dy*dy + dz*dz;
                if (d2 <= best) { best = d2; bf = t; bcp[0] = cp[0]; bcp[1] = cp[1]; bcp[2] = cp[2]; }
            }
        }
        out_face[i] = bf;
        if (bf >= 0) {
            const float *a = verts + 3 * tris[3*bf], *b = verts + 3 * tris[3*bf+1], *c = verts + 3 * tris[3*bf+2];
            float u[3] = {b[0]-a[0], b[1]-a[1], b[2]-a[2]}, v[3] = {c[0]-a[0], c[1]-a[1], c[2]-a[2]};
            float n[3]; cross3(u, v, n);
            float ln = sqrtf(n[0]*n[0] + n[1]*n[1] + n[2]*n[2]); ln = ln > 1e-12f ? 1.0f / ln : 0.0f;
            for (int k = 0; k < 3; ++k) { out_cp[3*i+k] = bcp[k]; out_fn[3*i+k] = n[k] * ln; }
            out_dist[i] = sqrtf(best);
            hits++;
        } else {
            out_dist[i] = 1e30f;
        }
    }
    free(cnt); free(lo3); free(ent); free(big);
    return hits;
}

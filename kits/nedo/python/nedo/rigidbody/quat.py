# SPDX-License-Identifier: GPL-3.0-or-later
"""Quaternions as (x, y, z, w) rows, vectorised over the leading axis.

The formulas follow newton-neural's (Apache-2.0) so that the rigid network sees the numbers it trained with.
"""

from __future__ import annotations

import numpy as np

_EPS = 1.0e-24


def cross(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    """``np.cross`` of [..., 3] arrays without its per-call overhead."""
    a, b = np.broadcast_arrays(a, b)
    out = np.empty(a.shape, dtype=np.result_type(a, b))
    out[..., 0] = a[..., 1] * b[..., 2] - a[..., 2] * b[..., 1]
    out[..., 1] = a[..., 2] * b[..., 0] - a[..., 0] * b[..., 2]
    out[..., 2] = a[..., 0] * b[..., 1] - a[..., 1] * b[..., 0]
    return out


def mul(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    ax, ay, az, aw = a[..., 0], a[..., 1], a[..., 2], a[..., 3]
    bx, by, bz, bw = b[..., 0], b[..., 1], b[..., 2], b[..., 3]
    return np.stack(
        (
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ),
        -1,
    )


def conj(q: np.ndarray) -> np.ndarray:
    return np.concatenate((-q[..., :3], q[..., 3:]), -1)


def rotate(q: np.ndarray, v: np.ndarray) -> np.ndarray:
    """``v`` turned by ``q``; ``q`` need not have length 1."""
    u, w = q[..., :3], q[..., 3:]
    t = 2.0 * cross(u, v)
    return v + w * t + cross(u, t)


def rotate_inv(q: np.ndarray, v: np.ndarray) -> np.ndarray:
    return rotate(conj(q), v)


def relative(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    """The rotation ``inverse(a) * b``, with a vector part of exactly zero for equal orientations."""
    b = np.where((a * b).sum(-1, keepdims=True) < 0.0, -b, b)
    delta = mul(conj(a), b - a)
    return np.concatenate((delta[..., :3], (a * b).sum(-1, keepdims=True)), -1)


def exp(r: np.ndarray) -> np.ndarray:
    """Rotation vector to unit quaternion."""
    angle = np.sqrt((r * r).sum(-1, keepdims=True) + _EPS)
    return np.concatenate((r * (np.sin(0.5 * angle) / angle), np.cos(0.5 * angle)), -1)


def log(q: np.ndarray) -> np.ndarray:
    """Unit quaternion to rotation vector, angle in [0, pi]."""
    q = np.where(q[..., 3:] < 0.0, -q, q)
    v = q[..., :3]
    norm = np.sqrt((v * v).sum(-1, keepdims=True) + _EPS)
    return v * (2.0 * np.arctan2(norm, q[..., 3:]) / norm)


def normalize(q: np.ndarray) -> np.ndarray:
    return q / np.linalg.norm(q, axis=-1, keepdims=True)


def to_matrix(q: np.ndarray) -> np.ndarray:
    """Rotation matrices [..., 3, 3] that turn column vectors."""
    q = normalize(q)
    x, y, z, w = q[..., 0], q[..., 1], q[..., 2], q[..., 3]
    return np.stack(
        (
            np.stack((1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)), -1),
            np.stack((2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)), -1),
            np.stack((2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)), -1),
        ),
        -2,
    )


def from_matrix(m: np.ndarray) -> np.ndarray:
    """Unit quaternion of a rotation matrix [3, 3] (one matrix)."""
    m = np.asarray(m, dtype=np.float64)
    trace = m[0, 0] + m[1, 1] + m[2, 2]
    if trace > 0.0:
        s = 2.0 * np.sqrt(trace + 1.0)
        q = [(m[2, 1] - m[1, 2]) / s, (m[0, 2] - m[2, 0]) / s, (m[1, 0] - m[0, 1]) / s, 0.25 * s]
    elif m[0, 0] > m[1, 1] and m[0, 0] > m[2, 2]:
        s = 2.0 * np.sqrt(1.0 + m[0, 0] - m[1, 1] - m[2, 2])
        q = [0.25 * s, (m[0, 1] + m[1, 0]) / s, (m[0, 2] + m[2, 0]) / s, (m[2, 1] - m[1, 2]) / s]
    elif m[1, 1] > m[2, 2]:
        s = 2.0 * np.sqrt(1.0 + m[1, 1] - m[0, 0] - m[2, 2])
        q = [(m[0, 1] + m[1, 0]) / s, 0.25 * s, (m[1, 2] + m[2, 1]) / s, (m[0, 2] - m[2, 0]) / s]
    else:
        s = 2.0 * np.sqrt(1.0 + m[2, 2] - m[0, 0] - m[1, 1])
        q = [(m[0, 2] + m[2, 0]) / s, (m[1, 2] + m[2, 1]) / s, 0.25 * s, (m[1, 0] - m[0, 1]) / s]
    q = np.array(q)
    return q / np.linalg.norm(q)


def skew(v: np.ndarray) -> np.ndarray:
    x, y, z = v[..., 0], v[..., 1], v[..., 2]
    o = np.zeros_like(x)
    return np.stack((np.stack((o, -z, y), -1), np.stack((z, o, -x), -1), np.stack((-y, x, o), -1)), -2)


def left_jacobian_inverse_transpose(kappa: np.ndarray) -> np.ndarray:
    """``J_l(kappa)^-T`` [..., 3, 3]: maps dE/dkappa to the derivative by a left (world) turn of the second frame.

    For ``rel = A^T B`` and ``B <- exp(d) B``, ``d log(rel) = J_l^-1(kappa) A^T d``.
    """
    theta2 = (kappa * kappa).sum(-1)
    theta = np.sqrt(theta2)
    k = skew(kappa)
    small = theta2 < 1.0e-6
    safe = np.where(small, 1.0, theta)
    c = np.where(
        small,
        1.0 / 12.0 + theta2 / 720.0,
        1.0 / (safe * safe) - (1.0 + np.cos(safe)) / (2.0 * safe * np.sin(np.where(small, 1.0, safe))),
    )
    eye = np.broadcast_to(np.eye(3), k.shape)
    # J_l^-1 = I - K/2 + c K^2, so its transpose is I + K/2 + c K^2.
    return eye + 0.5 * k + c[..., None, None] * (k @ k)

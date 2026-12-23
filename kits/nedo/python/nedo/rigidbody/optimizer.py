# SPDX-License-Identifier: GPL-3.0-or-later
"""The learned optimizer of NeDO rigid: inputs, network call, step and history, after newton-neural's
``NeDORigid`` and its kernels (Copyright The Newton Developers, Apache-2.0).

One node per body, one edge per joint between two bodies. A body's inputs are its gradient and the
(gradient, direction) pairs of the last ``history_window`` iterations, each a 6-vector (translation, rotation) in the
body frame. Gradients are divided by their RMS over the free bodies of the body's object (its articulation).
"""

from __future__ import annotations

import numpy as np

from . import quat
from .network import SOFT_CLIP, Graph, RigidNetwork

_TINY = float(np.finfo(np.float32).tiny)


def soft_clip(value: np.ndarray) -> np.ndarray:
    return SOFT_CLIP * np.tanh(value / SOFT_CLIP)


def rigid_features(gradient, last_gradient, last_update, older, free, body_object, object_count):
    """Node inputs [N, 6 + 12 window]; a kinematic body gets zeros. ``gradient`` is zero on kinematic bodies."""
    gradient = np.where(free[:, None], gradient, 0.0)
    triples = gradient.reshape(-1, 2, 3)
    peak = np.zeros((object_count, 2))
    np.maximum.at(peak, body_object, np.abs(triples).max(-1))
    divisor = np.where(peak > 0.0, peak, 1.0)[body_object]
    scaled = triples / divisor[:, :, None]
    squares = np.zeros((object_count, 2))
    np.add.at(squares, body_object, (scaled * scaled).sum(-1))
    count = np.zeros(object_count)
    np.add.at(count, body_object, free.astype(np.float64))
    rms = peak * np.sqrt(squares / (3.0 * np.maximum(count, 1.0))[:, None])
    rms = np.maximum(rms[body_object], _TINY).repeat(3, axis=-1)
    slots = [last_gradient, last_update]
    if older is not None and older.shape[1]:
        slots.append(older)
    slots = np.concatenate(slots, -1)
    channels = [soft_clip(gradient / rms)]
    for start in range(0, slots.shape[1], 12):
        channels.append(soft_clip(slots[:, start:start + 6] / rms))
        channels.append(soft_clip(slots[:, start + 6:start + 12]))
    return np.where(free[:, None], np.concatenate(channels, -1), 0.0)


class RigidOptimizer:
    """State of NeDO rigid for one set of bodies.

    ``pairs`` [M, 2]: the body pairs of the joints; ``free`` [N]: bodies the solver moves; ``body_object`` [N]:
    the articulation of each body (the RMS group); ``group`` [N]: the step-scale group (one per world in training).
    """

    def __init__(self, network: RigidNetwork, pairs, free, body_object, group=None):
        self.network = network
        self.free = np.asarray(free, dtype=bool)
        n = len(self.free)
        self.body_object = np.asarray(body_object, dtype=np.int64)
        self.object_count = int(self.body_object.max()) + 1 if n else 0
        group = np.zeros(n, dtype=np.int64) if group is None else np.asarray(group, dtype=np.int64)
        self.graph = Graph(pairs, n, group)
        window = network.history_window
        self.last_gradient = np.zeros((n, 6))
        self.last_update = np.zeros((n, 6))
        self.older = np.zeros((n, 12 * (window - 1)))
        self.initial_log_scale = np.tile(network.initial_log_scale.astype(np.float64), (self.graph.group_count, 1))
        self.log_scale = self.initial_log_scale.copy()
        self.rotation = np.tile([0.0, 0.0, 0.0, 1.0], (n, 1))
        self._gradient = np.zeros((n, 6))
        self._direction = np.zeros((n, 6))
        self._proposed = np.zeros((n, 6))
        self._new_log_scale = self.log_scale.copy()

    def start_step(self) -> None:
        """``history_at_step_start = "carry"``: keep the history, bring the step scale back inside its bounds."""
        r = self.network.carry_radius
        self.log_scale = np.clip(self.log_scale, self.initial_log_scale - r, self.initial_log_scale + r)

    def transport(self, q: np.ndarray) -> None:
        """Express the stored vectors in the body frames of ``q`` (they were in those of ``self.rotation``)."""
        rel = quat.relative(q, self.rotation)
        for name in ("last_gradient", "last_update", "older"):
            value = getattr(self, name)
            if value.shape[1]:
                parts = value.reshape(len(value), -1, 3)
                turned = quat.rotate(rel[:, None, :], parts)
                setattr(self, name, turned.reshape(value.shape))
        self.rotation = q.copy()

    def iterate(self, q: np.ndarray, force: np.ndarray, torque: np.ndarray, first: bool) -> np.ndarray:
        """The update [N, 6] (centre-of-mass translation, rotation vector; world frame) from the forces at ``q``."""
        if first:
            self.start_step()
        self.transport(q)
        gradient = np.concatenate((-quat.rotate_inv(q, force), -quat.rotate_inv(q, torque)), -1)
        self._gradient = np.where(self.free[:, None], gradient, 0.0)
        features = rigid_features(
            self._gradient, self.last_gradient, self.last_update, self.older, self.free, self.body_object,
            self.object_count,
        )
        direction, new_log_scale = self.network.forward(features, self.graph, self.log_scale.astype(np.float32))
        direction = np.where(self.free[:, None], direction.astype(np.float64), 0.0)
        self._direction = direction
        self._new_log_scale = new_log_scale.astype(np.float64)
        scale = np.exp(self._new_log_scale)[self.graph.group]
        proposed = np.concatenate(
            (quat.rotate(q, scale[:, :1] * direction[:, :3]), quat.rotate(q, scale[:, 1:] * direction[:, 3:])), -1
        )
        finite = np.isfinite(proposed).all(-1) & self.free
        self._proposed = np.where(finite[:, None], proposed, 0.0)
        return self._proposed

    def commit(self) -> None:
        """Store this iteration's gradient and direction; a group with a value that is not finite starts over."""
        bad = ~np.isfinite(self._new_log_scale).all(-1)
        rows = ~(np.isfinite(self._gradient).all(-1) & np.isfinite(self._direction).all(-1))
        bad[self.graph.group[rows]] = True
        window = self.older.shape[1]
        if window:
            self.older = np.concatenate((self.last_gradient, self.last_update, self.older[:, : window - 12]), -1)
        self.last_gradient = self._gradient.copy()
        self.last_update = self._direction.copy()
        self.log_scale = np.where(bad[:, None], self.initial_log_scale, self._new_log_scale)
        if bad.any():
            rows = bad[self.graph.group]
            for name in ("last_gradient", "last_update", "older"):
                getattr(self, name)[rows] = 0.0

# SPDX-License-Identifier: GPL-3.0-or-later
"""The rigid network of NeDO rigid in NumPy, and the loader of its weights.

A re-implementation of ``NeDONetwork`` of newton-neural (Copyright The Newton Developers, Apache-2.0): an encoder,
``depth`` neighbour-mean blocks over the joint graph, an output norm, a direction head per body and a step-scale
head per normalisation group. The weights are not part of this kit; the user picks a file.
"""

from __future__ import annotations

import io
import json
import math
import zipfile
from pathlib import Path
from typing import Any

import numpy as np

SOFT_CLIP = 10.0
SETTINGS = (
    "input_size", "width", "vector_size", "scale_size", "depth", "initial_scale", "history_window",
    "initial_rotational_scale", "scale_carry_ratio", "scale_response",
)

_P = 0.3275911
_A = (0.254829592, -0.284496736, 1.421413741, -1.453152027, 1.061405429)


def erf(x: np.ndarray) -> np.ndarray:
    """Abramowitz and Stegun 7.1.26, absolute error below 1.5e-7 (below float32 rounding of GELU's output)."""
    sign = np.sign(x)
    a = np.abs(x)
    t = 1.0 / (1.0 + _P * a)
    poly = t * (_A[0] + t * (_A[1] + t * (_A[2] + t * (_A[3] + t * _A[4]))))
    return sign * (1.0 - poly * np.exp(-a * a))


def gelu(x: np.ndarray) -> np.ndarray:
    return 0.5 * x * (1.0 + erf(x / math.sqrt(2.0)))


def silu(x: np.ndarray) -> np.ndarray:
    return x / (1.0 + np.exp(-x))


def layer_norm(x: np.ndarray, weight: np.ndarray, bias: np.ndarray, eps: float = 1.0e-5) -> np.ndarray:
    mean = x.mean(-1, keepdims=True)
    var = ((x - mean) ** 2).mean(-1, keepdims=True)
    return (x - mean) / np.sqrt(var + eps) * weight + bias


class Graph:
    """Directed edges of the body graph (both directions of every joint pair and a self loop per body) and the
    normalisation groups."""

    def __init__(self, pairs: np.ndarray, node_count: int, group: np.ndarray):
        pairs = np.asarray(pairs, dtype=np.int64).reshape(-1, 2)
        loops = np.arange(node_count)
        self.source = np.concatenate((pairs[:, 0], pairs[:, 1], loops))
        self.target = np.concatenate((pairs[:, 1], pairs[:, 0], loops))
        degree = np.bincount(self.target, minlength=node_count)
        self.inv_degree = (1.0 / np.maximum(degree, 1)).astype(np.float32)[:, None]
        self.node_count = int(node_count)
        self.group = np.asarray(group, dtype=np.int64)
        self.group_count = int(self.group.max()) + 1 if node_count else 0
        size = np.bincount(self.group, minlength=self.group_count)
        self.inv_group_size = (1.0 / np.maximum(size, 1)).astype(np.float32)[:, None]

    def neighbour_mean(self, value: np.ndarray) -> np.ndarray:
        out = np.zeros_like(value)
        np.add.at(out, self.target, value[self.source])
        return out * self.inv_degree

    def group_mean(self, value: np.ndarray) -> np.ndarray:
        out = np.zeros((self.group_count, value.shape[1]), dtype=value.dtype)
        np.add.at(out, self.group, value)
        return out * self.inv_group_size


class RigidNetwork:
    """``forward(features, graph, log_scale) -> (direction [N, 6], new log scale [G, 2])`` in float32."""

    def __init__(self, state: dict[str, np.ndarray], settings: dict[str, Any]):
        missing = [key for key in SETTINGS if key not in settings]
        if missing:
            raise ValueError(f"the rigid weights lack the settings {missing}")
        self.settings = dict(settings)
        if settings["vector_size"] != 6 or settings["scale_size"] != 2:
            raise ValueError("these weights are not NeDO rigid weights (6 directions and 2 step scales per body)")
        self.history_window = int(settings["history_window"])
        if settings["input_size"] != 6 + 12 * self.history_window:
            raise ValueError("the input size of the rigid weights does not match their history window")
        if settings["scale_response"] not in ("original", "log_reciprocal"):
            raise ValueError(f"unknown scale response {settings['scale_response']!r}")
        self.scale_response = settings["scale_response"]
        self.initial_log_scale = np.array(
            [math.log(settings["initial_scale"]), math.log(settings["initial_rotational_scale"])], dtype=np.float32
        )
        self.carry_radius = math.log(float(settings["scale_carry_ratio"]))
        get = lambda name: np.ascontiguousarray(state[name], dtype=np.float32)  # noqa: E731
        self.encoder = [(get("input_encoder.0.weight").T, get("input_encoder.0.bias")),
                        (get("input_encoder.2.weight").T, get("input_encoder.2.bias"))]
        self.blocks = []
        for b in range(int(settings["depth"])):
            p = f"blocks.{b}."
            self.blocks.append({
                "norm1": (get(p + "norm1.weight"), get(p + "norm1.bias")),
                "projection": (get(p + "projection.weight").T, get(p + "projection.bias")),
                "norm2": (get(p + "norm2.weight"), get(p + "norm2.bias")),
                "mlp0": (get(p + "mlp.0.weight").T, get(p + "mlp.0.bias")),
                "mlp2": (get(p + "mlp.2.weight").T, get(p + "mlp.2.bias")),
            })
        self.output_norm = (get("output_norm.weight"), get("output_norm.bias"))
        self.direction_head = [(get("direction_head.0.weight").T, get("direction_head.0.bias")),
                               (get("direction_head.2.weight").T, get("direction_head.2.bias"))]
        self.scale_head = [(get("scale_head.0.weight").T, get("scale_head.0.bias")),
                           (get("scale_head.2.weight").T, get("scale_head.2.bias"))]
        width = self.encoder[0][0].shape[1]
        if self.encoder[0][0].shape[0] != settings["input_size"] or width != settings["width"]:
            raise ValueError("the rigid weights do not match their settings")

    def forward(self, features: np.ndarray, graph: Graph, log_scale: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        x = np.asarray(features, dtype=np.float32)
        (w0, b0), (w1, b1) = self.encoder
        hidden = silu(x @ w0 + b0) @ w1 + b1
        for block in self.blocks:
            mean = graph.neighbour_mean(layer_norm(hidden, *block["norm1"]))
            hidden = hidden + (mean @ block["projection"][0] + block["projection"][1])
            inner = gelu(layer_norm(hidden, *block["norm2"]) @ block["mlp0"][0] + block["mlp0"][1])
            hidden = hidden + (inner @ block["mlp2"][0] + block["mlp2"][1])
        hidden = layer_norm(hidden, *self.output_norm)
        (d0, db0), (d1, db1) = self.direction_head
        direction = np.tanh(silu(hidden @ d0 + db0) @ d1 + db1)
        pooled = graph.group_mean(hidden)
        (s0, sb0), (s1, sb1) = self.scale_head
        controller = silu(pooled @ s0 + sb0) @ s1 + sb1
        if self.scale_response == "log_reciprocal":
            change = np.sign(controller) * np.log1p(np.log1p(np.abs(controller)))
            change = np.where(controller == 0.0, 0.0, change)
        else:
            change = 2.0 * np.tanh(controller / 2.0) - 1.0
        return direction.astype(np.float32), (log_scale + change).astype(np.float32)


# ----------------------------------------------------------------------------------------------------- weights
def _read_torch_zip(path: Path) -> Any:
    """The payload of a ``torch.save`` file as plain data, with tensors as float32 arrays; nothing is executed."""
    from ..core.weights import _TorchUnpickler

    with zipfile.ZipFile(path, "r") as zf:
        name = next((n for n in zf.namelist() if n.endswith("data.pkl")), None)
        if name is None:
            raise ValueError(f"{path} is not a PyTorch file")
        prefix = name[: -len("data.pkl")]
        payload = _TorchUnpickler(io.BytesIO(zf.read(name))).load()

        def convert(value: Any) -> Any:
            if isinstance(value, dict) and value.get("__nedo_tensor__"):
                raw = np.frombuffer(zf.read(f"{prefix}data/{value['key']}"), dtype=value["dtype"])
                if not value["size"]:
                    return np.asarray(raw[value["offset"]])
                item = raw.dtype.itemsize
                view = np.lib.stride_tricks.as_strided(
                    raw[value["offset"]:], shape=value["size"], strides=tuple(s * item for s in value["stride"])
                )
                return np.ascontiguousarray(view)
            if isinstance(value, dict):
                return {k: convert(v) for k, v in value.items()}
            if isinstance(value, (list, tuple)):
                return type(value)(convert(v) for v in value)
            return value

        return convert(payload)


def load_rigid_network(path: str | Path) -> RigidNetwork:
    """Load NeDO rigid weights: newton-neural's ``nedo_rigid.pt`` (a checkpoint with a manifest) or an ``.npz``
    with the parameter names (``.`` or ``__`` between the parts) and a ``settings_json`` entry."""
    path = Path(path)
    if not path.is_file():
        raise ValueError(f"No rigid weights file at {path}")
    if path.suffix.lower() == ".npz":
        with np.load(path, allow_pickle=False) as data:
            files = {k.replace("__", "."): data[k] for k in data.files}
        raw = files.pop("settings_json", None)
        if raw is None:
            raise ValueError(f"{path} has no settings_json entry")
        settings = json.loads(bytes(np.asarray(raw, dtype=np.uint8)).decode("utf-8"))
        settings = settings.get("settings", settings)
        return RigidNetwork(files, settings)
    payload = _read_torch_zip(path)
    if not (isinstance(payload, dict) and {"manifest", "state"} <= set(payload)):
        raise ValueError(f"{path} is not a newton-neural checkpoint")
    manifest = payload["manifest"]
    if manifest.get("model") not in (None, "NeDORigid"):
        raise ValueError(f"{path} holds the weights of {manifest.get('model')}, not of NeDO rigid")
    return RigidNetwork(payload["state"], manifest.get("settings", {}))

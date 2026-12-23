# Reference tensors

`nedo_rigid_parity.npz` and `nedo_distance_joint_parity.npz` are the tensors of
`newton_neural/tests/reference/nedo_rigid_parity.pt` and
`nedo_distance_joint_parity.pt` of **newton-neural** (Copyright The Newton
Developers, <https://github.com/AnkaChan/newton-neural>, commit a0099d8),
converted unchanged from PyTorch to NumPy (the `start` entries of the first
file under `start_` names). newton-neural recorded them from its training code.
They are licensed under the Apache License 2.0, in
`LICENSE-newton-neural.md` next to this file. `tests/test_rigid.py` checks the
kit's NeDO rigid inputs, history, network and distance-joint force against
them. They hold no network weights.

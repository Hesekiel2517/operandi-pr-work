# NeDO cloth kit: where its parts come from

The kit is free software under the GNU General Public License, version 3 or
(at your option) any later version (`GPL-3.0-or-later`, text in `LICENSE`).

| Part | From | Licence |
|---|---|---|
| `python/nedo/core/` (Python solver, network, energies, collisions, DAT) and `core/native/nedo_core.c` | **nedo-blender** by Ni-zav, <https://github.com/Ni-zav/nedo-blender>, as carried by the NeDO kit for Modo 1.5 | GPL-3.0-or-later |
| The method, network layout and energies nedo-blender implements | **NeDO: Neural Deformable Optimizer**, Jingyu Zhou, Chenyang Zhou, Junjie Cao, Miles Macklin, Anka He Chen (2026), <https://github.com/zhojyu/nedo>, <https://zhoujingyu.com/nedo/> | Apache-2.0 |
| Divide-and-Truncate (DAT) penetration-free projection, adapted in `core/collision.py` and the C kernel | **Newton Physics**, <https://github.com/newton-physics/newton> | Apache-2.0 |
| `python/nedo/__init__.py`, `host.py`, `session.py`, `colliders.py`, `cache.py`, `tests/`, `build-kit.sh` | New, written for Operandi | GPL-3.0-or-later |
| `bin/python/` (only in built packages) | **NumPy** 2.3.5, <https://numpy.org> | BSD-3-Clause (its licence files are in the wheel's `.dist-info`) |

Changes to the nedo-blender files, as the GPL asks:

- `core/weights.py`: no weights ship with the kit, so there is no default
  file; loading without one says to pick one.
- `core/native_bridge.py`: the compiled kernel is looked for in the kit's
  `bin/<os>-<arch>/` first (`build-kit.sh` puts it there).
- The Windows DLLs that came with the Modo kit are left out; `build-kit.sh`
  compiles the kernel from `nedo_core.c`.

Not included: the Modo kit's own files (its `sim.py`, `modo_host.py`,
`lxserv/`, rigid bodies, deformable bodies, demos and guide). They state no
licence, so nothing of them is copied; the kit's Operandi side is new code.

**Network weights.** None ship with the kit. NeDO's published checkpoints
are Apache-2.0, but they were trained on data (SMPL, VTO-Dataset motions
from AMASS, HOOD and ContourCraft garments) whose terms allow
non-commercial research only. Pick a `.npz` or `.pt` file in the panel;
whether you may use a given file is for you to check.

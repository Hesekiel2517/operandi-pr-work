"""Build an installable Python Lift worker for this platform and Python ABI."""

import hashlib
import platform
from pathlib import Path
import sys

if len(sys.argv) != 2:
    raise SystemExit("Usage: python3 package.py OUTPUT_DIRECTORY")

source = Path(__file__).resolve().parent
destination = Path(sys.argv[1])
destination.mkdir(parents=True, exist_ok=False)

manifest = (source / "kit.toml").read_text(encoding="utf-8")
manifest = manifest.replace(
    "api_version = 4", 'api_version = 4\nrequired_capabilities = ["mesh.positions@1"]'
)
manifest = manifest.replace('callback = "lift"', 'callback = "lift_worker"')
(destination / "kit.toml").write_text(manifest + '\n[runtime]\npython = "lift.py"\n', encoding="utf-8")

entry = (source / "lift.py").read_bytes()
(destination / "lift.py").write_bytes(entry)
system = {"Darwin": "macos", "Windows": "windows", "Linux": "linux"}[platform.system()]
machine = {"arm64": "aarch64", "AMD64": "x86_64"}.get(platform.machine(), platform.machine())
(destination / "runtime.lock").write_text(
    f'target = "{system}-{machine}"\n'
    f'python_tag = "{sys.implementation.cache_tag}"\n'
    f'\n[[file]]\npath = "lift.py"\nsha256 = "{hashlib.sha256(entry).hexdigest()}"\n'
    'version = "0.2.0"\nlicence = "GPL-3.0-or-later"\n',
    encoding="utf-8",
)

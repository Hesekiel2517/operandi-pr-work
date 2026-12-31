"""Build the Rust Demo kit for this computer and write the folder to install."""

import hashlib
import os
import platform
from pathlib import Path
import subprocess
import sys

if len(sys.argv) != 2:
    raise SystemExit("Usage: python3 package.py OUTPUT_DIRECTORY")

source = Path(__file__).resolve().parent
destination = Path(sys.argv[1])
# Run it again after a change: it replaces the files it wrote before.
destination.mkdir(parents=True, exist_ok=True)

system = {"Darwin": "macos", "Windows": "windows", "Linux": "linux"}[platform.system()]
machine = {"arm64": "aarch64", "AMD64": "x86_64"}.get(platform.machine(), platform.machine())
library = "rust_demo" + {"macos": ".dylib", "windows": ".dll", "linux": ".so"}[system]
# What Cargo calls it: librust_demo.so, but rust_demo.dll.
built = library if system == "windows" else "lib" + library

environment = dict(os.environ)
if system == "windows":
    # Put Microsoft's C runtime inside the .dll, so the kit also runs on a
    # computer that doesn't have it installed.
    environment["RUSTFLAGS"] = "-C target-feature=+crt-static"
target = Path(environment.get("CARGO_TARGET_DIR", source / "target")).resolve()
subprocess.run(
    ["cargo", "build", "--release", "--locked", "--target-dir", str(target)],
    cwd=source, env=environment, check=True,
)

(destination / library).write_bytes((target / "release" / built).read_bytes())
(destination / "kit.toml").write_bytes((source / "kit.toml").read_bytes())
digest = hashlib.sha256((destination / library).read_bytes()).hexdigest()
(destination / "runtime.lock").write_text(
    f'target = "{system}-{machine}"\n'
    f'\n[[file]]\npath = "{library}"\nsha256 = "{digest}"\n'
    'version = "1.0.0"\nlicence = "MIT"\n',
    encoding="utf-8",
)

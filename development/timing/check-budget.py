import math
import statistics
import sys
from pathlib import Path
rows = {}
for line in Path(sys.argv[1]).read_text().splitlines():
    if not line.startswith("SLIDER "):
        continue
    _, label, *fields = line.split()
    d = dict(field.split("=") for field in fields)
    rows.setdefault(label, []).append(float(d["total_ms"]))
passed = True
for label in ("swatch_drag", "saturation_drag"):
    vals = sorted(rows.get(label, []))
    if len(vals) != 24:
        sys.exit(f"{label}: incomplete, {len(vals)}/24 steps")
    p95 = vals[math.ceil(.95 * len(vals))-1]
    print(f"{label}: median {statistics.median(vals):.1f} ms, p95 {p95:.1f} ms, <=50 ms {sum(v<=50 for v in vals)}/{len(vals)}")
    passed &= p95 <= 50
sys.exit(0 if passed else 1)

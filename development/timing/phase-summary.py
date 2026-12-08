import math
import statistics
import sys
from pathlib import Path
rows={}
for l in Path(sys.argv[1]).read_text().splitlines():
    if not l.startswith("SLIDER "):
        continue
    _,name,*items=l.split()
    rows.setdefault(name, []).append(dict(i.split("=") for i in items))
for name, group in rows.items():
    rows_to_count = group[1:] if name in ('swatch_drag','saturation_drag','base_control') else group
    if not rows_to_count:
        continue
    print(name, len(group))
    print('warm medians', ' '.join(f"{key}={statistics.median(float(r[key]) for r in rows_to_count):.2f}" for key in group[0] if key not in ('n','behind')))
    if name in ('swatch_drag','saturation_drag','base_control'):
        print('first:', group[0])

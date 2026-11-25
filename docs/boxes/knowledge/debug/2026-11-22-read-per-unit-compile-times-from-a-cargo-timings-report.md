---
kind: entry
status: current
title: Read per-unit compile times from a cargo --timings report
blind_spot: It reads the UNIT_DATA constant that cargo embeds in the HTML with a regexp. That format is internal to cargo and may change; the script then stops with a message. In cargo 1.99.1 the mode field reads todo for every unit, so it cannot tell a compile from a run.
created: 2026-11-22
entry_kind: recipe
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: a report written by cargo build or test with --timings; no other tool
question: Which compilation units set the wall time of a cargo build, and how long does each take?
run: python3 -I cargo_timing_units.py target/cargo-timings/cargo-timing-<time>.html
status_since: 2026-11-22
verified_at: 2026-11-23, as filed, on the report of step s3 of the slot without incremental
---

`cargo build|test --timings` writes `target/cargo-timings/cargo-timing-<time>.html`. This script reads the per-unit data embedded in it and prints the unit count, CPU seconds, wall seconds, the five slowest units and the `codescout` lib units.

```
python3 -I cargo_timing_units.py target/cargo-timings/cargo-timing-<time>.html
```

```python
#!/usr/bin/env python3
"""Per-unit compile times from a `cargo ... --timings` HTML report.

Usage: python3 -I cargo_timing_units.py <cargo-timing-*.html>

Prints the unit count, summed CPU seconds, wall seconds, the five slowest units and the
`codescout` lib units (the rlib and the test harness). The report embeds a JS constant
`UNIT_DATA`; this reads it with a regexp, so a cargo release that renames the constant breaks it.
"""
import json
import re
import sys

text = open(sys.argv[1]).read()
match = re.search(r"const UNIT_DATA = (\[.*?\]);\n", text, re.S)
if not match:
    sys.exit("no UNIT_DATA constant: cargo changed its report format")
units = json.loads(match.group(1))
cpu = sum(u["duration"] for u in units)
wall = max(u["start"] + u["duration"] for u in units)
print(f"units={len(units)} cpu_s={cpu:.0f} wall_s={wall:.0f}")
for u in sorted(units, key=lambda u: -u["duration"])[:5]:
    print(f"  top: {u['name']} {u['target']} {u['duration']:.1f}s start={u['start']:.0f}s")
lib = [u for u in units if u["name"] == "codescout" and '"lib"' in u["target"]]
print("  codescout lib units: " + ", ".join(f"{u['target'].strip()} {u['duration']:.0f}s" for u in lib))
```

## Last result (2026-11-23, one-line edit of `src/lib.rs`, slot without incremental)

```
units=70 cpu_s=217 wall_s=116
  top: codescout  codescout "lib" (test) 115.7s start=0s
  top: codescout  44.5s start=0s
  top: codescout  symbol_lsp "test" (test) 2.8s start=45s
  top: codescout  cli_box "test" (test) 2.4s start=46s
```

The unit `codescout "lib" (test)` sets the wall time, and the 66 test binaries relink in 2 to 3 s each after the rlib is done.

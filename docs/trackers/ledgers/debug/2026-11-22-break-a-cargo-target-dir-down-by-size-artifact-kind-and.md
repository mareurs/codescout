---
kind: entry
status: current
title: Break a cargo target dir down by size, artifact kind and variants
blind_spot: 'It counts variants by file name and age, not by feature set, so non-newest variants mix stale builds with the lean and default builds that both belong. It reads sections of one executable only, the largest. Sizes are those of du: files shared by reflink count once per path.'
created: 2026-11-22
entry_kind: recipe
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: readelf and python3; reads only; a few seconds
question: 'What fills a cargo target dir: dependencies, test executables, incremental data, or stale variants?'
run: bash target_breakdown.sh <target-dir>
status_since: 2026-11-22
verified_at: 2026-11-23, as filed, on a 16.1 GiB incremental target; an earlier form of the same analysis ran on slot-0 of the RAM pool
---

Reads a cargo target dir and prints: size by directory, size of `deps` by artifact kind, the executables per test target with their variants, and the section sizes of the largest executable. It writes nothing.

```
bash target_breakdown.sh <target-dir>
```

```bash
#!/usr/bin/env bash
# Break a cargo target dir down: size by directory, artifact kind, and variants per test target.
# Usage: target_breakdown.sh <target-dir>        (reads only; writes nothing)
set -eu
T="${1:?target dir}"
D="$T/debug"
echo "== size by directory (MiB)"
du -sm "$D"/* 2>/dev/null | sort -rn | head -8
echo "== deps by kind (MiB)"
for p in '*.rlib' '*.rmeta' '*.so' '*.d'; do
  printf '%s ' "$p"
  find "$D/deps" -maxdepth 1 -name "$p" -printf '%s\n' | awk '{s+=$1} END{printf "%.0f MiB\n", s/1048576}'
done
echo "== executables (test and bin outputs) per target, with variants"
find "$D/deps" -maxdepth 1 -type f -perm -u+x ! -name '*.so' -printf '%s %T@ %f\n' | python3 -I -c '
import sys, collections, time
groups = collections.defaultdict(list)
for line in sys.stdin:
    size, mtime, name = line.split(None, 2)
    groups[name.strip().rsplit("-", 1)[0]].append((int(size), float(mtime)))
files = sum(len(v) for v in groups.values())
total = sum(s for v in groups.values() for s, _ in v)
older = sum(sum(s for s, _ in sorted(v, key=lambda x: -x[1])[1:]) for v in groups.values())
print(f"targets={len(groups)} files={files} total_MiB={total >> 20} in_non_newest_variants_MiB={older >> 20}")
now = time.time()
for key, v in sorted(groups.items(), key=lambda kv: -sum(s for s, _ in kv[1]))[:8]:
    age = (now - max(t for _, t in v)) / 3600
    print(f"  {sum(s for s, _ in v) >> 20:6d} MiB  n={len(v)}  newest={age:.1f}h  {key}")
'
echo "== sections of the largest test binary (MiB)"
big=$(ls -S "$D"/deps/* 2>/dev/null | while read -r f; do [ -x "$f" ] && [ -f "$f" ] && case "$f" in *.so|*.d|*.rlib|*.rmeta) ;; *) echo "$f"; break;; esac; done)
echo "$big"
readelf -SW "$big" 2>/dev/null | awk '/\.debug_|\.text|\.rodata|\.symtab|\.strtab|\.eh_frame/ {gsub(/\[ *[0-9]+\]/,""); printf "%-20s %8.1f\n", $1, strtonum("0x"$5)/1048576}' | sort -k2 -rn | head -8
```

## Observations (2026-11-23; each from one target dir, not from a controlled pair)

- RAM slot-0, 13.9 GiB `deps`: 143 executables hold 9.77 GiB, rlibs 2.3 GiB, rmeta 1.6 GiB, `.so` 0.57 GiB. 66 targets; every one had more than one variant.
- One 292 MiB test binary of that slot: `.strtab` 97.5 MiB, `.text` 57.1 MiB, `.debug_*` about 95 MiB, `.symtab` 11.7 MiB.
- The incremental target (16.1 GiB, run of the script as filed): the largest binary has `.debug_str` 217.5 MiB, against 29.7 MiB in the slot without incremental. The two are different builds of different source states, so this is a question, not a result.

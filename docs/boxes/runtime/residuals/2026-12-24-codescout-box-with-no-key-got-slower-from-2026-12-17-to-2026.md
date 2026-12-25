---
kind: entry
status: open
title: 'codescout box with no key got slower from 2026-12-17 to 2026-12-24: median 1.5 to 2.7 s, p95 2.4 to 8.8 s; cause unknown'
created: 2026-12-24
entry_kind: measurement
log:
- '2026-12-24 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
status_since: 2026-12-24
---

**Measured 2026-12-24** in this repository's usage.db: `tool_name='call:box'`, verb `open`, key null, rows with no `cc_session_id` (a poller, 604 to 1,732 calls a day). Median / p95 in ms: 12-17 1455/2371, 12-18 1468/2185, 12-19 1548/4770, 12-20 2606/7688, 12-21 2444/8394, 12-22 1747/5142, 12-23 2839/9639, 12-24 2711/8771.

**Not separated:** the machine load (about 50 on 2026-12-24) from a change in the code. **Do:** time the builds of 2026-12-17 and today one after the other on the same tree.

**Investigated & partially fixed 2026-12-25 (`1b26c0069`, merged `09f7b5b26`):**
- `usage.db` unloaded floor (`min_ms`) rose in two discrete steps: 1,262–1,395 ms (`12-16`..`12-19`) -> 1,692 ms (`12-20`, anchored collections grew) -> 1,757–2,011 ms (`12-25`, multi-hop KG `incoming_relations` closure in `load_for_box_in`).
- Live `os.wait4` profiling on `0f203b22a` showed `codescout box --json` spent 2,709 ms user / 1,022 ms sys CPU (~80% in `suspects_by_box` -> `WorktreeHasher::hash` running uncached tree-sitter AST parses on 271 distinct symbol-anchored files / 16.73 MB + SHA-256 on 395 distinct file-anchored files / 12.74 MB on every call). Non-json `codescout box` spent an extra +2.8 s CPU / +5.7 s wall because `promote_dead` wrapped synchronous `write::add` in `tokio::time::timeout(1500ms, ...)`, cancelling mid-flight and looping forever on dead scratch boxes.
- `1b26c0069` adds a per-checkout stat-validated anchor hash cache (`src/librarian/lifecycle/timeline/anchor_cache.rs`, stored under `<resident_repo_root>/anchor-cache/`, with a 2 s racy-file guard and `ReadDoor::refusal` check) and removes the mid-flight timeout around `promote_entry`. Debug parity benchmark on this repo: `COLD` 16,951 ms -> `WARM` 12,296 ms user CPU (-4,655 ms, byte-identical JSON, 122 KB cache).
- **Remaining:** measure the warm release binary on the next rebuild (`./scripts/rb.sh`) and check whether `load_for_box_in` / collection loading still leaves `codescout box --json` above target.

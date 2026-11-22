---
kind: entry
status: open
title: Collection-mode door creates carry no path, so the file-provenance scan recovers no target for them
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
status_since: 2026-11-22
---

**Observed.** The rerun of 2026-11-22 (see the entry on door writes in the real transcripts) finds 10 collection-mode door creates (`collection` and no `rel_path`) with no recovered target: 6 look real (bugs box, one friction box), 4 carry a title that says probe or `dry_run` (outcome not checked). The server picks the path, so `static_targets` and `catalog_targets` have nothing to read.

**Effect.** `fmt-mine.sh` refuses SHARED, PEER and UNKNOWN files. A file made this way has no author in the scan. The files are markdown, not Rust, so the effect on the format gate is not shown.

**Not established.** Whether the server can print the path it chose and whether the scan could read it from the tool result; whether the 6 real creates succeeded.

**Evidence.** Scratchpad script door-attribution-rate.py, run 2026-11-22: 20 of 31 creates have a target, 63 of 81 JSON-form writes in all.

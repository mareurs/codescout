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

**Established 2026-11-22** (scratchpad script `collection-creates.py`, read-only, over the Claude histories since 2026-11-18). The tool result of each of the 6 real creates holds the `abs_path` the server chose (`docs/trackers/ledgers/bugs/...` for 5, `docs/trackers/streams/identity-e5-e8/...` for 1), and the result text shows success by the presence of `abs_path`: all 6 succeeded. Of the 4 probe-like calls, the `dry_run` call and the `nosuchstatus` call have no `abs_path` in the result (no file made); `probe: skeleton check` made a file, and a later door delete of the id that create returned (its row is gone, so the id is not cited here) matches it; `probe-cwd` has a path in its result that belongs to a different document, so its outcome is not read. So the scan could name the target of a collection-mode create from the result of the call. Today the scan reads the call and not its result, so it does not.

**Not established.** Whether a reader of the result is worth its cost: 10 creates of 93 door writes, all in markdown files.

**Evidence.** Scratchpad script door-attribution-rate.py, run 2026-11-22: 20 of 31 creates have a target, 63 of 81 JSON-form writes in all.

**Triage 2026-12-08 (verified at the bytes, weakly).** The provenance scripts moved to `bundled/` (`file-provenance.py`, `write_targets.py`, `provenance_records.py`). A grep of them for `abs_path` finds only the catalog id lookup (`file-provenance.py`) and a comment (`write_targets.py`); none reads `abs_path` from the result of a door create. That suggests the gap is unchanged, but I read no function body, so it is not shown. "Not established" stays as written.

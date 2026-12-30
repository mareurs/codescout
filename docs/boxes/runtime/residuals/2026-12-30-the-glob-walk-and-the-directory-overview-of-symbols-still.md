---
kind: entry
status: done
title: The glob walk and the directory overview of symbols still walk on the async worker
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:706a30f4-a40c-400a-a71f-f1c440e28959'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: grep-and-symbols-async-walks
status_since: 2026-12-30
---

Three synchronous walks of `symbols` still run on the async tokio worker and do not stop when the call is dropped. They were read in the code, not timed one by one:

- `resolve_glob_for` in `src/fs/mod.rs`: walks the whole project for a glob `path`.
  It also drops the entries that it could not read, so `path="src/**/*.rs"` gives a bare zero where `path="src"` warns since b34a28d41.
- `count_files_by_subdir` in `src/tools/symbol/list_overview.rs`: walks the directory of an overview.
- `ast_class_names_for_dir` in the same file: depth 1, but it parses each file.

A walk alone of this repository (10,335 files, `rg -j1 --files`) took 26 to 92 ms on 2026-12-30.

They were left out of 82ffe016f because both files are outside the paths of that branch.

**Next step:** take the entries of each walk from `tools::blocking::next_entry` inside `run_blocking_until_dropped`, and add each call to `a_dropped_search_stops_its_walk`.

## Closed

Fixed in 6b2e025e8, b4721f8f7, and e7b0eb71c (merged in 4910afa59): resolve_glob_for and all walks of list_overview (find_split_point, count_files_by_subdir, ast_class_names_for_dir, overview_files) run inside run_blocking_until_dropped with next_entry, glob searches surface walk_incomplete warnings on unreadable entries under the glob base, and 34/34 mutants were killed.

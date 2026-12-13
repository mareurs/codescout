---
kind: entry
status: in-force
title: 'Gate speed measurements (2026-11-01): Other facts'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- TMPDIR=/home/marius/.cache/cc-tmp is btrfs (/tmp is tmpfs). 707-863 of the samples were threads in fsync -> btrfs_sync_log. Effect of tmpfs NOT measured.
- cargo-nextest 0.9.149 is installed. nextest does not run doctests (the gate now runs `cargo test --doc` after each nextest lane).
- Unrelated failures seen under libtest: embedded_scripts_are_the_repo_copies (peer edited scripts/file-provenance.py after my build) and include_docs_attaches_docs_in_search_mode (not investigated; passed under nextest twice).
- Shell pitfall that cost one run: `cp x && cd y && ( loop ) &` backgrounds the whole && list.

**Part of:** [[gate-speed-measurements-2026-11-01]]

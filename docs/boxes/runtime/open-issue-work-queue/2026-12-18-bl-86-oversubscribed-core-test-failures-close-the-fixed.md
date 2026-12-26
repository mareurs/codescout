---
kind: entry
status: open
title: 'BL-86: oversubscribed-core test failures: close the fixed groups, keep the LSP flake'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 2. **Bug:** [[2026-11-22-eight-lib-tests-fail-when-the-suite-runs-on-cores]]

**Next:** Close the fixed groups in the entry; keep or split a small entry for the LSP flake (capture the rust-analyzer log on the next failure) and for the attribution scan-time re-read.

**Seen again 2026-12-26:** in a full gate on a loaded laptop (load about 20 to 40), `workspace_symbols_returns_project_symbols` failed with four more tests that wait for rust-analyzer: `goto_definition_`, `hover_` (direct and `_through_the_mux`) and `prepare_call_hierarchy_follows_a_write_made_outside_codescout`. Those four ended at the baseline poll with an empty answer after about 20 s. In a targeted rerun all five passed in 6 to 12 s. The rust-analyzer log was not captured, so load as the cause is likely, not shown.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: Fix commits 0e59c5cd1, b33315316, e8b9935c4, c754e00b3, d8f3512c8, 31d138b1a, 56457a853, 6d2e402be are ancestors of experiments; left: `workspace_symbols_returns_project_symbols` src/lsp/client.rs:2800 still intermittent.

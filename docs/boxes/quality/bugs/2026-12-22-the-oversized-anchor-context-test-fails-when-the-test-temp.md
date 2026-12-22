---
kind: entry
status: fixed
title: the oversized-anchor context test fails when the test temp directory path is long
anchors:
- src/librarian/tools/context_derived_tests.rs sha256:7d61291b2a6b2c4b7f99eee80000b6c7289f918310e68adf5be2de5faeef56ae
closed: 2026-12-22
created: 2026-12-22
entry_kind: bug
log:
- '2026-12-22 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-22 open -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-22 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: low
status_since: 2026-12-22
---

**What happens:** `an_oversized_file_anchor_does_not_starve_its_neighbours` expected four packed sections and got three in both gate lanes (gate run on 8c76cb10e). It passed under `/tmp`.

**Cause (reproduced):** the test packed under a 300-token budget, so the neighbours had about 600 bytes, and each section header holds the file's full path. The gate puts the test temp directory under `~/.cache/codescout-test-tmp/...`, a long path. With `TMPDIR` set to that path the test fails 3 vs 4; with `TMPDIR=/tmp` it passes.

**Fix:** aeb07046f raises the anchor to 6000 bytes and the budget to 1000 tokens (2000 bytes for the neighbours, room for paths of 200 bytes). It passes with a short and a 120-character `TMPDIR`; with the reserve removed in `context_derived.rs` it fails (1 vs 4).

**Left open:** six `lsp::client` tests (lean lane) and `cli_box_scratch the_json_root_view_lists_a_dead_scratch_box_and_promotes_nothing` (default lane) failed in the same gate and did not reproduce alone, under nextest or with a long `TMPDIR`; the load average was 57 to 63. Cause not proven.

## Closed

Fixed in `aeb07046f` and verified on `experiments`: `librarian::tools::context::derived_tests::an_oversized_file_anchor_does_not_starve_its_neighbours` passed on both default `TMPDIR` (in `431/431` lib test run) and a 120-character `TMPDIR` (`1/1`, `0.24s`).

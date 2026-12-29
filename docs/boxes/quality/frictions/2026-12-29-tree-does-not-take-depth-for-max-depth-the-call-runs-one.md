---
kind: entry
status: fixed-verified
title: 'tree does not take depth for max_depth: the call runs one level deep and says ''not applied'''
closed: 2026-12-29
created: 2026-12-29
entry_kind: friction
friction_kind: param-confusion
log:
- '2026-12-29 inbox created codescout:e617abb0-2813-43ef-9fc7-99fef57f2ad2'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-29
tool: tree
---

**What happened:** agents guess `depth`. In a bench of 120 Code Mode runs (2026-12-01) `tree.depth` was 9 of the 19 sampled refusals of undeclared names. Of the others, `grep.max_results` and `read_file.file_path` are understood by the server now.

**Now (2026-12-29, installed 6bff2da3e):** `tree(path="docs/boxes", depth=2)` answers `'depth' is not a parameter of tree — not applied.` and lists one level, so it costs a second call. `symbols` calls the same thing `depth`.

**Fix:** `param_aliases` of `src/tools/tree.rs` maps `depth` to `max_depth`. A client that checks the schema before it sends (Code Mode) still refuses the name; declaring `depth` there instead would help it too.

## Now

Fixed on `experiments` in merge `6ed2b1e03` (`tree-depth-and-bg-overflow`, commits `6cf06cffb`, `317bcbd8c`):
- Added `("depth", "max_depth")` to `Tree::param_aliases()` in `src/tools/tree.rs` (plus `EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL` / `EXPECTED_ALIAS_PAIRS` in `src/server.rs`), so `tree(depth=2)` lists 2 levels deep with an alias correction note and `depth` + `max_depth` obeys ADR Ruling 6 (`max_depth` wins with note).
- Verified with `552` lib tests, `clippy --lib --tests -D warnings`, `--no-default-features`, and 2 Opus review passes.
- Pending: live verification on an installed release binary to close `fixed-verified`.

## Closed

Live-verified on installed build 2fa194028 (2026-12-29): calling tree(depth=2, path="src/cli/boxes") returned the alias notice ("'depth' is not a parameter of tree — corrected to 'max_depth'") and walked 2 levels deep.

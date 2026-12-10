---
kind: entry
status: fixed
title: box decisions suggests replacing all anchors to refresh one changed target
closed: 2026-12-10
created: 2026-12-10
entry_kind: bug
log:
- '2026-12-10 fixed created codescout:anonymous'
severity: low
status_since: 2026-12-10
anchors:
- src/cli/boxes/timeline.rs#decisions_text sha256:b226fb406a14962f7e7d0e5bc97e2a607779a6cdf611b2ff6d0abc37fa8c931e
---

## Reproduction

In a temporary Git repository, I added a decision anchored to `alpha.txt` and `beta.txt`, then changed and committed `alpha.txt`. `codescout box a decisions` suggested `reaffirm <entry> --anchor <file>`. Following the suggestion for `alpha.txt` succeeded and left only `alpha.txt` in the entry. `--anchor` replaces the complete target list.

## Fix and verification

The changed-anchor hint now suggests plain `reaffirm <entry>` after committing the change. The project ADR guide distinguishes refreshing stored targets from replacing the target list.

Using the rebuilt CLI in a new temporary repository, I followed the revised hint. Both targets remained, the decision became fresh, and a subsequent edit to `beta.txt` made it suspect again. The CLI regression covers both stored targets.
 `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `d1709f159f49b9f211934c0532c668d9e99c8271`
- **patch-id:** `aa85ec7a6147fa62db984a35884f2e3ce9e5bcc9`

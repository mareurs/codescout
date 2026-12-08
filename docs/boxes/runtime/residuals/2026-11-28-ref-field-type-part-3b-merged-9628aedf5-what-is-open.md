---
kind: entry
status: open
title: 'ref field type part 3b merged 9628aedf5: what is open'
created: 2026-11-28
entry_kind: residual
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
status_since: 2026-11-28
---

**Merged:** `ref` field type on `experiments` at 9628aedf5 (fast-forward, not pushed). Spec `docs/superpowers/specs/2026-11-28-ref-field-type-design.md`, plan `docs/superpowers/plans/2026-11-28-self-contained-box-part-3b-the-ref-field-type.md`. Gate green on the pre-merge tree; heavy Python suites, server-stack and local-embed ONNX tests are CI only.

**Open:**
- Peer notice not sent: the eval-harness session `4ea59c99` is gone; the only live `albert` session was `albert:1006251`, not confirmed as the same work. The peer must run `codescout box migrate` and may then declare `type: ref` in `extraction-eval` (its old free-text values become `check` findings).
- Bypass: a plain `doc(create)` with a `rel_path` into a collection folder skips `entry_mode`; filed in the quality/bugs box (2026-11-28-a-plain-doc-create-with-a-rel-path-into-a-collection-folder). `check` flags the result.
- Part 3a not planned: number and date field types; the commit order of `box new` (readme committed after its entries).
- Part 2 gate gap (MCP route and `promote`): a peer plan exists, `docs/superpowers/plans/2026-11-28-file-contract-the-mcp-gate-gap.md`; the ref gate already sits at the shared handlers `entry_mode` and `entry_update`.
- Deferred minors: `Targets::get`/`target_reason` strip remedies by splitting error text on "; "; strict target loader (one non-UTF-8 target entry refuses ref writes); `check.rs` copies the live filter of `files.rs` and names the readme-level `RefProblem` variants; padded key " k " is `NoEntry`; ` | ` join of several problems untested; an unfit ref plus another write problem gives two refusals over two turns; the `readme_path` fix in `ref_findings` has no test (needs a template fixture); parse tests assert count and field only.

**Triage 2026-12-08 (verified at the bytes).** Closed since this entry: the `doc(create)` bypass (bug `2026-11-28-a-plain-doc-create-with-a-rel-path-into-a-collection-folder` has status `fixed`) and the part 2 gate gap (merged as 67b5ed778). Still open: the peer notice (the eval-harness session is gone, so nobody can send it to that session); part 3a is not planned; the deferred minors were not re-read.

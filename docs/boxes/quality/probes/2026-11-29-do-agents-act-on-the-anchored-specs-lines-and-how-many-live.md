---
kind: entry
status: live
title: Do agents act on the anchored-specs lines, and how many live specs carry anchors?
tags:
- probe
created: 2026-11-29
entry_kind: probe
log:
- '2026-11-29 live created codescout:c9d44e71-4f1d-454f-8007-bea8929516a8'
status_since: 2026-11-29
topics:
- anchored-specs
---

**Measures.** Per engine of the anchored-specs build, how many first shows an agent got in the window, and how many of those were followed by an amendment or a re-anchor of the same document in the same session: S3 push (`anchored-entries`, key `anchored:docs/superpowers/...`), S5 stale (`stale-anchors`), S6 teach (`anchor-teach`). Also how many commits of the window `anchor-gate --commit` warns, and how many of those amended the warned document within the window, and the share of live specs and of live plans that carry anchors. The predicates are spelled out in the script's docstring.

**Run.** `python3 scripts/probe_anchored_specs.py [--since 30] [--window 7] [--json] [--no-share]`. It stays in `scripts/`: `tests/test_probe_anchored_specs.py` loads it by path. It reads `.codescout/usage.db` read-only and asks the `codescout` binary for liveness, one call per document (about 10 s). Keep each run's numbers: the spec's 30-day question compares two runs.

**Know before you run it.**
- `followed` is relevance, not causation, and a floor: edits by native tools, shell writes and repairs by another session or a person are invisible. A row without a `session_id` is never followed.
- A delivery is the FIRST show to one agent (the ledger holds the key afterwards), so repeated reads do not inflate it.
- A recent window understates `followed`: the newest deliveries have had less time. The report prints the newest delivery.
- The share counts a document with no `status:` as live, so the plans with no frontmatter are most of the plans denominator. Read the two shares apart.
- The warned commits are replayed with the binary you pass (`--bin`), over today's rule, not recorded when the commit was made. The replay scans every commit of the window: 5395 commits took about 3 minutes (`--no-gate` skips it). Pass a binary built from a tree that has `anchor-gate --commit`.
- Not measured: the `claim-decay` entries (read by hand: `codescout box quality/claim-decay list`).
- 30-day replay, 2026-11-29: 2 of 5395 commits warned (the removal of `link_scan/resolve.rs` and of two functions of `tools/context.rs`, each under a live spec), 0 amended their document.
- First run, 2026-11-29, `--since 3`: S3 21 delivered and 2 followed, S5 2 and 0, S6 1 and 0; live specs with anchors 26 of 221, live plans 0 of 360. The S6 delivery was a test edit that was reverted.

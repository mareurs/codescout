---
kind: entry
status: live
title: Would a check on backticked counts in the clusters ledger have refused real past commits?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- ledger-health
---

**Measures:** Two questions about the clusters ledger's backtick escape. `--replay` walks every commit that ever touched the ledger and prints what a proposed commit-path check on a *newly-appearing* backticked `n=` WOULD have refused; `--agreement` (default) reports the backticked figures that equal today's derived count

**Run:** `python3 scripts/probe-backticked-count.py --replay` · `python3 scripts/probe-backticked-count.py --agreement [--source=head]`. The script stays where it is: it loads `scripts/pre-commit-ledger-counts.py` from the same folder, a commit hook that `scripts/pre-commit-run.sh` and `.github/workflows/ci.yml` run.

**Know before you run it:** **It deliberately does NOT classify, and that refusal is the finding.** Whether a token was a live claim (a correct refusal) or a quotation (a wrong one) turns on whether its author *asserted* the number or *mentioned* it — not in the grammar, not recoverable by any parser — so `--replay` prints the surrounding prose and leaves the verdict to the reader. Run 2026-09-13 at `41370609`, over the 334 ledger-touching commits then reachable, post-inversion regime: **11 commits / 14 tokens**, of which one reader judged **8 wrong refusals** — including `15b0be3c`, the commit that *filed* the bug, whose derivation quotes the token twice to explain that the two readings are byte-identical. So the headline is not the hit count, it is that a check keyed on this token cannot make the distinction the token cannot carry. `--agreement`: **5 of 69**, and that ratio is the point — at 69 of 69 it would be a re-print of the ledger, at 0 of 69 an absence assertion pinned to an absence. **Both modes print a denominator and exit non-zero on `0 of 0`**, because every reading here is an *existence* report over a parse: a silently-broken parser returns a clean empty list, which is indistinguishable from a healthy ledger. There is no test behind this script — the denominator IS the vacuity guard. **Quote no figure from this cell without its unit**: the same population gives 24 commits / 68 tokens over all history and 64 *(commit, field) pairs* under a different counting rule, all three correct and near enough to pass unqueried. `--replay` defaults to the post-inversion regime; `--all-history` adds the two one-time migrations, which account for 54 of the 68 all-time tokens and can never recur. Verdict, adjudication table and the reason the check was refused: `docs/issues/archive/2026-09-02-the-no-stored-count-gate-is-defeated-by-house-style.md`

**Row source:** [`scripts/probe-backticked-count.py`](../../../../scripts/probe-backticked-count.py)

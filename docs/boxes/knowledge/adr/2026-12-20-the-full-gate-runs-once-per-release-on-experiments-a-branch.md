---
kind: entry
status: accepted
title: The full gate runs once per release, on experiments; a branch merges on the targeted checks of its own change
confidence: med
created: 2026-12-20
entry_kind: decision
log:
- '2026-12-20 accepted created codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: operator decision 2026-12-20, 8b21ace67; docs/RELEASE.md § The gate runs once per release. Filed as a box entry on 2026-12-20 from that text.
status_since: 2026-12-20
anchors:
- scripts/rb.sh#warn_ungated_rust sha256:1d6867aceda19161aebe89a126f0ecccb733cc4609ad644d91e754e3ef100e62
---

**Supersedes:** [[2026-11-21-a-linked-worktree-gates-once-at-integration-no-baseline-of]]

**Decision:** The full gate (`./scripts/gate.sh`) runs once per release, on `experiments`, before `./scripts/rb.sh`; it does not run once per branch. A branch merges into `experiments` after the targeted checks of its own change: the targeted tests (`scripts/with-slot.sh cargo test …`) for Rust, and the suite that names a changed script, document or shell test. Operator, 2026-12-20, "for now".

**Scope:** When the full gate runs. Unchanged from the decision this one replaces: a commit in a linked worktree is checked by the targeted tests. `docs/conventions/gate-ordering.md` § *A linked worktree gates once, at integration* marks the old rule superseded "for the timing only". **Amended 2026-12-30 (operator):** on a loaded machine the gate that is due is skipped, also before `./scripts/rb.sh`, and only the tests of the change run. The check stands only in CLAUDE.md § Development Commands; its load threshold is a proposal the operator accepted, not a measurement.

**Context:** 2026-12-20. The gate needs about 65 GB of disk for two cold builds and 9 to 13 minutes of CPU, and the laptop has neither to spare (`docs/RELEASE.md` § *The gate runs once per release*). Built in `8b21ace67`.

**Alternatives considered:**
- One gate per branch, at integration, on the branch rebased onto the `experiments` tip ([[2026-11-21-a-linked-worktree-gates-once-at-integration-no-baseline-of]], operator 2026-11-21). Lost: the laptop has neither the disk nor the CPU for a gate per branch.

**Consequences:** Now easier: a branch merges without the disk and CPU of a full gate. Now harder: a red gate points at every branch merged since the last green run, not at one, and the remedy is a fix on `experiments` or a revert of the branch that caused it; a branch's commits in `experiments` may carry no gate run until the next release; the record of green runs is per machine, so a green run on another machine, with the log off, or killed before its summary leaves no line.

**What watches it:** `rb.sh` reads the last green gate run from the pool log (`python3 -I scripts/gate_runs.py --last-green`: a full run, every lane at exit 0, a clean tracked tree) and compares that commit with `HEAD` on `src`, `crates`, `Cargo.toml` and `Cargo.lock` (`warn_ungated_rust`). If Rust changed, or no green run is on record, it warns and names the files. It never refuses, because a refusal would block a rebuild on a machine that cannot run the gate. **Amended 2026-12-26 (operator):** `gate.sh` refuses, before any lane, in a linked worktree that has a commit outside `experiments` or a changed tracked file; `CODESCOUT_GATE_BRANCH=1` runs it anyway. A clean worktree with no commit of its own may gate. Reason: 10 of the 13 gates that ran in linked worktrees from 2026-12-20 to 2026-12-25 were on a branch's own work. Not watched: gates in the main checkout (13 of 26 in those days), and a change to scripts, tests or documents only, which a Rust test can still read (`b63b83109`).

**Change scenarios absorbed:** none recorded.

**Revisit-when:** the host has the disk and CPU headroom for per-branch gates again, or release gates catch regressions that cost more to bisect across merged branches than per-branch gating.

**What ends with the replaced entry:** it counted the reds of integration gates, to decide after ten integrations or 30 days (2026-12-21) whether to keep one gate per branch. No gate runs per branch now, so that count has nothing more to count. Its measurements up to 2026-11-23 stay in the entry.

## Relations

**Relates to:** [[mcp-binary-symlink]]

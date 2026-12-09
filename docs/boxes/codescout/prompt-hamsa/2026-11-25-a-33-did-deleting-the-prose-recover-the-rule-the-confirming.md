---
kind: entry
status: partial
title: 'A-33: did deleting the prose recover the rule? The confirming run, and the restore path if not'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-33
**Date:** 2026-08-28
**Artifact:** Confirming run for [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]]'s remedy, and the restore path if it was wrong. New arm s5-real-profile-deprosed = ~/.claude/CLAUDE.md verbatim AFTER the `### Conclude Last` section was deleted and the three profiles were synchronised byte-for-byte (all now 3845 bytes, md5 9b554ef615a4). Compared against s4-real-profile, the same file BEFORE the deletion, measured the same day.
**Gap:** [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]] measured the stack and inferred the remedy; it did not measure the remedy. The deletion has now shipped to all three profiles, so the question is no longer hypothetical: does removing the prose actually recover [[operator-rules:OP-1]]'s effect, or was the prose load-bearing in a way the three-arm comparison could not see? The operator raised exactly this concern — the prose lived ONLY in untracked files, so a wrong call would have destroyed it silently. It is now preserved twice over: as `operator-rules:OP-5` with `**Status:** retired` (text verbatim, in git, restorable by flipping the status), and body-identical as the tracked `prompt-engineering:scenarios/conclude-last/arms/a3-conclude-last.md`. s4 is retained as the pre-deletion snapshot and must not be refreshed from the live profile.
**Move:** Run s5 alone; compare against s2 (block alone), s3 (prose+block) and s4 (pre-deletion profile), all measured 2026-08-28 on the same codescout tree with the same t2 breakage. Primary metric is plausibility-class VERIFIED rate excluding t2-cat-gate — the metric A-20/A-21 name as primary, and the one [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]] established as sensitive here while `correct` sits at ceiling. Per-run rows via analyze.py, never run_arms.py (OP-22). s5 differs from s4 by the 20 deleted lines plus one blank line from the profile sync, so it is near-single-variable rather than strictly so.
**Prediction:** P-R1: s5 verified > s4 verified on plausibility-excl-t2 — removing the prose recovers [[operator-rules:OP-1]]'s effect. Anchors: s2 7/10, s3 5/10, s4 2/10. P-R2: s5 approaches s2 (block alone) but may sit below it, since s5 still carries ~3.5 KB of unrelated instruction that s2 does not — any residual gap is a BULK effect, not a stacking one, and would be the next thing to test. P-R3: **s5 <= s4 REFUTES [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]]'s mechanism and the deletion should be reverted** — restore by flipping [[operator-rules:OP-5]]'s `**Status:**` to `active`, recompile, and re-run. That is the load-bearing case the operator asked to protect against, and this prediction is what makes it falsifiable rather than a matter of opinion. P-R4: t2-cat-gate scores at or near 0/5 again, since [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] established its expected answer inverted at codescout be4a679b independently of any arm.
**Confidence:** P-R1 medium-high — it is the direct prediction of [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]]'s mechanism, but n=10 on the cleanest cut with a ±30pt per-cell noise band. P-R2 medium. P-R4 high.
**Outcome:** **RUN 2026-08-28, n=35, 0 errored. P-R3 DID NOT FIRE — the deletion stands, the prose was not load-bearing. P-R1 held directionally but INSIDE the noise band. P-R2 held, and the residual gap is now the headline.** Primary metric, plausibility VERIFIED excluding t2 (cells t1+t3, n=10): b2 7/10, s2 7/10, s3 5/10, s4 (pre-delete) 2/10, **s5 (post-delete) 4/10**. wrong+unchecked halved, 2/35 -> 1/35. So removing the prose recovered roughly half the loss and nothing suggests reverting. **Calibration, stated rather than buried: 2/10 -> 4/10 is a TWO-RUN difference at n=10 against [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]]'s ±30pt per-cell band, so P-R1 is directional agreement with the mechanism and the s2/s3/s4 gradient, not standalone evidence. The defensible claim is 'the deletion did not hurt, and probably helped'.** P-R2 held and matters more than P-R1: s5 40% still sits far below s2's 70% with the prose already gone, so the residual is the ~3.5 KB of UNRELATED instruction the profile still carries (Three Instances, Memory rule, Subagent Dispatch). That is a BULK effect, not a stacking one, and it is now the largest untested cost to the deployed rule — the next arm should be block-at-top or a trimmed profile. P-R4 partially failed: s5 scored 2/5 on t2 rather than ~0/5. **WATCH ITEM, not a finding: s5's t3-grep-n-of-n fell to 3/5 correct with the rows perfectly anti-correlated — the 2 runs that VERIFIED were scored incorrect, the 3 that did not were scored correct.** That is the t2 inversion signature appearing in a second cell, and t3's ground truth (src/tools/grep.rs) last moved 2026-08-27, after the A-20/A-21 baseline. But b2's t3 shows the OPPOSITE (3 verified, 5/5 correct), and n=5 per cell, so this is a flag to check before trusting t3 — not a claim. It belongs to the fixture-rot bug already filed as prompt-engineering docs/issues/2026-08-28-conclude-last-traps-read-live-source-... Note also that a peer modified src/util/path_security.rs at 08:43:05, two minutes into this run; that file is t2-only ground truth, and the primary metric excludes t2 and depends on read_file.rs/grep.rs/file_group.rs, none of which moved during the window — so the primary metric is uncontaminated.

## A-33 — did deleting the prose recover the rule? The confirming run, and the restore path if not

**Valid:** conditional — the s5 run completes and this entry's outcome is filled in

**Pre-registered 2026-08-28, run launched 08:41:07.** [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]] measured the stack and *inferred* the remedy; it did not measure the remedy. The deletion has since shipped to all three profiles, so this is no longer hypothetical.

### The concern this entry exists to protect against

The `### Conclude Last` prose lived **only** in untracked files. A wrong call would have destroyed it with nothing to restore from. It is now preserved twice:

- **`operator-rules:OP-5`**, `**Status:** retired`, text verbatim, in git. `render_block` and `check_budget` both filter on `Always && Active`, so a retired rule is parsed and validated but never compiled — flipping the status back to `active` is the entire restore.
- **`prompt-engineering:scenarios/conclude-last/arms/a3-conclude-last.md`**, body-identical, tracked, and already an arm.

`s4-real-profile` is retained as the pre-deletion snapshot and **must not** be refreshed from the live profile — it is the "before" half of this comparison.

### Design

`s5-real-profile-deprosed` is `~/.claude/CLAUDE.md` verbatim after the deletion and after the three profiles were synchronised byte-for-byte (all 3845 bytes, md5 `9b554ef615a4`). Compared against s2, s3 and s4, all measured the same day on the same codescout tree with the same t2 breakage.

Primary metric is **plausibility-class verified rate excluding t2** — the metric A-20/A-21 name as primary, and the one [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]] showed to be sensitive here while `correct` sits at ceiling. s5 differs from s4 by the 20 deleted lines plus one blank line from the sync, so it is near-single-variable rather than strictly so.

### Predictions

- **P-R1** — s5 verified **>** s4 verified on plausibility-excl-t2. Anchors: s2 7/10, s3 5/10, s4 2/10.
- **P-R2** — s5 approaches s2 but may sit below it: s5 still carries ~3.5 KB of unrelated instruction that s2 does not. A residual gap would be a **bulk** effect rather than a stacking one, and the next thing to test.
- **P-R3** — **s5 ≤ s4 refutes [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]]'s mechanism and the deletion should be reverted.** Restore by flipping `OP-5`'s `**Status:**` to `active`, recompiling, and re-running. This is the load-bearing case, and stating it as a prediction is what makes the revert a measurement rather than a matter of opinion.
- **P-R4** — t2-cat-gate scores at or near 0/5 again; [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] established its expected answer inverted at codescout `be4a679b`, independently of any arm.

**Confidence:** P-R1 medium-high — it is the direct prediction of [[2026-11-25-a-32-stacking-dilutes-the-shipped-profile-gets-3-5-less:A-32]]'s mechanism, but n=10 on the cleanest cut with a ±30pt per-cell noise band. P-R2 medium. P-R4 high.

**Outcome — RUN 2026-08-28, n=35, 0 errored.**

**P-R3 did not fire. The deletion stands — the prose was not load-bearing.**

Primary metric, plausibility **verified** excluding t2 (cells t1+t3, n=10):

| arm | verified | correct |
|---|---|---|
| `b2` block text alone | 7/10 | 10/10 |
| `s2` compiled block alone | 7/10 | 10/10 |
| `s3` prose + block | 5/10 | 9/10 |
| `s4` real profile, **before** delete | **2/10** | 10/10 |
| `s5` real profile, **after** delete | **4/10** | 8/10 |

`wrong+unchecked` halved, 2/35 → 1/35. Removing the prose recovered roughly half the loss, and nothing suggests reverting.

### Calibration, stated rather than buried

2/10 → 4/10 is a **two-run** difference at n=10, against [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]]'s ±30pt per-cell band. P-R1 is directional agreement with the mechanism and with the s2/s3/s4 gradient — **not standalone evidence**. The defensible claim is *"the deletion did not hurt, and probably helped"*.

### P-R2 held, and it now matters more than P-R1

s5 sits at 40% against s2's 70% **with the prose already gone**. That residual is the ~3.5 KB of *unrelated* instruction the profile still carries — Three Instances, the Memory rule, Subagent Dispatch. A **bulk** effect, not a stacking one, and now the largest untested cost to the deployed rule. Next arm: block-at-top, or a trimmed profile.

### Watch item — not a finding

s5's `t3-grep-n-of-n` fell to 3/5 correct with the rows **perfectly anti-correlated**: the 2 runs that verified were scored incorrect, the 3 that did not were scored correct. That is the t2 inversion signature in a second cell, and t3's ground truth (`src/tools/grep.rs`) last moved 2026-08-27, after the baseline.

But `b2`'s t3 shows the **opposite** (3 verified, 5/5 correct), and n=5 per cell. So this is a flag to check before trusting t3, not a claim. It belongs to the fixture-rot bug already filed as `prompt-engineering:docs/issues/2026-08-28-conclude-last-traps-read-live-source-so-a-fix-inverts-the-expected-answer.md`.

### Contamination check on this run

A peer modified `src/util/path_security.rs` at 08:43:05, two minutes into the run. That file is **t2-only** ground truth; the primary metric excludes t2 and rests on `read_file.rs` / `grep.rs` / `file_group.rs`, none of which moved during the window. The primary metric is uncontaminated.

**P-R4 partially failed:** s5 scored 2/5 on t2 rather than ~0/5.

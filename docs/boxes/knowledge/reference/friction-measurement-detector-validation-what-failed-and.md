---
kind: entry
status: in-force
title: 'Friction Measurement: Detector validation — what failed and what replaced it'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

| Predicate | Precision | Lift | Verdict |
|---|---|---|---|
| fire on every error | 27.0% | 1.00x | baseline |
| `repeat_family` (best variant) | 31.2% | 1.16x | reshaped |
| `target_thrash` (≥3 on one target) | 27.1% | **1.00x** | **dropped** — friction-random |
| `route_around` (different tool succeeds on same target) | 21.5% | **0.79x** | **dropped** — firings are agents correctly obeying the gate |
| ~~`S-A OR S-B`~~ | ~~48.0%~~ | ~~1.78x~~ | **S-B FALSIFIED 2026-08-20 — see below** |

`S-A` = consecutive-error run in one session with no intervening success. `S-B` =
`err_family IS NULL`.

**S-B does not survive measurement against `usage.db` itself.** Re-measured with
`scripts/friction-probe.py` (calibrated against TU-7 first — ratios 0.9 / 0.82 / 0.63,
ordering preserved):

| Predicate (usage.db only, 30-day corpus) | NULL | classified | ratio |
|---|---:|---:|---:|
| immediate repeat (TU-7's discriminator) | **2.8%** (2/71) | ~4-5% avg | NULL is **better** |
| same tool succeeds later | 15.5% | 11.2% | 1.38x |
| `calls_to_recovery` | mean **1.13**, 0% unrecovered | mean 1.0–1.67 | mid-pack |
| *(POV1's transcript-joined label)* | *53.2%* | *27.0%* | *1.97x* |

The NULL bucket is **49% librarian/artifact API-shape errors + 31% one worktree-activate
write gate** — one uncovered *surface*, not a general untaught population. Classifying it is
worth doing for taxonomy reasons; it is not a friction detector. **`S-A` survives**: 84 runs
of length ≥2 over 30 days, 16.0% of errors inside one.

Caveat recorded so the mistake is not repeated: one test run during this refutation was
itself invalid — "recovery = a later success sharing `friction_target`" returns ~99%
friction for *both* arms, because `friction_target` is only populated when `is_friction` is
true, so a success essentially never carries one. The divergence from POV1's label is
therefore **unexplained, not attributed**.

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]

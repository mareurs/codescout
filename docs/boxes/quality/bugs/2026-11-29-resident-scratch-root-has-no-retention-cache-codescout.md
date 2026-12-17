---
kind: entry
status: wontfix
title: 'resident scratch root has no retention: ~/.cache/codescout-resident/codescout holds 98 GB in 131 dirs and nothing removes any of them'
closed: 2026-12-13
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-13 open -> wontfix codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
severity: med
status_since: 2026-12-13
---

**What happens:** `scripts/resident-scratch.sh` creates `<root>/<repo>/<name>` and prints it; nothing ever removes a directory there. `docs/conventions/resident-scratch-location.md` gives the place and the move script, and names no end for a directory. The gate pools have `slot_tend`; this root has nothing like it.

**Measured 2026-11-29 on the Linux workstation:** `~/.cache/codescout-resident/codescout` holds 131 directories, 99,859 MB and 1,603,101 files. The largest is `native-feedback-preparation-20261112` (17,449 MB, 683,524 files); `evidence-cohort-20261110` is 29 GB. Directory mtimes: 30 in 2026-10, 101 in 2026-11.

**Why it is not a plain age sweep:** box entries cite evidence by paths under this root (see [[2026-11-28-box-check-is-silent-about-entries-that-cite-evidence-outside]]), and some directories are sealed (`closure.py` records link targets). A sweep that deletes by age breaks those citations silently.

**Expected:** a retention rule that knows which directories are still cited or sealed, and reports the rest before it removes them. The session scratch box of `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` (D1, not built) lives under the same root, with a 14-day expiry-with-notice for dead sessions agreed by the operator on 2026-11-29; the two are different classes and need two rules. Five mining agents read all 131 directories on 2026-11-29: about 55% are cited from git (mostly docs/issues), only about 8% are fully regenerable, at least 37 hold seals or manifests of paid runs, and the GB are pinned repo copies for eval arms. That is an evidence store, not session scratch: a 14-day age rule would break its citations. Only `local/` has a file newer than 2026-11-12. Several directories hold the only copy of a decision (SDD progress.md rulings, review verdicts, prepayment reports), which a retention rule must surface for promotion before any removal. Reports: claude-plugins session scratchpad, resident-mine-1..5.md (not committed).

**KNOWN, narrower:** the open issue `db0811b084ccb409` (docs/boxes/quality/bugs/2026-12-01-the-root-filesystem-is-96-full-again-and-no-component-owns.md, severity high) covers the reclaim lifecycle of all experiment artifacts, resident caches among them, and lists what a cleanup must not touch. This entry adds the 2026-11-29 measurement and the link to the scratch box expiry; fix both under one rule.

**Found by:** a session-log mining session in claude-plugins (2026-11-29).

## Now

Measured 2026-12-11 (read-only), `~/.cache/codescout-resident/codescout`: 135 directories, 107.6 GiB of disk blocks. Classes, first match wins; "cited" = the directory name appears in a tracked file of codescout, claude-plugins, external consumer, researcher or llm-proxy, or in a memory; "sealed" = a seal or manifest file in the top two levels.

| class | dirs | GiB |
|---|---|---|
| written in the last 14 days | 4 | 6.3 |
| cited and sealed | 26 | 71.3 |
| cited, not sealed | 31 | 18.7 |
| not cited, has seal or decision files | 34 | 7.5 |
| not cited, no seal, no decision file | 40 | 3.8 |

No process held any of them. So a retention rule that respects citations can free about 4 GiB here, at most about 11 GiB. This root is not where the disk goes: the same day `docker system df` reported 252 GB of reclaimable images, 160 GB of build cache (65 GB reclaimable) and 45 GB of reclaimable volumes, on a root filesystem at 93% (146 GB free). Nothing was removed.

## Closed

Closed wontfix on the operator's decision, 2026-12-13.

Reasons, from the entry's own measurement (2026-12-11, 135 directories, 107.6 GiB):
- A retention rule that respects citations frees about 4 GiB, at most 11 GiB. The entry says this root is not where the disk goes.
- The root is an evidence store, not session scratch: about 55% of the directories are cited from git and at least 37 hold seals of paid runs. An age sweep would break those citations silently, and a heuristic that guesses "cited" or "sealed" risks the same.
- The sibling entry 2026-12-01-the-root-filesystem-is-96-full-again-and-no-component-owns, which this entry said to fix together with, closed wontfix the same day as a one-off that has not recurred.

The operator recalls that disk pressure was handled by limiting the cargo build cache (recalled as about 40 GB; that figure is not verified). Limits that exist in the repo and on this machine, none of which covers this root: sccache `cache.disk.size` 20 GiB (`~/.config/sccache/config`, 2026-11-05), the gate pool disk budget `CODESCOUT_GATE_DISK_BUDGET_MB` default 128 GiB and `CODESCOUT_GATE_DISK_COLD_MB` default 32 GiB (`scripts/slot-pool.sh`, `disk_budget_admit`).

Nothing was deleted or changed. Reopen as a new entry if the resident root causes a disk-full event. Options then, from the entry: a report-only class listing (recent, cited, sealed, other) or a manifest written by `scripts/resident-scratch.sh` on create.

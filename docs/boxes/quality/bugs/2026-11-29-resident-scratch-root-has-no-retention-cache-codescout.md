---
kind: entry
status: open
title: 'resident scratch root has no retention: ~/.cache/codescout-resident/codescout holds 98 GB in 131 dirs and nothing removes any of them'
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
status_since: 2026-11-29
---

**What happens:** `scripts/resident-scratch.sh` creates `<root>/<repo>/<name>` and prints it; nothing ever removes a directory there. `docs/conventions/resident-scratch-location.md` gives the place and the move script, and names no end for a directory. The gate pools have `slot_tend`; this root has nothing like it.

**Measured 2026-11-29 on the Linux workstation:** `~/.cache/codescout-resident/codescout` holds 131 directories, 99,859 MB and 1,603,101 files. The largest is `native-feedback-preparation-20261112` (17,449 MB, 683,524 files); `evidence-cohort-20261110` is 29 GB. Directory mtimes: 30 in 2026-10, 101 in 2026-11.

**Why it is not a plain age sweep:** box entries cite evidence by paths under this root (see [[2026-11-28-box-check-is-silent-about-entries-that-cite-evidence-outside]]), and some directories are sealed (`closure.py` records link targets). A sweep that deletes by age breaks those citations silently.

**Expected:** a retention rule that knows which directories are still cited or sealed, and reports the rest before it removes them. The session scratch box of `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` (D1, not built) lives under the same root, with a 14-day expiry-with-notice for dead sessions agreed by the operator on 2026-11-29; the two rules should be one.

**KNOWN, narrower:** the open issue `db0811b084ccb409` (docs/issues/2026-11-14-root-fs-96pct-no-reclaim-lifecycle-for-experiment-artifacts.md, severity high) covers the reclaim lifecycle of all experiment artifacts, resident caches among them, and lists what a cleanup must not touch. This entry adds the 2026-11-29 measurement and the link to the scratch box expiry; fix both under one rule.

**Found by:** a session-log mining session in claude-plugins (2026-11-29).

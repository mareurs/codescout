---
kind: entry
status: open
title: 'Five decisions wait for the operator: usage.db member rows, edit_stale_match, pre-commit advisory, doctor scope=repo, E7c-1 minors'
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-28 edited:title codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-28
---

Five decisions wait for the operator. They come from session 966ccd7c (2026-12-17), which kept its two residuals open for this list. The work around them is done: `box.save_state` (e8510bd26, merged in d21abea27) and the skeleton race (8076cb1fe) are in `experiments`.

1. **usage.db member rows:** which direction the rows of door and `codescout py` calls take for member projects.
2. **edit_stale_match:** whether `edit_file` applies a unique near-miss of 0.95 or more by itself: [[2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8]].
3. **Pre-commit advisory for a shared tracker commit:** whether to build it; it needs a cached provenance index.
4. **doctor scope=repo scans:** decision C of 2026-12-08, to revisit when the margin is under 10 s: [[2026-12-01-doctor-scope-repo-has-no-total-time-bound-the-per-member-git]].
5. **E7c-1 minors, items 4 to 6:** [[2026-12-18-bl-87-e7c-1-minors-items-4-to-6-are-left]].

**Also left on 2026-12-17, no decision needed:** the references slow tail (13.4% of claude-code calls took 10 s or more; its entry stays landed with `unverified`); the observer wire test did not fail in 128 and 256 loops; the operator declined a full-suite scan under HOGS=128 CORES=62-63.

**Lessons for a load probe:** a probe that sets TMPDIR for a cargo run starts the shared sccache server with that TMPDIR. Run build and load in one `with-slot.sh` call, in a worktree of your own: a peer merge into the main checkout between the phases forced a rebuild under load (66 min lost).

**Recommendations of a session, 2026-12-31. No one has decided them; the session was closed before an answer.**

1. usage.db member rows: keep them in the database of the outer project, and record the member in `project_root`. This repairs the statistics and does not move the write lock. The bug is `low`.
2. edit_stale_match: no. In the measure of December the strict merge gave the right text in 11 of 14 cases; the others would be wrong edits with no error.
3. Pre-commit advisory: do not build it. One file per entry brought the collisions in `docs/trackers/` to 0 per week.
4. doctor scope=repo: yes, a time limit for the 15 scans that have none. Measured that night: 48 s on a loaded machine, and two runs that did not end in 118 s during a build. Not checked: whether the 60 s limit holds for shell calls. This may go against decision C of 2026-12-08, so read that first.
5. E7c-1 minors: item 6 becomes an entry in claude-plugins; items 4 and 5 stay in their entry.

After a yes: write each decision in its own entry and close this one. Items 1 and 4 stay open bugs.

**Done when:** each of the five has a decision, recorded in its own entry.

**Promoted from:** scratch box of session 966ccd7c-c443-48a4-8f56-f284200a07d6, entry 2026-12-17-state-dir-bug-fixed-by-box-save-state-e8510bd26-merged (moved by the root view of session e8ce5bac-be54-4db2-9bf8-308aa94c9c49)

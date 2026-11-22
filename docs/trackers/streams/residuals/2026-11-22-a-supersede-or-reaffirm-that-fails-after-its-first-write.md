---
kind: entry
status: open
title: A supersede or reaffirm that fails after its first write leaves a file that no record and no commit line covers
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: Opus review of fc5712385 (fix/box-batched-supersede-20261122)
status_since: 2026-11-22
---

In `supersede_through` and `reaffirm_through` (src/cli/boxes/write.rs), `box_supersede` can fail after `file_entry` wrote the new decision (`set_anchors` fails, or an old fails `rewrite_entry`). The code then returns `refused` before `land_decision` runs. The new file is written, not recorded and on no commit line. The refusal hint says to run `codescout box <b> close <old> superseded`; in a batched box those closes record the olds, so `flush` commits olds that say `**Superseded by:** [[new]]` while the new file stays untracked: a dangling link in history.

Reaffirm has a related case. `set_anchors` succeeds, `rewrite_entry` fails, and the hint says to repeat the call. The repeat reads its pre-image after the anchor write, so the record's pre differs from HEAD and `flush` judges the file Stuck.

Before the change the behaviour was the same (nothing recorded), so this is a gap, not a regression.

Fix direction: a structured error that carries the new path and the olds closed so far, so the caller records them before it refuses. Add a test that makes `rewrite_entry` fail on the second old of a batched box.

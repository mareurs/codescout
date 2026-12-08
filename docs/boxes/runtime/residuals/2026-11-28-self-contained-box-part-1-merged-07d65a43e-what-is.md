---
kind: entry
status: open
title: 'Self-contained box part 1 merged (07d65a43e): what is unverified, what is open, and the review findings deferred'
created: 2026-11-28
direction: box
entry_kind: residual
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
source: docs/superpowers/plans/2026-11-27-self-contained-box-part-1-code-in-the-box.md
status_since: 2026-11-28
---

**Merged:** the branch feat/self-contained-box-20261127 (18 commits) is on experiments as 07d65a43e, by fast-forward, not pushed. Spec: docs/superpowers/specs/2026-11-27-self-contained-box-design.md. Plan: docs/superpowers/plans/2026-11-27-self-contained-box-part-1-code-in-the-box.md. Verbs live in docs/boxes/<box>/<collection>/scripts/, docs/boxes/<box>/scripts/ (box verbs) and docs/boxes/scripts/ (root verbs). The old place .codescout/box/scripts/ is refused until `codescout box migrate`. `scripts` is reserved, `tests` is free.

**What is NOT verified.** The operator waived the integration gate. The disk pool was over budget twice (needs 196608M and 163840M, budget 131072M), so even the targeted runs were refused. Verified: on 9c1dc6e34 the whole package 14523 passed, Python light lane 2839 passed; on the merged tree cli_box and cli_call 384 of 384 passed. Not run on the merged tree: the full gate (lean lane, local-embed, doctests, fmt-mine, audits), the cli::boxes, librarian::lifecycle and prompts unit tests (refused a third time: the disk pool is over budget). The Python light lane ran later on the merged tree: 2847 passed, 7 skipped. The last rebase brought in about 50 upstream commits. Run the gate when the pool has room and read any red as probably from that rebase.

**Open work, each needs the operator**
- ../claude-plugins and ../claude-plugins-regroup-experiment are on the old layout: the new binary refuses every box command there, hooks that call `codescout box frictions note` included. Run `codescout box migrate` (dry run first); repoint scripts/sync-frictions-box.sh, tests/test-frictions-box.sh and their harness.md. The hold-ack-probe experiment under patterns/patterns moves under scripts/.
- About 10 other codescout worktrees still track the old place: they rebase onto experiments, they do not migrate.
- Part 2 is not planned: the `files:` readme key (required, hidden, schema per entry kind), hidden.sha256, and refusal of a status write that breaks the contract (spec Goals 3 and 4). The extraction-eval box of the extended-crawler session needs it.
- Open decisions: should `box flush` be exempt from the old-place gate (the Stop hook shows a systemMessage each turn until a repo migrates); should migrate plan per-file moves when a new scripts/ already exists.

**Review findings deferred (all minor; file:line as of the review, before the rebase)**
- Docs and comments: layout.rs:122-125, scan.rs:161-174 and :188-194, key_gate.rs:98-99, commit.rs:203-205 name only files/ and .hidden/; new.rs:802-806 check_box_is_free docstring says it matches the door; codescout.py:31-32, :606, :611 (box), :624 (dir) docstrings do not describe a box verb; harness.md states where verbs live three times (:18, :38, :51); harness.md:53 lacks the hyphen-to-underscore rule of test names; harness.md does not describe the box-verb commit step; src/main.rs:218 has a 245-character doc line; scripts/repoint_files.py:6 calls a root verb a box verb; docs/RELEASE.md step 5 glob style.
- Tests: no relayout test for the SCRIPTS_FOLDER arm (relayout.rs:328-333); no direct test of the timeline/load.rs:139 skip; a_box_or_a_collection_named_scripts_is_refused asserts contains("scripts"), always true; the pycache test (cli_box.rs:385) does not assert check clean; the exemption test of the gate does not assert the migrate plan or that the gate clears; the --json refusal of the gate is untested (the Stop hook parses it); `if reason.is_empty()` of the box commit step has no test; now/edit with collection= are covered only through add (parametrize over BOX_WRITES).
- Behavior: create_lifecycle.rs:545 the door adopts a leftover non-empty scripts/; per-group commit lines do not name their collection (run_verb.rs:642); an unknown verb at a box key and the help card list no box verbs (on_box.rs:170-177); the box-key rule is written twice (as_box_key names.rs:225 and aim()); box-verb state .codescout/box/state/<box>/.box is never released and a box verb's before-set walks the whole box folder; the gate starts one `git ls-files` per cache folder and two symlink_metadata calls on the hot path; template bundles with flat .py files are left out with a note and migrate has no template step; uppercase README.md of a live collection makes its verbs refused as "no collection exists" (migrate.rs:1039-1040); a tool cache directly in .codescout/box/scripts or a box folder is read as a box (confusing, safe); the migrate commit message still says "move the trackers" for a verbs-only run (migrate.rs:1505); the nested-folder refusal and the tracked-leftover hint lack "if it is your own folder, rename it" and "compare with the file at the new place first"; the by-hand listing does not check .gitignore; the --json refusal lists every file; root.rs holds_only_cache knows only __pycache__ for the old .codescout/scripts layout; the chained sentence of legacy_folder_problems is prose ("; then run ...", use &&).
- Leftovers: the root view still shows "box missing" for the old one-level state folders .codescout/box/state/{adr,albert-feedback,bugs,...} (regenerable, not from this work).

**Rulings R1-R23** (each with its cost if wrong) and every per-task review result are in the attached progress.md. The final-fix-report.md and rebase-report.md are attached too.

**Triage 2026-12-08 (verified at the bytes).** Closed since this entry: "Part 2 is not planned" (part 2 merged as 14b04e19a, see [[2026-11-28-file-contract-part-2-merged-14b04e19a-what-is-open-and-the]]); `../claude-plugins` is on the new layout (it has `docs/boxes` and no `.codescout/box/scripts`). Not re-read: the unverified-gate paragraph (later gates ran, but this entry names none), the two open decisions (`box flush` and the old-place gate; `migrate` per-file moves), and the deferred minors of the review.

---
kind: entry
status: open
title: 'Door writes in the real transcripts, 60 days: 3 sessions ran the door, none of the writes is a real one, so the attribution of 0a9becf4a has no evidence yet'
created: 2026-11-20
direction: code-mode
entry_kind: measurement
log:
- '2026-11-20 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/trackers/ledgers/horizon/2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes.md
status_since: 2026-11-20
---

**Method.** A read-only script (scratchpad, not filed in the repository) loads `scripts/file-provenance.py`, reads the Claude and Codex histories modified in the last 60 days (claude 2934 files, codex 201; the 14-day window gives claude 1446, codex 201 and the same counts) with the scan's own readers and no cache, keeps the `Bash` and `mcp__codescout__run_command` calls whose command text names `codescout call doc`, and runs `write_targets.door_calls`, `static_targets` and `catalog_targets` on them. Run on `experiments` after `0a9becf4a` landed, 2026-11-20, from the main checkout.

**Result.** 0 unreadable history files. 3 sessions ran the door; 1 of them wrote through it. 66 commands only mention the door. 9 commands run it with an input the parser does not return, 9 door reads parse, 2 door writes parse, and both of those 2 have no target.

**What the 2 parsed writes are.** Both come from this session (`1d44c2d2`) and are the wrong-type calls it made on purpose: `augment` with `id` 5, and `create` with `collection` 5 and no `rel_path`. No target is the right answer for both. So the corpus holds no real door write that the attribution reads: 0 of 0, which is no evidence about how well it works on real ones.

**The 9 unreadable commands, by what they are** (the script's own label is wrong for four of them: a `$` in `$?` and a `-` that belongs to `python3 -I -` hid the real cause): 4 are `--schema` runs, which write nothing. 2 are `| codescout call doc - --project .` from one peer session (`912f6230`): input from a pipe plus `--project`, skipped by design, and the real shape that a peer uses. Whether those 2 are writes is not known, because the piped text is not in the command. 2 are heredoc commands of this session that start with `--schema`. 1 is a line of this session's commit message that begins with `(codescout call doc '<json>')`, a false match: see the residual on door text inside a quoted string or a heredoc.

**Instrument limit.** The door has been in use since 2026-11-18, so 60 days and 14 days give the same counts, and the sample is small: 3 sessions, 11 parsed calls, 2 writes. The instrument reads the command text of `Bash` and `run_command` only: a door call made inside a `codescout py` script, or a call whose input comes from a pipe or a file, is not in it. A rerun when more sessions use the door is what gives a rate.

**Update 2026-11-22.** The scan did not read the short form `codescout doc create|update|move|link`, which the project prompt now teaches. Fixed in `9cb404de6` (patch-id `92d8b432b897`); the bug is archived at `docs/issues/archive/2026-11-22-file-provenance-does-not-read-the-doc-short-form.md`. A read-only count over the 819 Claude histories modified since 2026-11-18 (scratchpad script, not filed) finds 5 short-form write commands (3 `create`, 2 `update`, from 2 sessions) and 48 JSON-form door writes (27 `update`, 12 `create`, 3 `delete`, 3 `graft`, 2 `move`, 1 `augment`). So the corpus now holds real door writes, and the rerun this entry asks for can be made. It has not been made: the count above reads command text and is not the attribution rate, which is the share of door writes whose target the scan recovers.

**Rerun 2026-11-22.** The same read-only scan, over 1,116 Claude and 135 Codex histories modified since 2026-11-18 (scratchpad script, not filed; 3 Claude coverage gaps), finds 93 door writes that the parser returns: 81 in the JSON form and 12 in the short form. The scan recovers a target for 75 of the 93 (80.6%). By form: 63 of 81 JSON-form (77.8%) and 12 of 12 short-form. By action: update 48 of 50, move 4 of 4, graft 2 of 3, create 20 of 31, delete 1 of 4, augment 0 of 1. 13 sessions made a door write.

**The 18 writes without a target.** 10 are collection-mode creates: the call has `collection` and no `rel_path`, so the server picks the path and the call does not name it. 4 of those 10 carry a title that says probe, or `dry_run`; their outcome was not checked. 3 are deletes of an id that the catalog no longer holds, which is expected, because the delete removed the row. 2 are updates: one names the id of a bug file that a move re-keyed, and one has a path in `id` (not checked). 2 are the wrong-type calls of 2026-11-20 that the first measurement named. 1 is a `graft` with no id (not checked). A short-form `create` must carry `--rel-path`, so the short form has no collection-mode loss.

**The denominator is not all door writes.** The parser returned no object for 95 commands that match the door pattern. 16 of them are reads (7 `--schema`, 9 `--help`). The other 79 are 61 `@file` inputs, 7 with `--project` or `--repo`, 10 with `$` or a backtick in the command, and 1 of another shape (the kinds are a regex on the command text). The parser skips these by design, and an unknown share of the 79 are writes. So 80.6% is the rate over the writes the parser reads, not over all door writes. 18 short-form write commands match the short pattern and 12 parse.

**Correction.** The update of 2026-11-22 above called its 48 writes JSON-form. The script used `write_targets.door_calls`, which reads both forms, so the 48 held the short-form writes too. The split in the rerun is the correct one. The two scans also differ in corpus (819 Claude files then; 1,116 Claude and 135 Codex files now), and that difference is not reconciled.

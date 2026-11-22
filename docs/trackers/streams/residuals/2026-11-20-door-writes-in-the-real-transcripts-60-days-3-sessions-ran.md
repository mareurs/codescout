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

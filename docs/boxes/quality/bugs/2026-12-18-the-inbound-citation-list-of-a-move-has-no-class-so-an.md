---
kind: entry
status: fixed
title: the inbound-citation list of a move has no class, so an immutable document can be repointed
anchors:
- src/librarian/tracker_migration/inventory.rs sha256:7f0728be9b82dd8a6383a9701bf51b0c3c5bfbcd386be4c08e369484e5218b1b
claimed_by: codescout:53442150-b8fe-42da-8e11-5db8672645c2
closed: 2026-12-20
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-19 open -> taken codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 taken -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: low
status_since: 2026-12-20
unverified: not reproduced on HEAD at filing; taken from the friction
---

**From friction:** 2026-12-17-the-inbound-citation-list-of-a-move-has-no-class-and-the

## Summary
`inbound_path_citations` of `doc(move)` mixes live documents, audit logs (`.codescout/audit/*.jsonl`), recorded eval data, archived issues and eval preregistrations, with no class. The agent writes an exclusion list by hand and may edit an immutable document.

## Symptom
The `PathHit.frozen` flag (inventory.rs) is documented as "the file is frozen (`CLAUDE.md`, a memory); nothing edits it". In the inventories it was true for manual pages, archived issues and a research report, and false for live trackers. Nothing marks an eval preregistration as immutable: a helper repointed links in three preregistration documents. No document says whether that is acceptable.

## Reproduction
Run `doc(move)` on a file cited by a preregistration, an audit log and a live tracker; compare the `frozen` values. Not reproduced on HEAD at filing.

## Root cause
`PathHit.frozen` is a single boolean with a narrow rule; there is no declared class per citing file.

## Evidence
Reporter's commit repointed the preregistrations.

## Fix
One declared class per citing file (live, archive, recorded data, immutable), read from the file or its folder, and one rule per class.

## Tests added
`librarian::classify::tests::a_record_is_an_archived_file_or_a_dated_snapshot_by_the_first_matching_rule` and `librarian::tools::mv::tests::the_records_among_the_citing_files_are_named` (exact subset of the answer; with `is_record` always false both fail).

## Resume
Landed in ce8cecf3a (gate green, released). Decision: two classes, not four. Live files are re-pointed; a record (archived document, dated snapshot, or any path a rule marks so) keeps its old path, because every non-live class got the same rule. The class is read from the classifier rules that already exist (`status = archived`, `time_scope = dated_snapshot`, per-project override in `.codescout/librarian.toml`, any file type), so no new file or parser. The answer carries `inbound_citations_recorded`, a subset of the capped `inbound_path_citations`. This repository declares its preregistrations and `docs/evals/data` as records.
Costs and gaps: a declared record needs a `kind` in its rule (the data rule uses `unknown`, the kind its markdown has without a rule); a frontmatter marker is not read, only the path; a closed box entry has no rule and is listed as live; the rule only names records, nothing edits a file yet. Not run: `doc(move)` with the installed binary on this repository.
Unblocks the inbound half of 2026-12-18-doc-move-leaves-the-relative-links-of-the-moved-file-and-of: repoint the live files only.

## Closed

Fixed by 3d586c7b4 (is_record, src/librarian/classify.rs:249; inbound_citations_recorded, src/librarian/tools/mv.rs:836), and c59bbcbd6 makes fix_inbound_paths skip records (mv.rs:208). The commit this entry cited, ce8cecf3a, only escapes quotes in a schema text; it is not the fix. Tests a_record_is_an_archived_file_or_a_dated_snapshot_by_the_first_matching_rule (classify.rs:347), the_records_among_the_citing_files_are_named (mv.rs:1560). Residual: two classes (live, record), not the four the Fix line wanted; a frontmatter marker is not read, only the path; a closed box entry counts as live.

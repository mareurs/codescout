---
kind: entry
status: open
title: 'E7b-1 minors: shared-reason matching by string, two doc clauses, test gaps and the duplicated landing judge'
anchors:
- src/librarian/catalog/event_text.rs sha256:86e6b2351f9c1e0c0c327336bc1b09f87dcbe1bd8a803b15fe3d5f35c0c0cafc
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Summary:** Minor findings of plan E7b-1 (an event or link with no text home is refused), parked at the end of the branch `feat/e7b1-shared-refusals-20261125`. None changes a result today. Found by the task, final and fix-wave reviews; the SDD ledger that held them is deleted. Line numbers are as the reviewers read them, not re-verified.

**Symptom:**
1. `src/librarian/catalog/event_text.rs:532-538` (`refusal_on_shared`) picks its where-instead clause by the suffix of the reason string, and `SHARED_DOCUMENT_PREFIX` (`src/librarian/tools/event_create.rs`) matches the verdict by string. A fourth reason added to `shared_document_refusal` would be skipped silently or get the "fix the frontmatter" advice. Any new shared reason must arrive with a typed enum.
2. Parent spec `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md:252-253` says "Only the old arm's `rel is not a label` and `target not nameable` keep the row"; the old arm also keeps the row on `source file is not in this worktree` (`src/librarian/tools/link.rs:369-370`).
3. `src/prompts/guides/librarian.md:243-245` omits the fallback to the old arm on a checkout that reads the derived index (a source, or a superseded destination, that only the old catalog holds; test `link_derived_tests.rs:795`, `skipped: target not nameable`). The manual `docs/manual/src/concepts/artifact-cli.md` names it.
4. Test gaps: no call-level test of a source whose frontmatter does not parse, on either verb or arm; no test downcasts a link refusal to `LibrarianRecoverableError`; no test that a ledger already holding the identical relation line is `unrecoverable` in the cutover (`src/librarian/cutover/links.rs`, R7); `tests/cli_cutover.rs` has no link FROM a ledger; the augment test `a_declared_goal_tracker_reports_that_its_gate_check_was_not_recorded` checks only the `not recorded: ` prefix; `the_old_arm_skips_the_twin_when_the_worktree_has_no_copy` does not assert the shadow row; `a_note_on_an_unreadable_document_is_refused` asserts nothing on non-unix.
5. Duplication: `preflight_twin` (`event_create_derived.rs`) repeats the check order of `twin` and of the old arm's `single_writer_target`; "judge the landing file before the fork" is written twice (`event_create.rs`, `link.rs`); the old link arm has no second check inside its transaction (the old event arm has one); `event_create` reads the document twice (pre-check and transaction).
6. Wording: the `also_mutates` where-instead clause (`event_create_derived.rs`) is awkward and omits "drop it from also_mutates"; `TARGET_INSTEAD` (`link.rs`) "link to a document that has one key" is ambiguous; `worktree.rs` `write_landing` doc omits that an unknown id returns `(id, None)`; `links.rs:28` has a ~150-character doc line; no guide or manual page documents the `gate_check` field of `doc(augment)`.
7. If the `box/collection` address form of peer branch `feat/box-collections-20261124` lands, two strings change: `event_text.rs:533` and `event_create_derived_tests.rs:469`.

**Root cause:** Choices made to finish E7b-1 inside one plan: string matching for three reasons, one-clause doc omissions, per-task test filters, code kept in two places because E7c deletes the old arm.

**Fix:** Not done. Items 1, 4 and 7 are worth a pass before E7b-2 adds a reason or E7c removes the old arm. Items 5 and the old-arm halves of 4 and 6 vanish with the old arm in E7c.

**Resume:** Read at the start of E7b-2 (item 1 is a precondition) and of E7c.

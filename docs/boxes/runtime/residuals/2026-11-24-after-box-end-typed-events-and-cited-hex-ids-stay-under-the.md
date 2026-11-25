---
kind: entry
status: dropped
title: 'After box end, typed events and cited hex ids stay under the id of the old path: events need a file home'
closed: 2026-11-25
created: 2026-11-24
entry_kind: residual
log:
- '2026-11-24 open created codescout:0f3e4e37-cd57-4998-b432-92250011c889'
- '2026-11-25 open -> dropped codescout:e92f6828-30de-424b-8042-683a37e13e68'
source: operator, session of 2026-11-24, from the check of the entry on re-keying in end
status_since: 2026-11-25
---

On a checkout that is opted in (the committed `.gitignore` holds `/.codescout/derived.db*`, as it does here), `codescout box <key> end` takes the typed-events arm of E6a-R8 (`src/cli/boxes/end.rs`, `derived_answer`). It prints `old_id` and `new_id` per moved file, names no graft step, and says the typed events stay under the id of the old path. The test `doc_graft_from_the_old_id_to_the_new_path_refuses_on_a_derived_checkout` fails if a graft from the old id becomes possible. So re-keying rows in `end` (the fix of [[2026-11-22-end-leaves-the-catalog-rows-of-a-moved-stream-behind-re-key]]) serves only a checkout that is not opted in, and it would undo R8 here.

**What stays broken after `end` on this checkout.**

- The typed events, params and link rows of a moved file stay keyed by `sha256(old absolute path)`.
- A tracked file that cites the old hex id no longer names the file.

**Measured 2026-11-24** (instrument: a script that computes `sha256(absolute path)[:16]` for the 103 `.md` files under `docs/trackers/streams/` and runs one `git grep -F -f` over tracked and untracked files). Three non-log files cite such an id: `.codescout/memories/albert-feedback-state.md`, `docs/boxes/quality/bugs/2026-11-22-four-response-shape-defects-re-checked-from-albert-s-batch.md` and `docs/boxes/knowledge/horizon/2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first.md`. `.codescout/audit/ripper-65e654-202611.jsonl` cites many more; it is a historical log and should not be rewritten. Blind spot: the ids hold for this checkout's absolute path only; a clone elsewhere derives other ids. I did not run `end` on a real stream, so I did not see the printed `old_id`/`new_id` lines.

**Direction.** The real fix is E6b or E7 of the artifact identity work: give typed events a home in the file, so a rename carries them. Until then, `end` could print the `codescout box repoint` command for the ids that tracked files cite; that is smaller and does not touch R8. Ask the owner of E6b/E7 before any code. Check first whether tasks of E6a after Task 5 changed the typed-events arm.

**What would close it.** A decision from the owner of E6b/E7: either events get a file home, or `end` carries the repoint of cited ids.

## Now

**Asked 2026-11-24 (the owner of E6a and E6b, session `71d13fb6`, via `ask_session`; its answer is a self-report as of 07:53 UTC) and checked at the bytes.**

- **The owner did not know** whether a task after E6a Task 5 changed the typed-events arm (question 1) or whether a plan gives typed events a home in the file (question 2).
- **Found at the bytes: E6b Task 14, `43d0d0a1d`, changes the direction.** It is on `feat/e6b-derived-writes-20261123` (worktree `.worktrees/e6b-derived-writes-20261123`, tip `a763e3732`) and is **not** an ancestor of `experiments`. It edits `src/cli/boxes/end.rs` (+255 -53) so that `end` on a derived checkout names the carry: the sentence says `doc(action="graft", from_id=<old_id>, into_id=<new_id>, force=true)` carries the typed events, and under `--json` each `kept_under_old_id` entry has a `next` with that call filled in. `doc(graft)` gives the new id a row when the derived index holds the file and the old catalog has none (E6b-R25). So the premise "no step carries the events" holds on `experiments` today and stops holding when E6b lands.
- **What stays open after E6b:** one `graft` call per file with typed events (the number that made the old entry say about 64 grafts for `residuals`), and the three tracked files that cite old hex ids (Task 14 does not mention citations; not read in full). The audit log stays as it is.
- **Do not write code in `end.rs` now.** Any change would collide with Task 14 (255 lines in the same file). Start after E6b merges, and re-read `derived_answer` then.
- **Of the three questions, the third got a partial answer:** a printed hint that only names a command and makes no graft would not, on the owner's reading, fail the R8 test. Unchecked; the E6b branch has changed that test's premise.
- **Commits that touch `end.rs` on `experiments` since 2026-11-23:** `54703e85b`, `b06c91d15`, `5c91e69a2` and `2b94c42b9`. I did not read the diffs of the last two.

**What would close it:** E6b merged, then one look at whether a batch form of the graft (one call for all files of a stream) is needed, and a decision on the cited hex ids (a `codescout box repoint` line in the answer of `end`).

## Closed

The premise is gone, as for [[2026-11-22-end-leaves-the-catalog-rows-of-a-moved-stream-behind-re-key]]: `end` no longer moves entry files (`src/cli/boxes/end.rs`: `ended` writes `ended:`, `release_folders` removes only the verb copy and the state folder), so the id of a stream entry, `sha256(absolute path)`, does not change, typed events stay with their file and cited hex ids stay valid. The move that did change ids was the one of the migration (`box migrate`), which is a one-time move; citations by hex id of a migrated entry are not covered here. Checked in the code on 2026-11-25.

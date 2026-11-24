---
kind: entry
status: open
title: 'After box end, typed events and cited hex ids stay under the id of the old path: events need a file home'
created: 2026-11-24
entry_kind: residual
log:
- '2026-11-24 open created codescout:0f3e4e37-cd57-4998-b432-92250011c889'
source: operator, session of 2026-11-24, from the check of the entry on re-keying in end
status_since: 2026-11-24
---

On a checkout that is opted in (the committed `.gitignore` holds `/.codescout/derived.db*`, as it does here), `codescout box <key> end` takes the typed-events arm of E6a-R8 (`src/cli/boxes/end.rs`, `derived_answer`). It prints `old_id` and `new_id` per moved file, names no graft step, and says the typed events stay under the id of the old path. The test `doc_graft_from_the_old_id_to_the_new_path_refuses_on_a_derived_checkout` fails if a graft from the old id becomes possible. So re-keying rows in `end` (the fix of [[2026-11-22-end-leaves-the-catalog-rows-of-a-moved-stream-behind-re-key]]) serves only a checkout that is not opted in, and it would undo R8 here.

**What stays broken after `end` on this checkout.**

- The typed events, params and link rows of a moved file stay keyed by `sha256(old absolute path)`.
- A tracked file that cites the old hex id no longer names the file.

**Measured 2026-11-24** (instrument: a script that computes `sha256(absolute path)[:16]` for the 103 `.md` files under `docs/trackers/streams/` and runs one `git grep -F -f` over tracked and untracked files). Three non-log files cite such an id: `.codescout/memories/albert-feedback-state.md`, `docs/trackers/ledgers/bugs/2026-11-22-four-response-shape-defects-re-checked-from-albert-s-batch.md` and `docs/trackers/ledgers/horizon/2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first.md`. `.codescout/audit/ripper-65e654-202611.jsonl` cites many more; it is a historical log and should not be rewritten. Blind spot: the ids hold for this checkout's absolute path only; a clone elsewhere derives other ids. I did not run `end` on a real stream, so I did not see the printed `old_id`/`new_id` lines.

**Direction.** The real fix is E6b or E7 of the artifact identity work: give typed events a home in the file, so a rename carries them. Until then, `end` could print the `codescout box repoint` command for the ids that tracked files cite; that is smaller and does not touch R8. Ask the owner of E6b/E7 before any code. Check first whether tasks of E6a after Task 5 changed the typed-events arm.

**What would close it.** A decision from the owner of E6b/E7: either events get a file home, or `end` carries the repoint of cited ids.

---
kind: entry
status: open
title: 'Ten per-task reviews were green and the gate was red: a test that only the full gate runs caught a write-only OpenOptions'
created: 2026-11-14
entry_kind: friction
status_since: 2026-11-14
---

## F-4 — Ten per-task reviews were green and the gate was red: a test that only the full gate runs caught a write-only OpenOptions

**Valid:** dated 2026-11-14

**Observed:** Tools part 1 (plan `67870a11f0ed7a0e`) ran ten tasks, each with an Opus task review that passed. The first full gate on the unmerged branch (`3c74bb536`) was red in both nextest lanes with one failure: `librarian::read_door::tests::no_librarian_production_read_bypasses_the_read_door`. The scanner matches the path `OpenOptions::new` and cannot tell a write from a read. Task 6's exclusive create (`create.rs`, `.write(true).create_new(true)`) tripped it. The fix was one `ALLOWED` entry in `read_door.rs`, the same shape as the existing `workspace.rs` and `catalog/audit/shard.rs` entries.

**Expected:** that ten green task reviews, each with focused tests run by the implementer, left only integration issues for the whole-branch review.

**Cost:** one fix-wave item and one extra gate cycle (about 7 minutes of gate time plus the dispatch). No code reached `experiments` or `integration` red. The task reviewers were told not to re-run the suite, so no per-task review could have seen it.

**Rests on:** the gate output (`GATE EXITS -> FMT=0 CLIPPY=0 LEAN=100 DEFAULT=100`, one FAIL line per lane, panic text at `read_door.rs:1500`), read on 2026-11-14.

**Fix:** an implementer who adds an `OpenOptions`, `fs::read` or `File::open` call under `src/librarian/` should run the read-door test alone at the task, not at the gate. `scripts/with-slot.sh cargo test --lib no_librarian_production_read_bypasses_the_read_door` takes about two seconds. Not yet written into the implementer brief template.

**Index row:** | F-4 | 2026-11-14 | med | process-gap | open | **Ten green task reviews, red gate** — the read-door scanner flags a write-only `OpenOptions` and runs only in the full gate |

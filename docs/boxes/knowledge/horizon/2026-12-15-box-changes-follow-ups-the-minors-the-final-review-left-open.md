---
kind: entry
status: open
title: 'box changes follow-ups: the minors the final review left open'
created: 2026-12-15
entry_kind: idea
log:
- '2026-12-15 open created codescout:51591e0b-6238-49fd-9e2d-25dbbe0271a7'
status_since: 2026-12-15
when: later
---

**Rests on:** [[2026-12-15-codescout-box-changes-a-session-sees-which-entries-of-the]]

`box changes` shipped on 2026-12-15 (head `30540d7ed`). The final review and its fix wave left these minors open. None blocks use. Each line names where it lives.

## What exists today

Gate green on the merged tree. The three Important findings of the final review (answer cap, hash scope with `version`, liveness sweep) and the cap classification are done. What follows is polish and small gaps.

## Behaviour gaps

- A removed collection is never reported (`diff` doc, `changes.rs`). `box mv` shows only `+ collection` at the new address. A `- collection` line costs one line.
- After a cut answer, the next header says `changes since <now>` while it still shows leftovers. The trailer says to run again; the header is misleading.
- `--since` cannot go below one day, so one day that alone exceeds the cap has no way to the cut collections.
- `--since` prints a status move with `+`. Cheap fix: `>` when `status_since >= date > created`.
- `ensure_baseline` stores no carry-overs. An entry unreadable at the first call prints as a false `+` once; a collection that did not load at the first call prints `+ collection (N entries)` once.
- A liveness probe that wrongly says dead (a PID namespace) loses a baseline after 1 hour idle, and `ensure_baseline` retakes it without a word.
- Narrow first-call race: two parallel first calls plus a peer write within about 400 ms. Record only.
- A double read when the first call of a session is `changes` (about 400 ms once). An early return in `ensure_baseline` for the key `changes` fixes it.

## Wording and measurement

- Text and JSON use different budgets: JSON uses the full `CHANGES_CAP`, text subtracts the first line. JSON can reach 1.5 to 2 times 4,000 bytes while `USAGE` says "about 4,000 bytes" without "text".
- `RESTARTED` says the state file "could not be read" also for a file of another version.
- The `check` text for a reserved key says the box cannot be opened by its key, but `<box>/changes` reaches it (shared by every reserved key).
- Horizon `## Known limits`, second bullet, reads as self-contradictory and does not name `revisit_by`.
- The cost of `SessionRegistry::load` in `store` on the hook's first call is not measured (3,000 ms budget, worst measured run 2,424 ms).
- Doc comments of `reserved_key` (`check.rs`) and `wants_json` (`mod.rs`) list the old reserved keys; the one-word line in `is_root_command`.
- Plan wording "every collection it read" (Global Constraints) and the plan line that cites the old test name.

## Tests

- No test for the store-failure note `the baseline could not be updated`.
- The help assertion "help moves nothing" can never fail; compare the file bytes before and after.
- The arm `whole > budget && counts <= left` for a collection that is not first has no test.
- The hash-order test fixture holds `meta` twice and pins a parser quirk.
- The sweep tests read the real `~/.claude*/sessions`; a folder or symlink named `x.json` is untested; no whole-file CRLF test.
- Leftover `.tmp` files from `atomic_write` (git-ignored by the folder's `*`).

## Code shape

- `Stored::taken` is a free string, not a typed time (display only).
- `Reading.dates` is a third parallel map keyed like the other two.
- `changes.rs` is about 720 non-test lines: one verb, the diff, state, read and render split is clean at function level.

## What would show it wrong

If a session reports a missed or repeated change, start with the first, fifth and sixth lines of Behaviour gaps.

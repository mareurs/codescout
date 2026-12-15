---
kind: entry
status: adopted
title: 'codescout box changes: a session sees which entries of the boxes changed since it last looked, entries only'
closed: 2026-12-15
created: 2026-12-15
entry_kind: idea
log:
- '2026-12-15 open created codescout:51591e0b-6238-49fd-9e2d-25dbbe0271a7'
- '2026-12-15 open -> adopted codescout:51591e0b-6238-49fd-9e2d-25dbbe0271a7'
source: operator, 2026-12-15, brainstorm in session 562585078641
status_since: 2026-12-15
when: next
---

**Valid:** dated 2026-12-15

## Idea

Each session keeps a baseline of what it last saw in every box. `codescout box changes` compares the baseline with the boxes now and prints the entries that are new, closed, changed in status or edited, one line each (key, kind, status, title). It prints no entry body. The session then opens what it cares about. The aim: a session learns what parallel sessions filed, closed or edited without rereading the root view.

## What exists today

Checked 2026-12-15 at `experiments` `487a7a417`:

- An entry is a file in git with `created`, `status_since` and a `log` of status changes (frontmatter of any horizon entry). The box side of a diff needs no new store.
- `codescout box timeline [--since YYYY-MM-DD]` lists decision history by date, over every box. It is global, not per session.
- `codescout box frictions recent` is per session, but covers failed calls only.
- The root view prints `N hot` per collection: counts, not changes. It is capped at 4,000 bytes. A collection view prints the hot entries only (`hot_cap`; `horizon` shows 12 of 36).
- Per-session files outside git exist: `.codescout/box/state/batched/<session>.jsonl` (`src/cli/boxes/batch.rs`), `.codescout/constitution-seen/<session>.json`, and the scratch box of a session (`src/cli/boxes/scratch.rs`).
- A grep of the live entries for the idea found no entry that holds it.

## What is missing

A per-session baseline of the entries seen, and a verb that diffs it.

## Decided (operator, 2026-12-15)

- Pull only: the session sees changes when it calls `codescout box changes`. No push at each prompt.
- Only `changes` moves the baseline. Reading a box view does not, because the view shows hot entries only and a closed or non-hot change would be lost for good.
- The first `codescout box` call of a session writes the baseline silently when none exists.
- After a context compaction the session can ask `changes --since <date>`, which reuses what `timeline` already does.
- An edited body is a change. The baseline holds a content hash per entry, so an edit shows as `~ edited`.
- Baseline shape: `.codescout/box/seen/<session>.json`, a map from collection to a map from entry key to `<status>:<hash of the entry file>`. The diff compares the two maps: a key only now is new, a key only in the baseline is gone, a changed status is closed or reopened, and a changed hash with the same status is edited.
- The baseline folder is outside the box-key namespace (`.codescout/box/seen/`, not `state/seen/`) because `missing_boxes` lists any folder under `state/` that no box holds.
- A scratch call takes no baseline: the baseline is taken by the first non-scratch box call of a session.
- A collection that does not load keeps its old baseline and is named in the scope line.
- An unreadable entry is neither gone nor changed: it keeps its old row, and the scope line counts it.

## Approaches

Chosen by the operator on 2026-12-15: A.

- **A. A snapshot per entry (chosen).** The session file holds `<key> -> <status>:<hash>` for every entry. It sees writes that are not committed and tells new, closed and edited apart. It grows with the entries: 1,140 live entries on 2026-12-15, about 90 KB per session by estimate, to measure at build time. Files of dead sessions need cleanup.
- **B. One commit hash per box.** The state is a few bytes and `changes` runs `git diff --name-status` on `docs/boxes`. It does not see uncommitted or `commit: batched` writes, a linked worktree has its own branch, and it must read the frontmatter of two versions to tell edited from closed.
- **C. A hash per box, and a snapshot only for a box whose hash changed.** As exact as A, with a fast "nothing new" path. It has two mechanisms where A has one (IRON LAW 1).

## Calls made by the author (not yet confirmed by the operator)

- A session's own writes show in its next `changes`; no exception.
- `changes` reads the working tree, not `HEAD`.
- A linked worktree has its own baseline.
- The session-start hook prints nothing in the first version.
## Settled

- A session's own writes show in its next `changes`: yes.
- `changes` reads the working tree, not `HEAD`: yes.
- A linked worktree has its own baseline.
- The session-start hook prints nothing in the first version: yes.

## Open

- A subagent shares its parent's session id, so a subagent's `changes` moves the parent's baseline.
- Measured 2026-12-15 on this checkout (48 collections, 2364 entries, one state file of 271,204 bytes, a release build of the worktree, load average 24 to 32 on 64 cores): the first box call of a session takes a median of 1753 ms (range 1707 to 2424) and the second call of the same session 1348 ms (1317 to 1371), so the baseline costs about 405 ms once per session; a call with no session id takes 1328 ms (1299 to 1656). The first call fits the 3000 ms budget of the hooks of the companion plugin. A debug build takes 8706 ms against 6008 ms (about 2.7 s), which is no measure of the shipped binary.

## Costs

- IRON LAW 1, simplicity: one new verb and one new state file.
- IRON LAW 4, token economy: the answer is entries only, at one line each, and prints nothing when nothing changed. The baseline grows with the number of entries (one key and one hash each), which is a cost to measure.

## What would show it wrong

No measurement yet of how often two sessions change the boxes between one session's reads. If a session seldom runs a second box call, the verb goes unused.

## Closed

**Promoted to:** docs/superpowers/plans/2026-12-15-box-changes.md

Built as `codescout box changes` (src/cli/boxes/changes.rs); the gate was green on 2026-12-15.

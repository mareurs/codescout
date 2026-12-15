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
- Baseline shape: `.codescout/box/seen/<session>.json`, `{version, taken, collections}`: a map from collection to a map from entry key to the status and a hash of the entry. The diff compares the two maps: a key only now is new, a key only in the baseline is gone, a changed status is closed or reopened, and a changed hash with the same status is edited.
- The baseline folder is outside the box-key namespace (`.codescout/box/seen/`, not `state/seen/`) because `missing_boxes` lists any folder under `state/` that no box holds.
- A scratch call takes no baseline: the baseline is taken by the first non-scratch box call of a session.
- A collection that does not load keeps its old baseline and is named in the scope line.
- An unreadable entry is neither gone nor changed: it keeps its old row, and the scope line counts it.
- An entry is edited when its title, its body (a CRLF counts as an LF) or its frontmatter changes. The hash covers the parsed frontmatter, canonicalised (keys sorted, so layout, quoting and key order do not matter), without `status`, `status_since`, `closed` and `log`, which a move writes. A severity, a tag, a `when` or any other field that changes shows as `~ edited`.
- The state file carries `version: 1`, and a file of another version is no baseline: a later change of the hash restarts each baseline once, instead of showing every entry as edited.
- The answer holds about 4,000 bytes of text, the size of the root view. Collections print whole in address order while they fit. A collection prints its counts (`+a ~b >c -d`) and the command that lists it (`codescout box <address> list`) only when it can never print whole, or when it is the first of the answer. Any other collection that does not fit waits and keeps its old baseline. The rest are one last line: `N more collections changed (M entries): run changes again`. Only the collections that printed take the new baseline, so the rest show on the next call. `--since` takes the same cap, stores nothing and ends that line with `narrow the date`. `--json` selects the same collections and adds `more`.
- A baseline file is swept at each write by the one liveness rule the box code already has (`liveness_from`): the file of a dead session once it is an hour old, the file of a session the registry does not know once it is 14 days old, never the file of a live session.

## Approaches

Chosen by the operator on 2026-12-15: A.

- **A. A snapshot per entry (chosen).** The session file holds `<key> -> <status>:<hash>` for every entry. It sees writes that are not committed and tells new, closed and edited apart. It grows with the entries: measured on 2026-12-15, one file of 271,204 bytes for 2,364 entries in 48 collections (about 115 bytes an entry; the first estimate was 90 KB for 1,140 entries). The files of dead sessions are swept (see Decided).
- **B. One commit hash per box.** The state is a few bytes and `changes` runs `git diff --name-status` on `docs/boxes`. It does not see uncommitted or `commit: batched` writes, a linked worktree has its own branch, and it must read the frontmatter of two versions to tell edited from closed.
- **C. A hash per box, and a snapshot only for a box whose hash changed.** As exact as A, with a fast "nothing new" path. It has two mechanisms where A has one (IRON LAW 1).

## Settled

Accepted with the design and the plan on 2026-12-15.

- A session's own writes show in its next `changes`.
- `changes` reads the working tree, not `HEAD`.
- A linked worktree has its own baseline.
- The session-start hook prints nothing in the first version.

## Known limits

- A subagent shares its parent's session id, so a subagent's `changes` moves the parent's baseline.
- A frontmatter key that a move also rewrites, other than the five the hash leaves out, would show as an edit on a plain move; a move wins over an edit, so it prints as a move.

## Costs

- IRON LAW 1, simplicity: one new verb and one new state file.
- IRON LAW 4, token economy: the answer is entries only, at one line each, capped at about 4,000 bytes, and prints nothing when nothing changed. Without the cap, 205 entry files changed in one day on `experiments`, 1,074 in 3 days and 1,862 in 7 days: about 35 KB after a day, and hundreds of KB after a mass migration or a `box mv` that repoints citations. The cost of the cap: after a mass change the session calls `changes` again, once per page, to see everything.
- Disk: one state file of about 271 KB per session on a checkout of 2,364 entries, in each checkout that has the folder (a linked worktree has its own). A dead session's file goes an hour after its last write, at the next write of any session, so the population is the live sessions plus the files of sessions the registry does not know from the last 14 days. A sweep by age alone would have kept about 438 sessions of 14 days, about 120 MB per checkout.
- First-call cost: Measured 2026-12-15 on this checkout (48 collections, 2364 entries, one state file of 271,204 bytes, a release build of the worktree, load average 24 to 32 on 64 cores): the first box call of a session takes a median of 1753 ms (range 1707 to 2424) and the second call of the same session 1348 ms (1317 to 1371), so the baseline costs about 405 ms once per session; a call with no session id takes 1328 ms (1299 to 1656). The first call fits the 3000 ms budget of the hooks of the companion plugin. A debug build takes 8706 ms against 6008 ms (about 2.7 s), which is no measure of the shipped binary.
- The hash covers the frontmatter, so a field edit is seen. The `version` of the file means the next change of the hash restarts each baseline once.

## What would show it wrong

No measurement yet of how often two sessions change the boxes between one session's reads. If a session seldom runs a second box call, the verb goes unused.

## Closed

**Promoted to:** docs/superpowers/plans/2026-12-15-box-changes.md

Built as `codescout box changes` (src/cli/boxes/changes.rs); the gate was green on 2026-12-15.

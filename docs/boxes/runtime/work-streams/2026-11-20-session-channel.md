---
kind: entry
status: done
title: Session channel
closed: 2026-12-17
created: 2026-11-20
entry_kind: stream
log:
- '2026-11-20 open created codescout:192a36bd-1582-434b-88c5-98465a03a015'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

Written by the lifecycle-line fork 4bbde027. Nothing here was pushed by that session.

## What it is
`session-bridge` in claude-plugins is a channel between live Claude Code sessions (and, since `89be8ab`,
Codex threads): `ask_session` (read-only fork, across profiles, target's profile pays),
`post_notice` (SQLite store, Haiku quote filter, delivery by hooks), a commit backup scan.
Design: `claude-plugins/docs/superpowers/specs/2026-11-15-session-channel-design.md` (`31dd571`).
Plan: `.../plans/2026-11-15-session-channel.md` (`74ce9ab`). Spikes: memories
`research/session-ask-fork-spike-20261115`, `research/session-notice-relevance-spike-20261115`.

## Landed (claude-plugins `main`)
Tasks 1-10 done with Opus reviews, a whole-branch review and a 12-item fix wave, then released.
Version at the time of writing: 0.2.9. Later work by other sessions: git hooks and the push guard
(`43a97ba`, merged `a745205`), the `coordinating-sessions` skill, `send_message`, `list_sessions` repo-first,
ask cost fixes (`000f67e`, `1870371`), auth isolation (`1ed1dff`).
Live check 2026-11-16 is in `session-bridge/README.md` (two profiles, `PostToolUse` delivery verified).
The codescout watch list exists: `.claude/notice-watch.txt` (`5733e41a7`).
The binary is `~/.cargo/bin/session-bridge`; a running MCP server keeps its old binary until `/mcp`.

## Interim measurements, 2026-11-16 .. 2026-11-19 (state root `~/.local/state/session-bridge/`)
- verdicts.jsonl: 118 verdicts, 37 relevant (31 %), 6 unfiltered (5 %, all reason `filter failed`).
- notices.db: 26 rows, seq 5..30 (17 manual, 9 commit-origin). events.jsonl: 58 `delivered`, 5 `dedup`.
- asks.jsonl: 25 asks, 22 ok, 3 failed (cost 0). TWO lines carry about 560 USD each (2026-11-16 and
  2026-11-17 10:14): the restored-session-cost bug fixed in `000f67e`/`1870371`. Exclude them from any sum.
  The other 23 lines sum to about 1.47 USD.
- The README still lists as unverified: the 120 s look interval, the commit backup scan against a real
  `Session-Id` trailer, the size of a nudge in a real transcript. 9 commit-origin notices exist, so the scan
  has run on real sessions; I did not check each against its trailer.

## Findings not yet acted on
- Gap line "notices 1..4 were deleted before this session read them": the four `deletion` rows have
  `at_ms` 12:04:22, 12:07:31, 12:11:51, 12:15:07 on 2026-11-16. `prune_in` writes the CUTOFF into
  `deletion.at_ms`, not the prune time. The cutoffs match the delivery times of seq 3 (verdict 12:11:55)
  and seq 4 (12:15:01), both Codex endpoints running a "diagnostic notice pipeline" exercise. Reading:
  diagnostic notices pruned right after delivery by a call with cutoff = now, not retention (14 days).
  No script found that did it; `Store::prune` has no caller in `src/`. Effect: every endpoint whose cursor
  is below 5 gets the gap line once.
- `deletion.at_ms` holds the cutoff, which is easy to misread as the deletion time.
- Parked minors still open: dedup lines inflated when a scan is retried after a store error (this one
  feeds the `dedup` count in the week check: a retried own sha and a rebased sha both look like a dedupe;
  telling them apart needs the stored sha); CI runs the `hook_cli` state-root test vacuously; cosmetic naming.
  README minors 2, 3, 5 look covered by `3abe30a`, `b190d06`, `c64e11e` (read by subject, not by text).

## Next
- Week check from design section 9 around 2026-11-23: read the three logs; drop the two poisoned ask lines.
- Old threads that wait for the operator's word: delete branch `feat/hot-view-plan-20261115`; remove the
  integration branch and worktree; next merge of integration into `experiments` needs the gate and the
  E4-E8 guard.

Related: `research/session-ask-fork-spike-20261115`, `research/session-notice-relevance-spike-20261115`,
`research/session-bridge-git-hooks-generalization-20261117` (memory topics), [[lifecycle-session-state]].

## Now

Verified 2026-12-09. The companion repository records the `session-bridge` 0.8.1 bump in `claude-plugins:d5dc4ad3`. On 2026-12-08 UTC, a live Codex-to-Claude `ask_session` returned the Box v2 coordination answer. The current routing instructions are in the `coordinating-sessions` skill.

The figures in the interim measurements section describe November. If the pruning gap recurs, check the current store and delivery logs.

## Closed

Swept 2026-12-17. The finding that Store::prune has no caller is out of date: claude-plugins session-bridge store.rs calls prune_in at lines 238, 251 and 396. Routing instructions live in the coordinating-sessions skill. The branch feat/hot-view-plan-20261115 no longer exists.

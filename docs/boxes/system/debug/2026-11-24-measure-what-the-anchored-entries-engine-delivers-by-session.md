---
kind: entry
status: current
title: Measure what the anchored-entries engine delivers, by (session, agent) pair, from usage.db
blind_spot: 'The replay sees codescout calls only: an edit or a read by a native tool is not a row, and a native read of an entry file is not a use, so (d) is a floor. The window must hold at least 7 days, or the script says no ruling. The anchors of an entry are those of its file today, so an entry that was edited or closed during the window shifts (a). A pair that began before day 0 is counted from its first call in the window. The number says an entry was shown before the edit, not that it changed the edit. Without the companion''s principal stamp (another harness, or Claude Code without the companion) every row has a NULL agent_id, so a parent and its subagents fall into ONE pair: a delivery to the parent counts as a delivery to the subagent, and (a), (c) and (d) read high, not low. Checked: Codex sends a shared root sessionId and no principal stamp, and the ledger ignores that native root (adopt_request_conversation, src/server.rs), so the pairs of a Codex session do not separate.'
created: 2026-11-24
entry_kind: recipe
log:
- '2026-11-24 current created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-24 edited:needs codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-24 edited:run codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-24 edited:verified_at codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
needs: 'usage.db of the checkout (read only), the entry files under docs/boxes/<box>/<collection>/, and git for the binary check; python3 stdlib only; under a second warm. Only the rows of a clean binary (codescout_dirty 0 or null) whose history holds 5d471e3cb, or a commit with its patch-id 7cf5d66149d0, count. Day 0 of the window is the restart of the first such binary (after ./scripts/rb.sh and /mcp). Until that binary delivers, it prints ''no anchored-entries deliveries from a clean binary with the engine (5d471e3cb) yet; left out: N rows with a delivery (<reason> <count>, ...)'' with exit 0; on an empty usage.db it prints ''no tool calls in <path>''.'
question: Over a live window, does the anchored-entries engine deliver an entry before the edit it is about (at least 80% of the (pair, entry) combinations at an edit), at 2 KB or less per pair on average, and how many pairs does it reach and how many read what it showed?
run: python3 -I s2_live_measure.py <repo root> [--since 'YYYY-MM-DD[ HH:MM]'] [--sha SHA ...], from docs/research/data/2026-11-24-s2-delivery-replay/; pass --since the restart time (UTC) of the first clean binary with the engine; without it the window starts at the first counted delivery, at or after that restart; --sha accepts a binary the history check refuses; the second line of the output says how many rows and pairs were left out, and why
source: docs/research/data/2026-11-24-s2-delivery-replay/s2_replay_boxes.py (the replay of memory-architecture-session-log F-13, whose parsing and pair rules it keeps)
status_since: 2026-11-24
verified_at: '2026-11-24, on a synthetic usage.db (clean, null-dirty, dirty, pre-engine, unknown-sha and no-sha rows and a rebased binary found only by patch-id: 3 pairs counted, 3 rows left out, (a) 2 of 3 = 66.7%; an empty table and a missing table each print their line, exit 0) and on this checkout (its one delivery comes from the dirty build bebc5b3ab: prints the none line, exit 0); not run on live deliveries'
---

Reads `tool_calls.deliveries_json` for the engine `anchored-entries`. A record has `engine`, `ledger_keys` (one `anchored:<box>/<collection>/<key>` per entry shown), `blocks` (`[{"sha256": ..., "bytes": N}]`), `hint` and, when set, `rearm`. The block bytes are read from the record.

It counts only the rows of a clean binary that has the engine (`codescout_dirty` 0 or null; `codescout_sha` descends from 5d471e3cb, or its history holds a commit with patch-id 7cf5d66149d0), and prints how many rows and pairs it left out and why (`dirty build`, `history without the engine`, `sha not in this clone`, `no sha`). Day 0 is the restart of the first such binary.

It prints four numbers per window, by (cc_session_id, agent_id) pair:
- (a) of the (pair, entry) combinations at a successful `edit_code`, `edit_file` or `create_file` on a path the entry anchors, the share whose entry was delivered on an earlier call of the pair (rule: at least 80%).
- (b) bytes per pair of the delivered blocks: average over all pairs of the window, average over the reached pairs, p99 (rule: average at most 2 KB).
- (c) reach: pairs with at least one delivery, of all pairs of the window.
- (d) use: pairs that run `codescout box <box> show <key>` or read the `memory` topic `<key>` after the delivery of that key.

```bash
cd docs/research/data/2026-11-24-s2-delivery-replay
python3 -I s2_live_measure.py ../../../.. --since '2026-12-01 09:30'
```

Replay to compare with (F-13, before the engine ran): reach 33.6% of pairs against 8.7% for `laws` only; 87% of (pair, entry) combinations at an edit delivered before the first edit; 234 B per pair on average, p99 2,758 B.

**Blind spot: a gone worktree (2026-12-09).** The script keeps a row only when its `project_root` is the checkout or a linked worktree that exists at the time of the run. A repository that removes worktrees (report-poc does) loses their rows from every later read: on 2026-12-09, 42% of the rows with `deliveries_json` in the Gate 2 window came from gone roots. Since the script saves a snapshot of every live root in `<root>/.codescout/s2-roots/`, a gone root is judged from the snapshot of its last run (`snapshot used:` line), and one that never had a snapshot is counted as `unjudged` and left out. A gone worktree of this repository that sat outside its path (`../<repo>-wt/x`, `~/.codex/worktrees/*/<repo>`) falls in `other`, not `unjudged`: on codescout itself the rows of `../codescout-wt/e8-*` are in `other`. The snapshot folder holds its own `.gitignore` of `*`. The line `roots (counted binaries): ...` gives rows, pairs and delivery records for `live`, `snapshot`, `unjudged` and `other`; read it before you quote (a), (c) or (d). Write each reading as a dated paragraph in the record of its gate, with that line copied. Design: `docs/superpowers/specs/2026-12-09-s2-measure-keeps-the-rows-of-gone-worktrees-design.md`.

The ruling on S2 of `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` waits for 7 days live.

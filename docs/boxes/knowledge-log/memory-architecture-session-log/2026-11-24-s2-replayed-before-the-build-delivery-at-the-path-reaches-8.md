---
kind: entry
status: open
title: 'S2 replayed before the build: delivery at the path reaches 8.7% of (session, agent) pairs, the pass rule cannot fail, and reach is the open question'
created: 2026-11-24
entry_kind: friction
status_since: 2026-11-24
---

## F-13 — S2 replayed before the build: delivery at the path reaches 8.7% of (session, agent) pairs, the pass rule cannot fail, and reach is the open question

**Observed:** A replay of the S2 rule over `.codescout/usage.db` (216,692 rows with a session, 2026-10-26 to 2026-11-24; 1,168 (session, agent) pairs, 952 of them subagents). The rule: a codescout call whose `path` or `file_path` argument names a file that a `laws` entry anchors gets one line (`- [[key]] title`) per entry, once per pair, plus one header line per file. The `laws` box as it is today: 19 entries, all `in-force`; 9 have anchors, on 15 files; 10 have none.

| Measure | Today's anchors | Anchored also at the files the entry names |
|---|---|---|
| Pairs that receive at least one line | 102 of 1,168 (8.7%) | 160 (13.7%) |
| Bytes per pair, average (max) | 27 (918) | 44 (1,131) |
| Pairs that edit any file / a `laws`-anchored file | 515 / 34 | 515 / 54 |
| (pair, anchoring entry) at an edit | 46 | 75 |
| delivered before the first edit / only in the edit's answer | 38 / 8 | 66 / 9 |

The what-if column adds 13 anchors to 5 entries, each a file that the entry's body already names (`s2_named_files.json`).

**What follows for S2:**
- The ADR pass rule ("delivered or read" rises from 9.4% to at least 50% of the combinations) cannot fail. An edit call carries its own path, so every (pair, anchoring entry) combination at an edit is delivered by construction: 46 of 46. The informative part is the order: 38 of 46 (83%) arrive at a read before the edit, and 8 arrive in the edit's answer, after the change.
- The byte rule holds by a wide margin: 27 B per pair on average against the 2 KB limit.
- Reach is small. Only 34 of the 515 pairs that edit a file edit one that a `laws` entry anchors; the baseline of [[knowledge-log-memory-architecture-session-log:F-3]] had 164 such pairs on the topic anchors. Five anchor files are archived issues with 0 calls in the window.
- The 8 paths of the S1 reach gap carry 1,351 calls (`src/lsp/client.rs` 373, `src/util/path_security.rs` 352, `CLAUDE.md` 233, `Cargo.toml` 161, `src/memory/anchors.rs` 72, `src/librarian/catalog/audit/mod.rs` 56, `.codescout/system-prompt.md` 52, `src/tools/mod.rs` 52). No `laws` entry anchors any of them, and no entry body names any of them.

**Code facts for the build (read 2026-11-24):**
- The place: a post-phase engine like `emit_operator_rules` (`src/engines/emitters.rs`), which appends `trailing_block`s and records each delivery in the `GuideLedger`. `call_tool_inner` only wraps the dispatch; the fan-out runs in `Tool::call_content` (`src/tools/core/types.rs`), which already reads `input.get("path")` before `self.call` consumes the input (`write_path`).
- A subagent has its own ledger: `adopt_request_conversation` (`src/server.rs`) keys it by the stamped principal `<session_id>/<agent_id>`, so a line delivered to the parent is still delivered to its subagent. Without the companion stamp, parent and subagent share one ledger.
- The lookup: `open_box` (`src/memory/intent/boxes.rs`) reads a box from its folder through `load_collection_lenient` and `lifecycle::listing::rows`; each row has `meta.anchors` and `live`. The engines are sync and run under the ledger lock, so the lookup must run before the lock.

**Blind spots:** the replay sees codescout calls only. A native `Read` or `Edit`, and a `run_command` that reads a file, carry no path that the server sees. A pair is counted from its first call, with no minimum of calls. The `laws` entries are one day old, so no pair in the window could read them by name: the replay measures delivery, not use.

**Re-run:** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_replay.py <repo root> [s2_named_files.json]`.

**Every box, not only `laws` (operator, 2026-11-24: "we now have boxes").** The same rule over the live anchored entries of all 12 boxes (`s2_replay_boxes.py`): 33 entries on 65 files, 20 of them in `adr`, 9 in `laws`, 2 in `horizon`, 1 each in `context-migration` and `residuals`. `bugs`, `frictions`, `debug`, `runtime`, `albert-feedback`, `recon` and `work-streams` anchor nothing.

| Measure | `laws` only | Every box |
|---|---|---|
| Pairs that receive at least one line | 102 (8.7%) | 392 (33.6%) |
| Pairs that edit an anchored file, of 515 that edit | 34 | 109 (21.2%) |
| (pair, entry) at an edit; delivered before the edit | 46; 38 (83%) | 289; 252 (87%) |
| Bytes per pair: average, p95, p99, max | 27, -, -, 918 | 234, 1220, 2758, 4849 |
| Most entries to one pair | 4 | 20 |

The anchors match by file: an anchor `src/server.rs#symbol` delivers on any call with path `src/server.rs`. The 2 KB average holds, but about 1% of pairs pass 2.7 KB. The 8 paths of the S1 reach gap still reach nothing: no entry of any box anchors them.

**Re-run (every box):** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_replay_boxes.py <repo root>`.

**Valid:** dated 2026-11-24

**Index row:** | F-13 | 2026-11-24 | high | measurement | open | **S2 replayed before the build: delivery at the path reaches 8.7% of (session, agent) pairs, the pass rule cannot fail, and reach is the open question** |

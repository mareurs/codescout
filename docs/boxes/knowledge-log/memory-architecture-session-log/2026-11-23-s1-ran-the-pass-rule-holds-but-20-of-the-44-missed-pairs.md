---
kind: entry
status: open
title: 'S1 ran: the pass rule holds, but 20 of the 44 missed pairs reach no entry, and the plan was wrong in four places'
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-10 — S1 ran: the pass rule holds, but 20 of the 44 missed pairs reach no entry, and the plan was wrong in four places

**Valid:** dated 2026-11-23

**Observed:** B5 of the S1 plan on `experiments` at 7d1181fd1, with the dev binary built from that tree.

**The measurement.** `laws_anchor_fanout.py` (recipe in the `debug` box, `2026-11-23-count-the-laws-entries-that-an-edit-of-an-anchored-file`) reproduces the baseline of [[knowledge-log-memory-architecture-session-log:F-3]]: 56 (session, agent) pairs edited a file anchored by `gotchas`, 44 did not read the topic. Over those 44 pairs, 15 distinct paths were edited. No path maps to more than 1 of the 19 `laws` entries (pass: at most 3). A missed pair reaches at most 4 entries and 8193 B, against 40957 B for the whole topic. But 8 of the 15 paths map to no entry (`CLAUDE.md`, `Cargo.toml`, `.codescout/system-prompt.md`, `src/lsp/client.rs`, `src/memory/anchors.rs`, `src/tools/mod.rs`, `src/util/path_security.rs`, `src/librarian/catalog/audit/mod.rs`), so 20 of the 44 missed pairs reach no entry and 24 reach at least one. The rule as written caps the fan-out and says nothing about reach, so it passes while half the pairs get nothing. Blind spots are in the recipe (usage.db sees only MCP calls; the paths are the 26 of the old sidecar).

**Where the plan was wrong:**

1. Two of the 19 sections were over the cap of 8192 B (`MCP Binary Symlink`, 10753 B; the `cargo test` section, 11643 B), and neither has `##` headings that the split can cut at. The plan said to keep every section as it is. The operator chose to keep the cap and compress all 19 sections, dropping the narrative and keeping every path, command, number and date. Result: 20132 B in total, 3482 B at most. A mechanical check found 63 of 312 backticked tokens of the old text absent from the new text, almost all of them narrative examples; the full text stays in `HEAD` and in the `.history` of the topic.
2. The operator also asked to verify the facts. A subagent found 9 stale facts; I re-checked the files, lines and names of all 9 in the repository and they hold (for example `kotlin-lsp` is the server name in `src/lsp/servers/mod.rs`, `./scripts/rb.sh` and the alias `rb` exist, `scripts/stale-servers.sh` exists, the `exe_is_deleted` self-check is built for indexing, `create.rs` now propagates `entry_collection` at line 568, the settings of all four profiles deny native Bash). I did not run the scripts, so what `stale-servers.sh` prints is the subagent's reading. One stale clause survived the compression (`T-1` to `T-21` cited from a tracker that no longer cites them); I removed it by hand.
3. The plan's create call for the box (`collection` and `rel_path` together) is refused twice. The shape that works is `kind: collection` with `rel_path` and no `collection` key. Filed as a friction.
4. The `codescout` on the PATH is the release binary built before B2, so `codescout box laws add --anchor` on a `gotcha` was refused with the old text. The 19 entries were filed with a binary built from this tree. Until the next `./scripts/rb.sh` and `/mcp`, the live box CLI cannot anchor a `gotcha`. B7 says so in its handover.

Each `add` of a `commit: new-entries` box committed its own file, so the box has 20 commits of its own on `experiments`.

**Resolution:** The result is recorded in the ADR under `## Amendments`. The ADR stays `proposed`; S2 decides.

**Index row:** | F-10 | 2026-11-23 | high | measurement | open | **S1 ran: the pass rule holds, but 20 of the 44 missed pairs reach no entry, and the plan was wrong in four places** |

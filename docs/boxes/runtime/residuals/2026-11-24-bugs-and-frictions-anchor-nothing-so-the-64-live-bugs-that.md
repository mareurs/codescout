---
kind: entry
status: done
title: Bugs and frictions anchor nothing, so the 64 live bugs that name a file are never delivered at an edit of that file
closed: 2026-11-24
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-24 open -> done codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-24
---

**What is open.** The `bugs` box has no `anchored_kinds` key in its readme, so a bug entry carries no anchors, and the anchored-entries engine delivers none of them. The replay of 2026-11-24 found 33 live anchored entries on 65 files: 20 in `adr`, 9 in `laws`, 2 in `horizon` and 1 each in `context-migration` and `residuals`. `bugs` (64 live), `frictions` (68 live), `debug`, `runtime`, `albert-feedback`, `recon` and `work-streams` anchor nothing. Open bugs name `src/lsp/client.rs` and `src/util/path_security.rs` in their bodies, two of the 8 paths of the S1 reach gap that no entry anchors.

**Where it came from.** F-13 of `memory-architecture-session-log` (the all-box replay) and the S2 plan, which names this as out of scope: "Anchors on `bugs`, `frictions` and other boxes that anchor nothing today (`anchored_kinds`): a separate decision."

**What would close it.** A decision on three points, measured before it is made: (1) which kinds get `anchored_kinds` (a bug is the best candidate: it names the file it is about); (2) how an existing bug gets its anchors (the bug's own `fix anchor` and the files its body names are two sources); (3) the cost: every anchored bug adds to the block, so the 3-line cap and the 2 KB average of the S2 pass rule must still hold. Run the replay `s2_replay_boxes.py` with the bug anchors added as a what-if first, as F-13 did for `laws`.

**Measured 2026-11-24** (`s2_replay_bugs.py`, the delivery rule as built: 3 lines per call, each entry once per pair; 1,179 pairs; the real block format, so the baseline is 316 B per pair, not the 234 B of F-13). Bugs got anchors from the files they name, in two sources:

| Measure | Baseline | Whole body | Title and `## Summary` only |
|---|---|---|---|
| Bug entries anchored (of 73 live) | 0 | 68 | 12 |
| Entries / files | 33 / 65 | 101 / 263 | 45 / 75 |
| Pairs reached | 33.7% | 55.2% | 35.9% |
| Delivered before the first edit | 87% | 85% | 85% |
| Bytes per pair: average, p99, max | 316, 3,926, 7,253 | 1,273, 13,313, 22,074 | 368, 4,564, 7,978 |
| Most entries on one file | 5 | 18 (`scripts/with-slot.sh`) | 5 |
| Gap paths that get an entry | 0 of 8 | 4 of 8 | 0 of 8 |

The 2 KB average holds in both columns. The whole body is the only source that reaches the gap (`src/lsp/client.rs` 4 entries, `src/util/path_security.rs` 3, `.codescout/system-prompt.md` 1, `src/librarian/catalog/audit/mod.rs` 1), but it costs 4 times the bytes, and a file that a body names as a tool (`with-slot.sh`, `gate.sh`) is not the file the bug is about. Not measured: how often a named file is the bug subject. The Summary names a file in only 12 bugs. Decide first whether the title and Summary suffice, or whether the entry needs a `fix anchor` field, then replay again.

## Closed

Decided 2026-11-24: bugs opt in (`anchored_kinds: [bug]`, commit `24059e890`), and a new bug carries `--anchor <path>` for the file it is about; the author names the file, which is an entry anchor and not the fix provenance that "fix anchor" means elsewhere in the repository. The 73 live bugs get no backfill: no verb anchors an entry that exists, and the reach grows as new bugs are filed. Frictions stay unanchored: a friction is about a tool, not a file. An anchor on a bug is inert for the suspect mark, because only `decision` entries are judged; the laws readme said otherwise and was corrected in `a7cd47257`. The measure is in the table above and in `s2_replay_bugs.py` (`ee913c41a`).

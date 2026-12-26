---
anchors:
- src/engines/emitters.rs#emit_anchored_entries sha256:db3ee12379b95ed033ce915673aa4eaa92e5834759e6ee92980c78195ed0f2af
- src/engines/emitters.rs#emit_stale_anchors sha256:f0d5fd7590f28858854266ca6cd7d1625fdaa4982f462acd7adefb19bfb7f2d3
- src/engines/emitters.rs#emit_anchor_teach sha256:70635d55b1aff0fa1ef9844ad9018e74884b5960b01d140147d9d0e45719da5b
- src/librarian/lifecycle/anchored.rs#anchored_at sha256:7554a67098b4e9125dab7260618fd58cecca2f112668dd73bb39b2d86f443abd
- src/tools/guide_ledger.rs#GuideLedger/load sha256:c90c30d11afb9714c872fc20fda408e95f917ed5a20d6d9b969f0c35dea29dff
- src/usage/door.rs#record_call sha256:1d27ed40e41038392952f23e106bca485716083a1279121069fd712e8070d3d4
- src/tools/core/types.rs#Tool/call_content sha256:19970f9a658dc18adf284894de694f539bd85c16d4c5a5a53e372678ad45e23d
---

# Native tools deliver the box: one delivery chokepoint, a CLI verb and the mod's post-call path

**Status:** draft, 2026-12-08. Operator decisions recorded as D1–D7.

## Intent

The operator is shrinking codescout's MCP tool surface and the harness around it, slowly, because their weight now costs more than it returns. The native tools `Read`, `Edit` and `Write` will come back into use. Three things must survive the shrink: the box, the decision lifecycle and the external consumer.

Today a box entry anchored at a file reaches the agent only inside the response of a codescout MCP call that names the file. When an agent reads or edits that file with a native tool, nothing arrives. This design moves the delivery to a place that every call can reach: one Rust function, a `codescout box` CLI verb over it, and the companion mod's existing post-call path.

This design is a sibling of `docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md`, which moves rare lifecycle work from MCP tools to the CLI. Its rule holds here too: frequent work stays where the agent already is.

## How it works today

- **Delivery.** `call_content` in `src/tools/core/types.rs` (from line 1872) reads the `path` of each MCP call (a tool may name other files through `Tool::named_files`: `run_command` names up to three project source files that its shell readers read, `docs/superpowers/specs/2026-12-14-shell-source-reads-deliver-anchored-context-design.md`). After a successful call it looks up the live box entries anchored at that file (`anchored_at`, `src/librarian/lifecycle/anchored.rs:64`). It also judges the drift of a spec or plan (`doc_drift`) and whether a written spec or plan lacks anchors (`lacks_anchors`). Both document lookups run only for a path that `anchor::document::in_scope` accepts, a spec or plan, after one string test. As built, `call_content` runs these three lookups through `path_delivery::path_facts` and the engines through `path_delivery::deliver_path_for` (D1); the line numbers in this section are those before that change.
- **Engines.** Three emitters in `src/engines/emitters.rs` turn those lookups into trailing blocks and stamp the guide ledger:
  - `emit_anchored_entries` (lines 224-266): box entries under `anchored:<box>/<collection>/<key>`, then specs and plans that rest on the file under `anchored:<doc path>`;
  - `emit_stale_anchors` (lines 393-412): the drift of the spec or plan the call names, under `stale-anchors:<doc>|<state>`;
  - `emit_anchor_teach` (lines 419-437): a written spec or plan with no anchors, under `anchor-teach:<doc>`.
  Three more engines (`session-opener`, `guide-sections`, `operator-rules`) are triggered by the call, not by a path.
- **Ledger.** `GuideLedger::load(session_id, dir)` (`src/tools/guide_ledger.rs:207`) reads one JSON file per session from the per-user hints directory. The box CLI already writes a sibling ledger `box-<id>` in the same directory (`src/cli/boxes/core.rs:281`).
- **Stamp in usage.db.** Each MCP call writes one `tool_calls` row. Its `deliveries_json` lists records of the form `{"engine": "anchored-entries", "ledger_keys": [...]}`. `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py` reads those records and the `input_json` path of each edit call to compute the S2 gate (ADR `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a`, line 108).
- **A CLI call without the server.** `src/usage/door.rs` (`record_call`, `record_run`) writes the `tool_calls` row of a CLI call that bypasses the MCP server, under a prefixed tool name (`call:<tool>`). It never creates `usage.db`.
- **The mod.** `codescout-companion/hooks/register.ts` intercepts native `Read` (lines 534-579) and runs it as codescout `read_file`; later blocks go into the model's context (line 571). Native `Write` and `Edit` are answered by codescout only in the sandbox folder or for a REPL script (line 661); elsewhere the guard decides. A generic post-call path (`afterTool` → `postTool`, lines 450-465, registered at 911-929) already runs after the call for `Bash` and the codescout MCP tools, but not for `Read`, `Edit` or `Write`. The mod can start a process (`$.process.run`, line 140).

## Goals

1. A native `Read`, `Edit` or `Write` that names a file delivers what the three path engines deliver today, once per ledger, as context after the call.
2. One function owns the delivery. The MCP path and the CLI verb both call it. No second copy of the sequence exists.
3. An entry delivered by an MCP call is not delivered again by a native call of the same principal, and the reverse.
4. The S2 measure keeps seeing deliveries and edits after the switch.
5. Every hooked native call leaves one `usage.db` row, whether it delivered or not, so the tool-use evidence for the shrink stays whole.

## Non-goals

- Removing any MCP tool. The four-tools plan and later steps do that.
- A route for the three call-triggered engines (`session-opener`, `guide-sections`, `operator-rules`). A native call does not carry them. This is a known gap; it matters only if the MCP surface shrinks to zero. Record it, do not solve it here.
- A Codex hook. The verb is harness-neutral, so a Codex hook can call it later.
- A daemon, a socket or a persistent anchored index across processes. The index cached on disk, keyed by the existing `fingerprint`, is the named next step if the Phase 1 p95 is over the threshold; it is not built in Phase 1.
- Any change to the box read contract (`box decisions --json`, `box timeline --json`, `schema_version` 1) that the external consumer depends on.

## Anti-goals (a failure even if it works)

- A native call that fails, waits visibly or changes its own result because the delivery failed. The delivery is advice; it never blocks.
- The same entry delivered twice to one principal because two paths keep two ledgers.
- The S2 measure going blind, or reading high, because native rows lack what the script reads.
- A second delivery sequence that must be changed in step with `call_content`.

## Approaches considered

- **A — keep the redirect.** Every native call runs as a codescout MCP tool, as `Read` does today. Delivery stays inside `call_content`. Rejected: the MCP server and the redirect code stay on the path of every read, so the harness does not get lighter, which is the reason for the shrink.
- **B′ — a CLI verb with its own copy of the lookup, the ledger and the emitters.** Rejected: two delivery paths that must change together. This project has recorded that leak shape several times (a law obeyed by one call site and not its sibling).
- **C — a daemon the mod queries.** Rejected for now: one more process to start, supervise and version, before anyone has measured that a process per call is too slow.
- **B — chosen.** One chokepoint function, two callers (`call_content` and the verb), the mod's existing post-call path calling the verb.

## Decisions

- **D1 — one chokepoint.** A function in the codescout crate takes a project root, a path relative to it, the kind of call (read or write; a write also says whether it was held), and a ledger. It runs the three path lookups and the three path emitters, stamps the ledger, and returns the trailing blocks and the delivery records (the same records `deliveries_json` holds). `call_content` calls it in place of its inlined lookups for these three engines. The verb calls it. Tests of the shared contract move to this function (see D7).
- **D2 — scope: the three path engines.** `anchored-entries`, `stale-anchors` and `anchor-teach`, from the start. The two document lookups cost one string test on a code file, so including them is nearly free, and leaving them out would lose the drift warning on a native `Read` of a spec.
- **D3 — a `codescout box` verb.** Working name `codescout box at <path>`. Input: the path (absolute or relative to the project root), the call kind (`read` or `write`), the native tool name, the session id and the agent id (empty for the main conversation). Output with `--json`: one object holding the blocks to show and nothing else the mod must parse. Exit 0 with no blocks when nothing is due. The verb never fails the caller for a missing box, a path outside the root, a directory, or an unparsable entry: each yields no blocks, as `call_content` treats them today.
- **D4 — the path keys get their own ledger file per principal (operator's choice, option b).** The keys `anchored:`, `stale-anchors:` and `anchor-teach:` move out of the guide ledger into a sibling file per principal in the same hints directory (working name `anchored-<principal>`). The MCP server and the verb both write it with a locked read-modify-write: take an exclusive lock on a stable sidecar file (`<ledger>.lock`), read, add the new stamps, write the ledger through a staged sibling and rename, release. The lock must never be on the ledger file itself: the rename replaces its inode, so the next writer locks a different inode (measured: 1,026 of 1,200 stamps lost with 8 processes; 0 of 1,200 with the sidecar). The verb reads and writes its one file directly, never through `GuideLedger::load`, whose `gc()` reads and parses every `.json` file in the hints directory on each load (4,441 files, 18 MB, about 30 ms on 2026-12-08). The server re-arms it at the causes that re-arm the guide ledger (compaction, `/clear` rekey, idle TTL), as `re_arm_box_ledgers` re-arms `box-<id>`. A failed lock or read degrades to delivering again, never to suppressing. Residual risk: `deliver_path_for` persists the stamp before the verb's blocks reach stdout, and `record_native` (a usage-row insert that can wait up to 250 ms for the database lock, plus a WAL checkpoint) runs in between. The hook treats a verb still running at its 2000 ms timeout as a failure and adds nothing, so on a very loaded machine the entries can be stamped and never shown to the agent until the next compaction. The lock cost is measured before the plan (§ Measures). Why the guide ledger itself cannot be shared: the MCP server's guide ledger cannot be shared as it is: `GuideLedger::persist` (`src/tools/guide_ledger.rs`) writes the server's whole in-memory map, last writer wins, deliberately not read-modify-write; and `adopt_request_conversation` (`src/server.rs`) reads a principal's file only the first time the process serves that principal. So a stamp the verb writes is never read by the server and is erased at the server's next save, and two verb processes for parallel native calls race on one file.
- **D5 — one usage row per hooked call.** The verb writes one `tool_calls` row for every call, delivering or not, through the door's writer or its sibling. Tool name `native:<Tool>` (`native:Read`, `native:Edit`, `native:Write`), a prefix no MCP tool carries; readers that rank MCP tools for removal treat it as the door's `call:` prefix is treated. `input_json` holds the path under the key `path`. `deliveries_json` holds the records from D1. `cc_session_id` and `agent_id` are filled with the same spelling the MCP server records for that principal (today `cc_session_id` holds the principal `<session>/<agent>` for a subagent, `src/server.rs` `recorded_session`), so `s2_live_measure.py`, which groups by `(cc_session_id, agent_id)`, puts a subagent's MCP deliveries and its native edits in one pair. If that spelling is fixed later, both writers change together. Like the door, the verb never creates `usage.db`. *(Builder-check answer; the designer's call.)*
- **D5a — the project root.** The verb resolves the root from the file it is given: the git root at or above the file, with a linked worktree mapped to its main checkout by `worktree_main_root` (`boxes_root_of` does not map worktrees). The main checkout decides which boxes are read and which `usage.db` gets the row; the drift and missing-anchor facts about the touched file are read from the file's own checkout, the copy the call touched. Limit: a spec that exists only in a worktree is not seen as resting on its targets until it merges. A file in no git repository, or in a repository with no `usage.db`, yields no blocks and no row. The mod passes the absolute path; it does not pass a root. *(Builder-check answer; the designer's call: anchors are relative to the repository that holds the box, so the file's own repository is the one whose entries can rest on it, also when a subagent works in a foreign project or a worktree.)*
- **D6 — the mod.** `Read`, `Edit` and `Write` join the regex of the post-call path. After a successful native call, `postTool` (or a branch beside it) starts the verb with `$.process.run`, with a timeout, and adds its blocks to the call's context. A timeout, a non-zero exit or unparsable output adds nothing and leaves the native result unchanged.
- **D8 — a parallel cold build.** The cold build of the anchored index (`anchored.rs` `build`) loads its box collections in parallel, one task per collection, plus the specs and plans. Measured on this repository: cold `build` 272 ms p50 sequential, 52 ms p50 / 57 ms p95 parallel. The same build serves the MCP server's first call, so it gets faster too. An index cached on disk stays out of scope (Non-goals) unless the Phase 1 measure is over the threshold (§ Measures).
- **D7 — two phases, additive first.**
  - *Phase 1 (additive):* D1–D6. The redirect of native `Read` and the guard's refusals stay as they are. A redirected `Read` delivers through `call_content`; the post-call verb then finds the ledger stamped and delivers nothing (Goal 3). A native call that does run (a path the guard exempts, a project with reads unblocked) now delivers.
  - *Phase 2 (removal):* the mod stops redirecting native `Read`, and stops answering native `Write`/`Edit` through codescout; the guard stops refusing native `Read`, `Edit` and `Write` in favour of codescout tools. `s2_live_measure.py` adds `native:Edit` and `native:Write` to its `EDIT` set and reads the native rows. Every prompt surface that tells an agent the box arrives at a codescout call is updated in the same change (`src/prompts/README.md` rule).
  - **This design's first plan covers Phase 1 only.** Phase 2 is a separate plan and release. It may start when (i) the Phase 1 cost measure (§ Measures) is reported and under the threshold, and (ii) no pre-registered S2 window is open on a project the release reaches, because Phase 2 moves edits from MCP rows to `native:` rows. *(Builder-check answer; the designer's call.)*
  - Before Phase 2 deletes or moves any test in `src/tools/core/tests.rs` that pins delivery to `PathTool`, the tests are sorted: a test of the shared contract (once per ledger, a directory delivers nothing, a path outside the root delivers nothing, the shown cap) moves to the chokepoint; only a test of MCP detail goes.

## Constraints

- The gate-2 window on report-poc reaches 7 days at 2026-12-09 07:44 UTC (the scratch entry rounds it to 08:00); its read is judged by the rule fixed in `cd26f6f20`. No release that changes delivery reaches report-poc before that read is recorded, so the exact minute does not matter.
- `s2_live_measure.py` drops rows from a dirty or pre-engine build by `codescout_sha` and `codescout_dirty`. A native row must carry both, as an MCP row does.
- The external consumer reads only the box CLI's JSON contract. Nothing here changes it.
- In Phase 1, `s2_live_measure.py` reads the `deliveries_json` of every row but its `EDIT` set has no `native:Edit` or `native:Write`. Where a native Edit is allowed, a pair's deliveries can be followed by edits S2 does not count, so the measure reads low. The pre-registered rule is unchanged; Phase 2 adds the native names (D7).
- Repository text is English. Agent-facing text states the current situation only.

## Measures

**Spike, 2026-12-08** (release build, this repository, machine load average 10–32 from other builds; parts measured one by one and added, not an end-to-end call, because the verb does not exist yet):

| part | p50 | p95 |
|---|---|---|
| process start (`codescout --version`) | 17 ms | 20 ms |
| cold `anchored_at`, sequential build (41 collections, 1,684 box files and 661 specs and plans stat'ed; 284 files indexed) | 282 ms | 311 ms |
| of which: box load | 227 ms | 236 ms |
| cold `build`, parallel (D8) | 52 ms | 57 ms |
| warm `anchored_at` (fingerprint, about 2,345 stats, plus lookup) | 8.4 ms | 9.0 ms |
| cold `doc_drift` (spec path) | 34.5 ms | 36.6 ms |
| locked RMW, sidecar lock, alone / 8 writers | 0.4 / 6.8 ms | 0.6 / 10.8 ms |
| `usage.db` door insert, fresh connection | 0.7 ms | 1.0 ms |

Estimate per hooked call: sequential build about 300 ms p50 / 335–345 ms p95 on a code file (2× the threshold); with D8 about 80 ms p50 / 95 ms p95 on a code file and 115–130 ms on a spec. The mod's own `$.process.run` overhead was not measured.

**Before Phase 1 ships:** the builder benchmarks the real verb end to end, called the way the mod calls it, with D8 in place. If p95 is over the threshold, the builder stops and brings the number back; the disk cache is a design change, not a builder call.

**Phase 1 end-to-end, 2026-12-08, before the parallel build of the specs and plans** (release build of commit d97b0df6d with D8's parallel box load only, `scripts/bench_native_delivery.sh <binary> 50`: one fresh `codescout box --json at <path> --kind read --tool Read --principal <new>` process per call, a cold anchored index, a new principal and ledger each time, a scratch clone with its own empty `usage.db`; machine load average 9.3–10.7 on 64 cores with one peer `cargo` build running, before and after the run):

| path | runs with blocks | p50 | p95 | max |
|---|---|---|---|---|
| code, `src/tools/core/types.rs` (2 blocks: box entries and documents) | 50 / 50 | 119 ms | 124 ms | 130 ms |
| spec, this document (1 block: its drift) | 50 / 50 | 156 ms | 164 ms | 165 ms |

The spec path is **over the 150 ms threshold** (p95 164 ms, p50 156 ms); the code path is under. A 20-call loop on the same binary agreed (spec 151–162 ms, code 112–121 ms). Two further runs of the script under load average 22–51 gave p95 above 300 ms on both paths and are not measurements of the verb. Where the time goes, from timed variants of the call: process start 15 ms (`--version`); a file with nothing anchored 117–123 ms, so the cold index build plus the usage row cost about 100 ms (the spike's 52 ms covered the box folders only); the code path adds nothing to that; the spec path adds about 37 ms, its cold `doc_drift` (the spike measured 34.5 ms). Under `strace -f -e trace=openat` the build splits about 56 % in the box folders (the parallel part) and 44 % in `build_documents`, which reads the 662 specs and plans one after another after the merge; D8 parallelised the box folders only. These are proportions under strace, not milliseconds. By the rule above the builder stops here: no cache and no change to the build were made, and the number goes back to the operator.

**Phase 1 end-to-end, 2026-12-08, after the parallel build of the specs and plans** (release build of commit 59723bd70, identified by its build time and size because the binary prints no sha; D8 (completed, 59723bd70) parallelised the build of the specs and plans, which is what changed from the row set above. Same script, a scratch clone at a3d947478, 50 runs per path per run, every timed run returned a non-empty `blocks` array. Six runs in two sets of three, run on a shared machine whose load average was 15 to 67 on 64 cores; other sessions' builds were observed for set 2 only (3, 3 and 31 cargo or rustc processes at the start of its runs), and set 1's process counts were not reliable; times in ms as p50 / p95 / max; the raw per-call timings were used for this analysis and are not retained, and the call ranges quoted below come from that analysis):

| run | load at start | code, `src/tools/core/types.rs` | spec, this document |
|---|---|---|---|
| set 1, run 1 | 55 | 140 / 274 / 283 | 128 / 132 / 139 |
| set 1, run 2 | 63 | 88 / 92 / 142 | 126 / 130 / 176 |
| set 1, run 3 | 47 | 87 / 92 / 96 | 129 / 136 / 137 |
| set 1, pooled 150 calls | | 89 / 234 / 283 | 127 / 134 / 176 |
| set 2, run 1 | 18 | 87 / 92 / 94 | 126 / 132 / 138 |
| set 2, run 2 | 15 | 89 / 95 / 98 | 131 / 235 / 257 |
| set 2, run 3 | 23 | 158 / 240 / 295 | 134 / 336 / 394 |
| set 2, pooled 150 calls | | 90 / 195 / 295 | 129 / 314 / 394 |

The pooled p95 is the nearest rank on the 150 sorted calls of a set, rank ceil(0.95 x 150) = 143. Calls at or over 150 ms: code 25 of 150 in set 1 and 33 of 150 in set 2; spec 1 of 150 in set 1 and 44 of 150 in set 2. In eight of the twelve path-runs at most one call was at or over 150 ms (p95 92-136 ms, max up to 176 ms). In the other four runs the slow calls cluster in stretches of nearby calls, not scattered (set 1 run 1 code: calls 3 to 27; set 2 run 2 spec: calls 31 to 50; set 2 run 3 spec: calls 1 to 24; set 2 run 3 code: 33 calls between 8 and 50). The cause of the slow stretches was not determined.

**Phase 1 end-to-end: accepted by decision, not shown under the threshold at every load.** The pooled p95 is over 150 ms on the code path in both sets above (234 and 195 ms) and on the spec path in set 2 (314 ms); only the spec path of set 1 pooled under it (134 ms). When the slow stretches are absent, p95 is 92-95 ms on the code path and 130-136 ms on the spec path. The operator delegated the decision to the session that ran the plan (ledger ruling R17), and it accepted these numbers: the cost of a hooked call is judged by the one-working-day measure under "After Phase 1", not by this benchmark. A second check used a release build of 704fe514f and a consistent copy of the real 909 MB usage.db (280,779 rows) in a tmpfs clone, 3 runs of 50 calls per path, 150 pooled calls per set. In a set at load 47 falling to 30, the pooled p95 was 96 ms on the code path and 137 ms on the spec path (max 135 and 142 ms; no call at or over 150 ms). In a set at load 53 to 60, the pooled p95 of the code path was 157 ms (9 of 150 calls at or over 150 ms); the spec path of that set delivered no block, because the anchors of this document had been reaffirmed, so it does not time the same case and is not quoted. These runs show no extra cost from the real database. Scope: the verb process only, not the mod's `$.process.run` overhead; the numbers follow the machine load.

**After Phase 1:**

- The hook's own cost per call: the verb's wall time from the mod's side and the row's `latency_ms`. Report p50 and p95 for one working day after Phase 1. The `latency_ms` of a `native:<Tool>` row starts after process start and argument parsing and ends before the usage insert, so it understates the cost of a hooked call by the process start (about 15 ms) plus up to 250 ms of database lock wait; the mod does not record the verb's wall time from its side. The end-to-end benchmark (`scripts/bench_native_delivery.sh`) measures the whole process instead. If p95 is over the threshold, the next step is the index cached on disk (Non-goals).
- **Revisit-when:** p95 above about 150 ms per hooked call (the operator's working threshold, not a measured one), or a harness whose hooks cannot add context after a call.

## D4: options that lost

- (a) the server reloads or merges its guide ledger file before the path engines run: rejected, because it changes the persistence contract that `re_arm` and `expire_idle` rely on (a merge resurrects removed keys).
- (c) accept double delivery in Phase 1 and fix only the race between verb processes: rejected, because it leaves anti-goal 2 broken for all of Phase 1.

## Left to the builder

- The verb's final name and flag spelling, checked against the reserved box keys and verbs.
- Where the chokepoint lives (module and name), and the exact type of its result.
- The mod's timeout value and whether the branch lives in `postTool` or beside it.
- How a REPL script's native calls are treated after Phase 2 (today `isRepl` routes them through codescout because the guard refuses native tools).
- The test layout for the chokepoint, the verb and the mod branch.

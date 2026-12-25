---
kind: entry
status: adopted
title: Repo memories live in boxes only, with an entry cap, a duplicate check at write time and delivery at the edit
closed: 2026-12-21
confidence: med
created: 2026-11-23
entry_kind: proposal
log:
- '2026-11-23 proposed created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-12-08 edited:revisit_by codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
- '2026-12-21 proposed -> superseded codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-25 superseded -> adopted codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-01-15
source: architecture session 2026-11-23 (Snow Lion + reconnaissance), memory-architecture-session-log F-1 to F-4
status_since: 2026-12-25
---

**Decision:** Repo-wide memory lives in the boxes, apart from the seven map topics of `.codescout/memories/` (`architecture`, `conventions`, `development-commands`, `domain-glossary`, `gotchas`, `onboarding`, `project-overview`), which stay as product surface for every project. A memory is an entry of a box. A box may cap the size of its entries (`entry_cap`, opt-in, no default; the `laws` box declares 8192 B), and a project may cap its shared topics (`[memory] topic_cap_bytes`, opt-in). An entry over the cap becomes an index entry with child entries. A write shows the agent its contract (box, kind, bytes against the cap) and the entries that may already hold what it writes. The server delivers the entries anchored at a file when a tool reads or edits that file, once per session. The other memory topics moved into `knowledge/reference` and `runtime/work-streams` on 2026-12-14 (P2).

**Evidence log for the implementor:** read [[knowledge-log-memory-architecture-session-log]] (`docs/trackers/memory-architecture-session-log.md`) first. It holds the measurements and the code facts this proposal rests on, with the queries and the script to re-run the baseline:
- `memory-architecture-session-log:F-1`: reference knowledge needs no new status class; a status of class `deferred` with `revisit_by` stays out of the hot view until the date.
- `memory-architecture-session-log:F-2`: the SessionStart name list has its own JavaScript reader (`hooks/detect.mjs`), so the described index needs one renderer in the binary.
- `memory-architecture-session-log:F-3`: the use baseline (9.4% of anchoring topics read at the edit; subagents 8.9%; 13 of 815 reads by meaning).
- `memory-architecture-session-log:F-4`: no size cap, an exact-title duplicate check only, the name list sent three times, and the layering cycle where the write rules go.

**Experiments:** in this order; each step is kept only if its rule passes.
- **S1.** Make a ledger box for repo laws (proposed key `laws`, kinds `law` and `gotcha`, statuses `in-force: deferred` with `revisit_by`, `superseded: terminal`, `dropped: terminal`, `entry_cap: 8KB`). First solve the box write refusal in a linked worktree (`docs/conventions/box-harness-reference.md`, § The core verbs), because a topic write works there today. Then split the topic `gotchas` (40,957 B) into anchored entries. Pass: each of the 44 missed (edit, `gotchas`) pairs of F-3 maps to at most 3 entries.
- **S1.5.** Close the residual `2026-11-22-the-box-domain-module-memory-intent-boxes-depends-on-the-cli` first. Then add, in `file_entry` (`src/memory/intent/boxes.rs`): (a) the `entry_cap` check on `add`, `edit` and `now`, with the split by `##` headings when the body has them, else a refusal with the recipe; (b) the duplicate check in three layers: exact title (exists, `LiveDuplicate`), same anchor path, and the 3 nearest live entries by meaning when an embedder is available; a high match refuses with the entries and the routes `edit <key>` or re-send with `distinct_from`, a medium match writes and lists them as related; (c) one contract line in the open view and in `memory(box=…, action=list)`, and `<used> of <cap>` in every write answer. Pass: the similarity thresholds are fixed on the 340 live entries before use, so that the high threshold flags no pair that a person judges distinct in a sample of 30.
- **S2.** In the server chokepoint `call_tool_inner`, when a tool reads or edits path P, add one line (key and title) for each `laws` entry anchored at P, once per entry per session, for main sessions and subagents alike. Pass: in the F-3 pair measure, the share of (pair, anchoring entry) combinations where the entry was delivered or read rises from 9.4% to at least 50%, with at most 2 KB added per session on average.
- **S3.** Move the `*-state` topics to their stream boxes (the precedent is `box-pattern-state`, moved to `work-streams/2026-11-20-box-pattern-for-trackers` on 2026-11-20), and the `research/*` topics to a research ledger box with `reference: deferred` and `revisit_by`. Repoint the citations (`codescout box repoint`). Pass: no read of a moved topic ends without a route to its entry.
- **S4.** Replace the three copies of the name list with one render from the binary that the hook calls (F-2), the box root view with its described entries. Order the hot view hook by priority, not by key. Pass: about 14 KB less at session start, and S2 still passes.
- **S5.** A topic write that crosses 8 KB is refused and names its target box; the topics move from the largest down. Then `memory(topic=…)` becomes read-only and goes away. Pass: the topic store holds only the private topics.

**Decides when:** S2 decides the proposal. If S2 fails its rule, delivery at the edit does not raise use, and S3 to S5 are dropped: the move of 673 KB of topics is then not worth its cost. S1 and S1.5 stay useful either way.

**Scope:** Repo-wide memory of this repository: the shared topics, the box entries, the write path of both, and how both reach the model (session start, tool responses, subagents). Not covered: the private topics (`.codescout/private-memories/`, machine-local; they wait for the horizon entry `2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git`), the memories of the workspace members (`.codescout/projects/<id>/`), and any store across repositories or profiles (the operator chose repo-wide on 2026-11-23).

**Context:** 2026-11-23. The operator's problem: memories are not used well, the agent should get them more simply, and the stores should be fewer. Measured (F-3): of 815 reads, 804 name a topic; subagents read memory in 8.9% of their sessions; at an edit of an anchored file, the anchoring topic is read in 9.4% of the combinations. Today repo knowledge has two stores (topics and boxes), two retrieval stacks (`SemanticMemoryStore` and the librarian catalog), and two anchor mechanisms (`.anchors.toml` sidecars and entry anchors with `check` and `heal`). Topics are large (26 over 8 KB) and have no owner field. The design note of 2026-11-15 (`/home/marius/work/claude/plugins/notes/2026-11-15-memory-system-for-ledgers-design-note.md`) already decided that a hot tier is a rendered query and that a hook calls a CLI to load it.

**Alternatives considered:**
- A. Add a box owner to each topic (frontmatter, and the `bucket` of the semantic record). Lost: it keeps two stores and two retrieval stacks, and a topic can belong to one box only.
- B. Move all topics into boxes at once. Lost: the rewrite trap; the topics have users that no one has listed (citations in boxes and docs, the hooks, the subagent block).
- C without a size cap. Lost: a 40 KB unit can only be pulled, so delivery at the edit cannot work; the cap is what makes S2 possible.
- A new status class for reference knowledge. Lost: `deferred` with `revisit_by` already does it (F-1).
- A description parser in the hook. Lost: a second reader of the memory format (F-2).

**Consequences:**
- Now easier: one store, one retrieval stack, one anchor mechanism. A memory is small enough to arrive at the edit and to read in one call. Subagents get the rules that apply to the file without a brief. A duplicate is caught before it lands. Each piece of knowledge has a review date.
- Now harder: a law becomes a lifecycle entry with a status and a date. The box write refusal in a worktree must be solved first. The meaning layer of the duplicate check needs an embedder. An automatic split can give weak child titles. One new schema key (`entry_cap`) in `SCHEMA_KEYS` (`src/librarian/lifecycle/schema.rs:192`), with a test that a readme with the key parses it.

**Change scenarios absorbed:**
- A work stream ends: its memory leaves with it (`box end`).
- A memory grows: it becomes an index entry, then a candidate box (`candidate_min`), with no new mechanism.
- A new harness or a new subagent type: delivery is in the server, so nothing changes per harness.
- A store across repositories comes later: only the laws box gains a second home; the write and delivery rules stay.

**Revisit-when:** S2 fails its rule; or reads by meaning rise above about 10% of memory reads, which makes one search across all boxes worth its cost; or the horizon entry on a local box is decided, which gives the private topics a home.

**Unanchored:** a proposal; no code implements it yet.

## Amendments

**2026-11-23 — after the reconnaissance for the S1 plan and the notices of session `codescout-07`.** The decision stays in force. These six points change how S1 and S1.5 run, and they replace the text above where the two disagree. The evidence is in [[knowledge-log-memory-architecture-session-log]] (F-5) and in the plan `docs/superpowers/plans/2026-11-23-repo-memories-s1-laws-box-and-write-rules.md`.

1. **Box writes from a linked worktree are decided elsewhere.** The S1 sentence "First solve the box write refusal in a linked worktree" and the consequence "The box write refusal in a worktree must be solved first" no longer hold. E6 ruling R7 (`docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md`) decides it, and E6a Task 5 implements it (`5c91e69a2`, branch `feat/e6a-derived-writes-20261123`, not yet on `experiments`): on an opted-in checkout, a write to an unbatched box from a linked worktree resolves in that worktree and commits on its branch; a `commit: batched` box keeps the refusal. The `laws` box is `commit: new-entries`, so it is covered. Meaning: a law written in a worktree is in force on other branches only after that branch merges. The temporary tracker `docs/trackers/temp/box-writes-from-a-linked-worktree.md` asked this question (its option B).
2. **Two readme keys, not one.** Besides `entry_cap`, a box needs `anchored_kinds`. Entry anchors exist only for kind `decision` today (the gates in `write_anchors`, `src/librarian/tools/lifecycle_anchors.rs`, and in `file_decision`, `src/memory/intent/decisions.rs`). Without the key, a law cannot carry the anchors that S1's pass rule, the duplicate check and S2 need.
3. **No default cap.** A readme without `entry_cap` has no cap; the `laws` box declares 8192. A default would refuse edits in the existing boxes: 96 live entries are over 4 KB, and the largest is 90,812 B (F-4).
4. **The automatic split runs on `add` only.** `edit` and `now` refuse a change that grows an entry past its cap, and pass one that does not grow it. A split of an existing entry would change what its citations point to.
5. **The `laws` box starts an entry as `new` (class `open`).** `initial_status` must be of class open (`InitialNotOpen`, `src/librarian/lifecycle/schema.rs`). The split of `gotchas` files its entries directly as `in-force` (class `deferred`) with a `revisit_by` date, so they stay out of the hot view (F-1).
6. **Order.** Three lines change the box write path: E6a first, then the phase B of the S1 plan, then the slice for batched boxes in a worktree (horizon `2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records`). Phase A of the plan (the two readme keys, the contract line of the open view, the threshold calibration) touches no file that E6a changes, and it runs now.


**2026-11-23 — S1 ran** (tasks B1 to B5 of the plan; evidence: [[knowledge-log-memory-architecture-session-log]] F-10 and the recipe `2026-11-23-count-the-laws-entries-that-an-edit-of-an-anchored-file` of the `debug` box). The box `laws` holds the 19 sections of `gotchas`. The operator ordered them compressed, and a check against the repository corrected 9 stale facts: the text went from 40957 B to 20132 B, and the largest entry is 3482 B (the cap is 8192 B). The pass rule holds: no edited path maps to more than 1 entry (the limit is 3), and a pair that missed the topic reaches at most 4 entries and 8193 B, against 40957 B for the whole topic. The pass is weak. 44 of the 56 pairs that edited an anchored file missed the topic, and 20 of those 44 reach no entry: 8 of the 15 edited paths (`CLAUDE.md`, `Cargo.toml`, `.codescout/system-prompt.md` and five source files) are named by no section, because the old topic anchored broad files that no single gotcha is about. For S2: a delivery at the edit reaches 24 of the 44 missed pairs, so the rest need another route, such as a short name list for the files that no entry anchors.


**2026-11-23 — what S1 and S1.5 built** (branch `experiments`; SHA and the first 12 characters of the stable patch-id):

- A1, the readme keys `entry_cap` and `anchored_kinds`: `8eb670617` (`146b456f70a4`).
- A2, the contract line in the box open view: `3bbbdc4f3` (`7a3517c00531`).
- B1, `lifecycle::listing`; the box module no longer imports the CLI: `b6a756136` (`2214c03b6e37`).
- B2, anchors on any kind of `anchored_kinds`: `642463daf` (`912000fd6951`).
- B3, the entry cap: a split on add, growth refused on edit and `now`, bytes in every answer: `638af9741` (`c4041393eb2a`).
- B4, the contract in `memory(box, list)`: `7d1181fd1` (`62b444c0fe77`).
- B5, the box `laws`: `62b4853f9` (`e20d88459e52`) and 19 commits of its entries; the stub of `gotchas` and the S1 result: `46fb958d3` (`4526b18e35ee`).
- B6, the refusal of an anchor a live entry holds, `distinct_from`, and `related` in every add answer: `71c08608e` (`6009a4153538`).

The gate on this state (`./scripts/gate.sh`, 2026-11-23): Python, fmt and clippy exit 0, the lean lane 13759 of 13759 tests, the default lane 13857 of 13857. An earlier run of the same gate, before B6, failed one test of another area (`cli_box a_ctrl_c_to_the_whole_group_…`, exit 130 for 3); it passed alone eight times and in this run, and the bug is open in the `bugs` box.

Not built: task A3 (the thresholds of a meaning layer wait for title pairs that the operator labels), the meaning layer itself (the semantic index lacks entries filed since its last refresh, F-6), and `distinct_from` on `memory(box, add)`. The words layer of the duplicate check lists `related` entries and refuses nothing; its rule is not calibrated. The live `codescout` binary was built before B2, so B2 to B4 and B6 are not live until the next `./scripts/rb.sh` and `/mcp`. The entry stays `proposed`; S2 decides it.


**2026-11-23, after 22:16 — the live binary caught up.** `target/release/codescout` was rebuilt at 22:16, after B6 (22:01), and the MCP server reconnected. Verified: `codescout box help add` names `distinct_from`. So B2 to B6 are live, and the sentence above that they are not live until the next build no longer holds.


**2026-11-23, task A3 measured (F-12 of the session log).** The plan asked for about 40 labelled title pairs to set a refusal threshold. Two rounds ran, labelled by Opus subagents from the entry bodies: 122 pairs from a pool of 885 records, 22 `same`, of which 10 are a feedback finding and the issue filed from it. Without those: the words hint has precision 0.17 and recall 0.67. A title embedding gives precision 0.16 at recall 0.92. Adding the first 200 characters of the body gives precision 0.21 at recall 0.92, or 0.31 at 0.67, but nine pairs were picked by a body link, so that signal is partly circular. So the rule above stands: the words hint never refuses, and no similarity threshold refuses an add. The refusal stays with the anchor check. A feedback finding links to its issue by key, so no similarity is needed. Both embedding scores used `all-MiniLM-L6-v2`, not the project model.


**2026-11-23, task A3 with the project model (F-12, round 3).** `CodeRankEmbed` (the local llama-server) on the title plus the first 200 body characters is the best signal found: area under the curve 0.89, precision 0.67 at recall 0.67 (8 of 12 flags), against 0.17 for the words hint. Titles alone give 0.80 and 0.44. A body of 800 or 2000 characters is worse (0.82 and 0.83). The thresholds are tuned on 12 positives, so they are a best case. The rule above stands: no similarity threshold refuses an add. A stronger `related` hint from this signal waits for a held-out sample.


**2026-11-23, task A3 round 4, held out (F-12).** The thresholds of the previous amendment did not hold on 77 new pairs: at a cosine of 0.62 or more, 2 of 38 pairs are `same` and 11 of 38 are `same` or `related`. The 0.67 precision of the previous amendment was tuned on 12 positives. So the rule stands, and it is now final for A3: the words hint never refuses, and no similarity threshold, word or embedding, refuses or edits an add. An embedding signal finds neighbours to read (29% at 0.62), not duplicates (5%), and would need the llama-server at add time.


**2026-11-23, the S1 reach gap goes inside S2 (operator decision).** S1 measured (F-10) that 20 of the 44 missed pairs reach no entry, because 8 of the 15 edited paths map to no entry: `CLAUDE.md`, `Cargo.toml`, `.codescout/system-prompt.md`, `src/lsp/client.rs`, `src/memory/anchors.rs`, `src/tools/mod.rs`, `src/util/path_security.rs`, `src/librarian/catalog/audit/mod.rs`. The operator decided that S2 handles this gap, together with its ruling on this ADR, and that it is not a separate step before S2. S2 must therefore state, for each of these paths, which law, gotcha or other entry it reaches, or that it reaches none on purpose.



**2026-11-24, S2 built: every box, 3 lines, a new pass rule.** The entry stays `proposed`. The ruling waits for 7 days live.

- **Scope.** S2 delivers the live entries of every box that anchors a file, not only `laws`. A tool call that names a file gets one block of at most 3 lines (box, key, title) per answer, each entry once per ledger. The replay (F-13 of [[knowledge-log-memory-architecture-session-log]], data in `docs/research/data/2026-11-24-s2-delivery-replay/`) gives reach 33.6% of (session, agent) pairs, against 8.7% for `laws` only. 20 of the 33 anchored entries are in `adr`. In the replay, 87% of (pair, entry) combinations at an edit are delivered before the first edit, at 234 B per pair on average (p99 2,758 B).
- **Pass rule, replaced.** The rule of the S2 step above cannot fail: an edit carries its own path, so every edit of an anchored file is a delivery. S2 passes when, over at least 7 days live, (a) at least 80% of the (pair, entry) combinations at an edit have the entry delivered on an earlier call, and (b) the average is at most 2 KB per pair. (c) reach and (d) use are reported with no threshold. The recipe is `2026-11-24-measure-what-the-anchored-entries-engine-delivers-by-session` of the `debug` box.
- **The S1 reach gap.** The 8 paths of the amendment above (`CLAUDE.md`, `Cargo.toml`, `.codescout/system-prompt.md`, `src/lsp/client.rs`, `src/memory/anchors.rs`, `src/tools/mod.rs`, `src/util/path_security.rs`, `src/librarian/catalog/audit/mod.rs`) reach no entry on purpose. No entry of any box anchors them (F-13). Some live entries name them in their bodies, mostly in `bugs`, which anchors nothing; naming is not anchoring, and an entry about one of them reaches it only once it is anchored there.
- **Built** (branch `experiments`; SHA and the first 12 characters of the stable patch-id): the lookup `lifecycle::anchored::anchored_at`: `e469a3cd1` (`4be616b2fd93`); its debug-log fix: `9d0fd2b61` (`fcb7a0a13f57`); the engine `anchored-entries` and its wiring in `Tool::call_content`: `5d471e3cb` (`7cf5d66149d0`).
- **Gate of 2026-11-24 (`./scripts/gate.sh`), red because of an uncommitted peer edit.** Python 2721 passed, fmt and clippy exit 0. The lean lane had 1 red test and the default lane 5, all in guide-content tests: `doc_tool_refs a_documented_call_names_a_live_tool`, three `librarian::tools::*` guide tests, and `guide_hint_tests::a_write_to_a_tracker_or_bug_file_is_routed_to_its_section`. A peer had rewritten `src/prompts/guides/librarian.md` and `librarian-runtime.md` in the shared tree and not yet committed them. All 5 pass on a clean detached checkout of HEAD `e4a8b323a`, which holds the three commits. This is not a green gate.
- **Live.** The engine runs after `./scripts/rb.sh` and `/mcp`. Day 0 of the 7 days is that restart, or the first clean binary's restart: the measure counts only the rows of a clean binary whose history holds `5d471e3cb` (or a commit with its patch-id).

**2026-11-28 — what clears the delivery ledger (read from the code, not from the text above).** The Decision says an entry is delivered "once per session". The code delivers it once per ledger. Each principal has its own ledger: a session, plus an agent id for a subagent ([[2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id]]). `emit_anchored_entries` (`src/engines/emitters.rs`) stamps the key `anchored:<box>/<key>` in the conversation's `GuideLedger`, and the entry comes back after the stamp leaves `emitted`. Five paths remove it (`src/tools/guide_ledger.rs`, `RearmCause`):

- `Activate` and `PostCompact`: `clear` empties `emitted`. `workspace(post_compact=true)` and `workspace(activate)` on a server with no companion rendezvous reach it.
- `Rekey`: `rekey` empties `emitted` when the ledger now serves another conversation (a `/clear`, a resume, a new session id).
- `Adopt`: a principal that re-adopts its history on disk loses each key the history does not hold.
- `IdleTtl`: `expire_idle` drops each stamp older than the idle TTL. The anonymous tier uses `DEFAULT_IDLE_TTL_SECS = 7200` (two hours).

`ProjectSwitch` and `SubagentRearm` also record a cause, but `re_arm` removes only the topics it names (the project-scoped guides, or the topics a subagent asked for). I did not find a call that names an `anchored:` key. I did not run a test that proves it, so treat "they do not clear it" as read, not measured.

A text that says "three events" is wrong by two: it leaves out `Rekey` and `Adopt`. Two earlier rewrites of the Decision tried to name the clearing events (`3de2530ac`, `5d8cb2b54`). Neither is on `experiments`, because their lists did not match this code. The measure for S2 should count a delivery per ledger and per clear, not per session.

**2026-12-08 — the pass rule of S2 changes from delivery to use (operator decision, taken after the first measurement).** The first 14-day measurement ([[2026-12-08-s2-of-the-repo-memories-adr-measured-over-14-days-live-rule]]) gave rule (a) at 60.0% of the combinations (68.5% on clean builds only) against 80%. Counting only the combinations whose entry existed when it could have been delivered, (a) reads 72.1% and 78.2%. Use (d) was 5.4% of pairs. The operator chose to change the criterion, not the threshold of (a): the aim of S2 is that agents use the entries, and (a) measures only that an entry arrived. This rule replaces the pass rule of 2026-11-24 for the ruling. It was fixed before any data of its window was read; the script's (e) line was run once on the earlier window to check that it does not crash, and its output was not read.
- **Pass rule.** Over a window of at least 14 days that starts at 2026-12-08 16:00 UTC, over the (pair, entry) combinations at an edit that could have been delivered (the (a') set), the share in which the pair read the entry before the edit (`codescout box <box> show <key>` or a `memory` read of the topic), for entries delivered before the edit, minus the same share for entries not delivered, is at least 15 percentage points. Each of the two groups holds at least 150 combinations; with fewer, or with a shorter window, the script prints no ruling and the entry stays `proposed`.
- **Reported, no threshold:** (a) and (a'), (c) reach, (d) use.
- **Rule (b) is unchanged** (the average is at most 2 KB per pair). The amendment of 2026-11-24 does not say whether the average runs over all pairs of the window or over the pairs that got a delivery. The first measurement gave 873 B and 2687 B. The operator rules on the denominator before the window closes.
- **Limit of the rule.** A pair that reads a file before editing it may be more careful in other ways too, so a lift is evidence of use, not proof that delivery caused it. The read of an entry file by a native tool is not seen, so both shares are floors.
- **Recipe:** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <repo root> --since '2026-12-08 16:00'`. The earliest ruling is 2026-12-22 16:00 UTC.
- **If S2 fails this rule,** the text of **Decides when** applies: S3 to S5 are dropped, and S1 and S1.5 stay.

**2026-12-13 — a proposal after an architecture review (Snow Lion): one record, one rendered index, one door. The operator has not ruled on it.** The Decision and the S2 pass rule stay as they are. The two points under "Open for the operator" change this entry only when the operator rules on them.

**Valid:** dated 2026-12-13

**Measured on 2026-12-13** (`.codescout/usage.db`, rows from 2026-11-13; files at `experiments` `981dc3035`). The operator said on 2026-12-08 that measurements taken while the surface changes may read wrong, so these are a state, not a verdict.
- Agents made 19,254 `call:box` calls and 759 `memory` calls: 25 to 1. Of the 451 topic reads, 24 carry a `query`. `memory` with a `box` argument has about 20 calls, so the CLI is the door of the boxes.
- Topics: 73 files, 576,763 B, 22 over 8 KB; no frontmatter. Since `5e2766cef` (2026-11-27) a topic read prints `Record metadata: created=… · updated=…`, taken from git or from a `.metadata.toml` sidecar (`src/memory/metadata.rs`; 4 sidecars on disk, 1 tracked), so a topic can own three files. Box entries: 1,842 files in 55 collections, 103 over 8 KB.
- Two anchor mechanisms still exist: 19 `.anchors.toml` sidecars and 229 entries with `anchors:`. Two retrieval stacks still exist (`SemanticMemoryStore`, `src/memory/semantic_store.rs:51`; `box_query`, `src/memory/intent/boxes.rs:1631`).
- S2 at 5.2 days (`s2_live_measure.py --since '2026-12-08 16:00'`, no ruling): reach 86 of 138 pairs (62.3%); (a) 40 of 112 (35.7%); (e) 1 of 40 delivered entries read before the edit, 0 of 56 not delivered; (b) 2,152 B per pair over all pairs.
- A grep of `src/`, `crates/` and `Cargo.toml` for a chat or messages endpoint finds none: codescout has no generative client.

**What the field does** (primary sources, read 2026-12-13):
- Anthropic, "Effective context engineering for AI agents" (2025-09-29, `https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents`): agents keep "lightweight identifiers (file paths, stored queries, web links, etc.)" and load data at run time; `CLAUDE.md` goes in up front and `glob` and `grep` fetch the rest, "effectively bypassing the issues of stale indexing"; "file sizes suggest complexity; naming conventions hint at purpose; timestamps can be a proxy for relevance".
- Anthropic memory tool (`https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool`): "a directory of memory files", client-side, six commands (`view`, `create`, `str_replace`, `insert`, `delete`, `rename`). Its guidance asks the application to cap the size of a file and to delete files not accessed for a long time.
- Claude Code auto-memory (the system prompt of the session that wrote this): one fact per file, frontmatter `name`, `description`, `type`, and an index `MEMORY.md` with one line per memory.
- Secondary sources only, not verified: a plain-file agent at 74.0% on LoCoMo against 68.5% for a graph store; files degrade when facts change; automatic consolidation destroys valid facts through wrong deletes. No measured comparison of delivery modes was found.

So the field converged on files, a small index with descriptions, and reads on demand. Its open problem is validity over time. The boxes already have that part (statuses, `supersede`, hashed anchors, `revisit_by`, `stale_after`); the topics have dates only.

**The proposal.** Five layers; a layer depends only on the layers below it.
1. **Record:** one markdown file with frontmatter (a one-line `description`, dates, status, anchors). The only source of truth.
2. **Type and place:** as [[2026-12-08-box-v2-partition-a-core-set-of-entry-types-is-named-once]] decides.
3. **Index:** `derived.db`, tantivy, vectors. Regenerable; never a source.
4. **Delivery:** the index at session start, a line at an anchored file, and pull. `GuideLedger` holds what each principal already got.
5. **Policy:** who consolidates and who forgets (the hygiene sweep, the external consumer, the agent). Outside the binary; it reads the `--json` contract.

The steps, ordered by gain against risk:
- **P1. One index, with the description a record already has.** Corrected on 2026-12-13 after reconnaissance ([[2026-12-13-memory-architecture-the-2026-12-13-adr-amendment-proposed-as]]): the first text of P1 asked for an index rendered once by the binary with a byte budget, and that exists. `src/map/mod.rs` renders the project map (at most 8 rows and 500 characters) into the server instructions since 2026-12-01 (`docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md`). Two things are left. (a) A second list: the SessionStart hook line `codescout MEMORIES:` (`claude-plugins/codescout-companion/hooks/session-start.mjs:244`), built by the JS reader of F-2. (b) `memory(action="list")` prints bare names, although 69 of 73 topics start with an H1 title (4,646 characters in all). A box `list` already prints the title of each entry, so P2 gives (b) with no new code. Pass for (a): one list at session start, and the share of main sessions that read a memory (63.8% in F-3) does not fall.

- **P2. A topic becomes an entry of a type `reference`.** It gains frontmatter, dates, a cap and `supersede`. Then `memory(topic=…)`, the `.anchors.toml` sidecars and `SemanticMemoryStore` go away. This is S3 and S5.
- **P3. Forgetting by evidence, never automatic.** A hygiene step joins `stale_after` with the last read in `usage.db` and proposes a close. A person or an agent decides; git keeps the history.
- **P4. Consolidation is `promote`, run by the host.** The staging collection of Box v2 is the episodic step: a draft goes to the ledger of its type or expires. The server stays passive.
- **P5. Fewer places.** Collections with no hot entry (`quality/copilot`, `quality/opencode`, `quality/review-catches` on 2026-12-13) are candidates to end, one at a time, ranked by use.

**Alternatives considered:**
- A vector or graph store as the source. Lost: task A3 of this entry shows that similarity does not separate duplicates from neighbours, and 24 of 451 topic reads use a query.
- A generative model in the server for distillation. Lost: it ends the passive server, and it loses facts without a trace.

**Change scenarios absorbed:** ten times the entries (the index has a fixed budget, and layer 3 rebuilds from files); a new harness (delivery is in the server and the CLI); a second repository (the types ship with the binary); memory outside git ([[2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git]] uses the same record).

**Confidence:** medium for what is left of P1, and for P2 and P3; low for the order of P5.

**Open for the operator:**
1. **Decouple or not.** This entry drops S3 to S5 if S2 fails. The review finds two separate bets: one store rests on the traffic (25 to 1), on two stacks and on topics that have dates but no status, no `supersede` and no review date; delivery at the edit is a bet on behaviour. The review recommends that S2 decides delivery only.
2. **What is left of P1.** The index is built (see P1). The choice is now smaller: remove the hook's second list (a), in another repository and in five profiles; or show H1 titles in `memory(action="list")` (b), on a surface that S5 removes; or neither, and let P2 bring the descriptions.


**A limit of rule (e), for the ruling:** it counts a `show` after a delivered line. A title of `laws` or `adr` is written as a rule, so an agent can use the line without a `show`. Rule (e) can therefore fail while delivery helps; the script cannot see that case.

**Not rechecked:** the three copies of the name list (F-4, 2026-11-23). The session that wrote this saw one list of bare names from the SessionStart hook, cut to the first topics.

**2026-12-13, the operator's answer.** The session put the two open points to the operator with its recommendations, and the operator answered "go". The session reads this as: P1 starts now and does not wait for S2. The answer was given to the first text of P1, which reconnaissance then showed to be built already, so it does not cover the smaller choice of point 2; the session put that choice to the operator again and wrote no code.
 It also reads it as agreement that S2 decides delivery only; the operator did not say that in words, so the **Decides when** text above stays until the operator confirms it at the S2 ruling (earliest 2026-12-22).

**2026-12-14, the operator's ruling on open point 1 (decouple).** The operator chose to decouple P2 from S2 (asked in a session that ran `s2_live_measure.py` first). S2 decides delivery only. S3 to S5 no longer drop if S2 fails; this replaces the second sentence of **Decides when** above. The pass rule of S2 is unchanged: a window of 14 days from 2026-12-08 16:00 UTC, at least 150 combinations in each group, a lift of at least 15 points. State at the time: 5.3 days, no ruling; 40 delivered and 56 not delivered combinations; lift +2.5 points. The rule was not touched after that reading. Open point 2 (what is left of P1) is still open, and this ruling does not approve the P2 plan (`docs/superpowers/plans/2026-12-13-repo-memories-p2-topics-to-reference-entries.md`, a draft).

**2026-12-14, later the same day: the operator approves the P2 plan as the basis of work and rules open point 2: neither.** The hook line `codescout MEMORIES:` stays, `memory(action="list")` is not changed, and the descriptions come through entry titles at P2. This replaces the two limits of the paragraph above. The plan (`docs/superpowers/plans/2026-12-13-repo-memories-p2-topics-to-reference-entries.md`, `f2b6b0fb3`) is approved as a plan; the operator has not yet said to start Task 1, so no collection is made and no topic moves. The ADR stays `proposed`.

**2026-12-20 — the operator answers "boxes only": no.** Asked from the review terminal on the question `runtime/runtime` `2026-12-15-ruling-needed-repo-memories-adr-s2-rule-a-fails-at-60-0-68-5`. P2 ran in full on 2026-12-14 after the go above (plan commits `52c2a0805` to `f97813320`; topic deletes `ad1d02948`, `2103c4bdc`, `39daa4a8c`, `3e0ac4b69`): 66 of 73 topics are entries of `knowledge/reference` or `runtime/work-streams`. The seven map topics stay as product surface (the stays group, variant A), and the size cap is opt-in (`afbed0822`, Task 5 variant A; no default cap, as point A3 above already found). The Decision sentence is edited to say so; before this edit it read "Repo-wide memory has one store, the boxes … with a size cap (`entry_cap`, default 8 KB) … the topic store keeps only the private topics". The S2 rule of 2026-12-08 is unchanged and still decides delivery at the edit: its earliest ruling is 2026-12-22 16:00 UTC. The denominator of rule (b) is still open and is filed as its own question. The ADR stays `proposed` until the S2 ruling.

**2026-12-20, later the same day — the operator rules the denominator of rule (b): the pairs that got a delivery.** The average of rule (b) runs over the pairs of the window that got at least one delivery, not over all pairs; the limit stays 2048 B. Reason: it is the cost an agent that receives deliveries pays, and an average over all pairs falls as reach falls, so it would reward delivering to fewer sessions. The ruling was made blind: `s2_live_measure.py` ran at 2026-12-20 19:51 UTC with its `(b)` line filtered out and kept unread in a scratch file; nobody read a (b) figure of this window before the ruling. The operator knew the first measurement (before the window): 873 B over all pairs, 2687 B over the pairs that got one. The blind run, other lines: window 12.2 days, 968 pairs, 1860 deliveries; (e) delivered 55 combinations, read 2 (3.6%), not delivered 105, read 1 (1.0%), lift +2.7 points; (a) 28.1%, (a') 34.4%; (c) 450 of 968 pairs (46.5%); (d) 38 of 450 (8.4%); 12,431 rows of gone worktrees left out. At about 4.5 delivered combinations a day, the delivered group reaches the 150 that (e) needs around 2027-01-10, so the run at 14 days (2026-12-22 16:00 UTC) prints no ruling and the window goes on. **Read after the ruling was committed (`600c5c6fe`):** the blind run's `(b)` line gave 1727 B over the pairs that got a delivery (803 B over all pairs); p99 11,576 B, max 45,846 B. That p99 ran over all pairs, zeros included; over the pairs that got a delivery, the rule's denominator, it is 14,201 B (the fixed `(b)` line of `5f780a8f6`, 2026-12-20; median 650 B). Under the 2048 B limit, but not a ruling: S2 rules only when (e) does, and the tail is heavy.

## Closed

**Adopted as:** [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]] (storage and organization, Variant A: unified `memories/` box on one core `memory` type; S1, S1.5, and P2 were built and shipped from this proposal). Status corrected from `superseded` to `adopted` on 2026-12-25 to match the `adr` proposal lifecycle (`proposed` -> `adopted` or `dropped`).

The decoupled S2 delivery-at-edit experiment continues unchanged, carried verbatim into [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]]. All history and amendments above are preserved as recorded.

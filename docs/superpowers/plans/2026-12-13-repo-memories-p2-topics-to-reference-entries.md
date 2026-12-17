# P2: shared memory topics become box entries — Implementation Plan (APPROVED AS A PLAN 2026-12-14; Task 1 waits for the operator's go)

> **For agentic workers:** the operator approved this plan on 2026-12-14 but has not said to start. Do not run Task 1 until the operator says so. Then use superpowers:subagent-driven-development or superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Move the shared topics of `.codescout/memories/` into box entries, one group at a time, with a route left behind for every read.

**Architecture:** A topic becomes one entry (or an index entry with child entries when it is over 8 KB) in a ledger collection. The cut by `## ` heading, the `entry_cap` and `promote` already exist in the binary (S1, S1.5). The move is a script on top of them, not new server code. The server changes only at the end, for the six names of `MEMORY_ROWS`.

**Tech Stack:** `codescout box` verbs (`add`, `promote`, `check`), `codescout box repoint`, `codescout py`, `.codescout/usage.db`.

**Spec:** `docs/boxes/knowledge/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a.md` (amendment of 2026-12-13, P2; steps S3 and S5). Numbers: `docs/boxes/knowledge-log/memory-architecture-session-log/2026-12-13-inventory-of-the-73-memory-topics-for-p2-size-reads-citers.md` (the table and the script `files/<key>/inventory.py`; re-run it before each group, because the numbers are a state, not a verdict).

## Gates (gates 2 and 3 must be open before Task 1)

1. **S2 is not a gate.** Ruling A, given by the operator on 2026-12-14: S2 decides delivery only; S3–S5 do not drop if S2 fails. S2 itself stays as fixed on 2026-12-08 (window of 14 days from 2026-12-08 16:00 UTC, 150 combinations in each group, a lift of 15 points). State on 2026-12-14: 5.3 days, no ruling; groups of 40 and 56 combinations; lift +2.5 points. The rule was not changed.
2. **Operator approval of this plan.** Given on 2026-12-14 (basis of work). Task 1 starts only when the operator says so; the ADR stays `proposed`.
3. **Operator ruling B.** Given on 2026-12-14: neither. The hook line `codescout MEMORIES:` stays and `memory(action="list")` is not changed; descriptions come through entry titles at P2. The earlier options were the hook line (`claude-plugins/codescout-companion/hooks/session-start.mjs:244`) and H1 titles in `memory(action="list")`.

## Global Constraints

- Move by group, never all at once (ADR alternative B, the rewrite trap).
- Do not push. Commit by pathspec in this shared checkout.
- Keep `codescout box` and its `--json` read contract stable: the external consumer reads `box decisions --json` and `box timeline --json`.
- An entry is at most 8192 B (`entry_cap`). A body over it is cut at `## ` headings; a body with none is refused.
- No topic moves before the inventory lists who cites it, and the inventory is re-run first.
- Pass for a moved topic (S3): no read of it ends without a route to its entry.

## Review Focus

- **The map names six topics.** `MEMORY_ROWS` in `src/map/mod.rs` renders `development-commands`, `gotchas`, `architecture`, `conventions`, `domain-glossary` and `project-overview` as `memory <topic>` rows. A moved topic must still resolve there, or the map must change in the same commit.
- **Other repositories use the same tool.** `/home/marius/work/claude/consumer/.codescout/memories/` holds topics (`architecture`, `conventions`, `onboarding`). Removing `memory(topic=…)` breaks them. P2 therefore does not remove the tool.
- **Private and member topics have no box.** `.codescout/private-memories/` (4 entries) and `.codescout/projects/<id>/memories` still use `memory` and `SemanticMemoryStore`. They wait for the horizon entry `2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git`.
- **A stub still earns reads.** `gotchas` is a stub since 2026-11-23 and still had 19 reads in 12 sessions on 2026-12-13.
- **`onboarding` is written by a flow.** The onboarding prompt and `src/tools/run_command/tests.rs` expect the file; it stays.
- **Anchors differ in kind.** A sidecar `.anchors.toml` holds content hashes for paths; an entry anchor is checked by `check` and `heal`. A move must carry each anchor over, or say which one it dropped.

## File Structure

- Create: `docs/boxes/knowledge/reference/readme.md` — the ledger for `reference` entries (copy the shape of `docs/boxes/knowledge/laws/readme.md`: `entry_cap: 8192`, `in-force: deferred` with `revisit_by`, `superseded` and `dropped` terminal).
- Create: `docs/boxes/knowledge/research/readme.md` — the research ledger (`reference: deferred`), unless Task 1 finds that one collection serves both.
- Create: a migration script for `codescout py`, kept beside the inventory script (location decided in Task 2).
- Modify, late: `src/map/mod.rs` (`MEMORY_ROWS`), `src/map/gather.rs`, `src/tools/memory/mod.rs` (write refusal over 8 KB), and the prompts under `src/prompts/` that name `memory(action="read", topic=…)`.

## Task 1: The target collections

**Files:** Create `docs/boxes/knowledge/reference/readme.md` and, if needed, `docs/boxes/knowledge/research/readme.md`.

**Interfaces:**
- Produces: collection addresses `knowledge/reference` and `knowledge/research`; each accepts `codescout box <key> add --kind reference`.

- [x] **Step 1:** Find out how a collection is created today. The `codescout box` card lists templates (`adr`, `constitution`, `laws`, `probes`, `residuals`, …); the skill `codescout-companion:box-layout` covers when a box is wanted. Not verified here: whether a `reference` template exists.
- [x] **Step 2:** Write the readme. Kinds: `reference`. Statuses: `new: open`, `in-force: deferred`, `superseded`, `dropped` (terminal). `anchored_kinds: [reference]`.
- [x] **Step 3:** Run `codescout box knowledge/reference check`. Expected: no findings.
- [x] **Step 4:** Add one throw-away entry over 8192 B with `## ` headings. Expected: an index entry and one child per section. Close it as `dropped`.
- [x] **Step 5:** Commit by pathspec.

**Done 2026-12-14** (`daef7546f`, `0f98bf044`). Findings that Task 2 must use:
- There is no `reference` template. `box new laws` gives `type: law` with a Rule/Why/How body, so the readme is hand-written, in the shape of `knowledge/laws`. Only `knowledge/reference` was made; `knowledge/research` was not (open question 1: one collection, until the operator says otherwise).
- `initial_status` must be of class `open`, so it is `new`. A moved topic is filed with `status: in-force`, and that needs `revisit_by`: send JSON `{"title", "kind", "status": "in-force", "fields": {"revisit_by": "YYYY-MM-DD"}, "body"}` (`@file`); a `--revisit_by` flag is ignored.
- Over the cap, an add makes an index entry (90 B for three sections) with a `## Parts` list and one child entry per section. A child key is the heading alone (`alpha`), not prefixed by its parent.
- A second add whose heading equals the title of a live entry is refused whole (`the section Alpha would become a child entry with the title of the live entry Alpha`). Task 2 must rename a colliding heading, for example with the topic's H1 as prefix, before it adds. A dropped entry is not live, but it keeps its file name.

## Task 2: The migration verb (dry run first)

**Done 2026-12-14.** The migration is the box verb `codescout box knowledge/reference import '{"topic": "<name>", "apply": true}'`, as `bugs import` is for legacy bug files. A verb writes only through the door of the box and runs no `git`, so it files the entry and prints the rest as lines to run. Changes from the first text of this task:
- **No repoint.** The stub keeps every citation of a topic resolving (S3's pass rule), and `box repoint` would rewrite a bare key such as `architecture` in every document. Citations are repointed later, if at all.
- **No created date.** The core `add` sets `created` to today and takes no other value. The entry body starts with `**Moved from the topic ... on <today>.**` and, when the topic has a `.metadata.toml`, `The topic was last updated <date>.`
- **Anchors are a printed line,** `codescout anchors <entry path> --anchor <p1> --anchor <p2> …`: the JSON of `add` has no anchors key, and that verb replaces the whole list, so one call names every path. Not yet run on a real entry: Task 3 checks it.
- **The stub is a printed `memory(action="write", …)` line.** A topic with 0 reads in 30 days and no citer is deleted with `git rm` instead.

**Files:** Create `docs/boxes/knowledge/reference/scripts/import.py`; Test: `docs/boxes/knowledge/reference/scripts/tests/test_import.py` (13 tests, fake `codescout` module; the verb-policy tests `tests/test_box_verbs_*` pass).

- [x] **Step 1:** `test_apply_files_the_topic_whole_and_prints_the_key`: the body after the H1 is in the entry whole, behind one added line. (The cut at `## ` headings is the core `add`, tested in Task 1.)
- [x] **Step 2:** `test_the_anchors_of_the_sidecar_become_one_command_line` and `test_a_topic_without_a_sidecar_prints_no_anchor_line`.
- [x] **Step 2b:** `test_colliding_heading_is_renamed`, `test_a_heading_repeated_inside_the_topic_is_renamed_once`, `test_two_topics_with_the_same_headings_both_file`. A clashing `## X` becomes `## <title>: X`; a heading in a code fence is untouched.
- [x] **Step 3:** `test_the_updated_date_of_the_metadata_sidecar_is_named`.
- [x] **Step 4:** Implemented through `codescout.box.add`. Title: the H1, else the last name (`test_a_topic_without_a_title_line_takes_its_last_name`). Refusals: a missing topic or a bad name, a stub, a live title, a refusal of the core.
- [x] **Step 5:** The stub text is printed (`next, stub:`). The delete or the stub is run by the person or agent that applies the plan, after the inventory is re-run.
- [x] **Step 6:** Dry run on `research/setup-ab-fresh-v2-screen-20261109`: a plan of 1,366 bytes, nothing written.

## Task 3: Pilot with one topic

**Done 2026-12-14** on `research/setup-ab-fresh-v2-screen-20261109` (1.3 KB, 0 reads, 0 citers in the inventory). Entry `knowledge/reference/setup-a-b-fresh-pool-v2-bare-arm-screen-2026-11-08-09` (`367d2f99b`); stub commit `59ea5913e`.

- [x] **Step 1:** `import` with `"apply": true` filed the entry, `in-force`, `revisit_by` 2027-03-14.
- [x] **Step 2:** Checks. The topic body is in the entry whole (a byte check in Python: `body in entry`). `memory(action="read", topic=…)` returns the stub with the route `codescout box knowledge/reference show <key> --full`. `codescout box knowledge/reference check` and `codescout box check` report no findings.
- [x] **Step 3:** Committed by pathspec. The stop for the operator before Task 4 is kept.

Findings for Task 4:
- **A stub write makes a sidecar.** `memory(action="write")` creates `<topic>.metadata.toml` (`updated`, `updated_hash`), untracked. The pilot committed it with the stub, as `catalog-sql-hazards.metadata.toml` is tracked. A deleted topic leaves none. The stub write needs `force: true`, because it cuts the topic by more than half.
- **The entry key comes from the title, not from the topic name:** `setup-a-b-fresh-pool-v2-bare-arm-screen-2026-11-08-09`. The stub prints it, so the route holds; a citation of the old topic name resolves through the stub only.
- **The `anchors` line is untested on a real entry.** The pilot topic has no sidecar. Pick a topic with one (31 have) for the first group, and run the printed `codescout anchors …` line before the stub.
- **`created` is UTC.** The entry says `created: 2026-12-13` and its first line says `2026-12-14` (local date). Harmless.

## Task 4: Group order (one group per pass; re-run the inventory before each)

Groups follow S3 and the inventory (counts as of 2026-12-13):

| Group | Topics | Why this place in the order |
|-|-|-|
| `*-state` | 4: `albert-feedback-state`, `artifact-identity-state` (41 KB, 47 reads), `lsp-worktree-routing-state-20261118`, `research/python-script-runner-state-20261117` | S3 names them first; precedent `box-pattern-state` (2026-11-20). Each needs a live stream box; check that before the move. |
| `research/*` | 43 (225 KB; the 44th, `python-script-runner-state-20261117`, is in the first group); 12 have no read and no citer | Few citers: none in `src/` or hooks; one in a `CLAUDE*.md` file (`hint-channel-authority`); 10 are cited by box entries, which `box repoint` rewrites. |
| reference | 18 | Rule-like topics (for example `test-design-discipline`, `claude-code-mcp-env`) may go to `laws` instead; the operator rules on each. |
| stays until the map changes | 6 (`MEMORY_ROWS` five, `onboarding`) | Last: needs `src/map/mod.rs`, `src/map/gather.rs` and prompt edits in the same change. |
| delete | `zz-probe-shared` | A probe fixture; check which probe uses it first. |

- [ ] **Step 1 (per group):** Re-run `inventory.py 30 --md`; compare with the table of this plan's spec. If a topic gained a citer in `src/` or the hooks, move it to the last group.
- [ ] **Step 2 (per group):** Run the script in dry run, give the operator the plan, then run it live.
- [ ] **Step 3 (per group):** Pass rule: `memory read` of each moved topic returns a route; `codescout box check` is clean; the reads of the group in `usage.db` still end in a `show` of the entry (measure after 7 days, not on the day).
- [ ] **Step 4 (per group):** Commit by pathspec; one commit per group.

### Task 4 progress

**Group 0 (small, safe) done 2026-12-14**, on the operator's go (operator, "start with the 12 `research/` topics with no read, one with a sidecar"): the pilot and 11 more, all `research/` topics with 0 reads in 30 days and no citer (`cs-verified-product-path-20261106` has the sidecar). Entries in `knowledge/reference`; commits `d008d633f` (stubs) and `7334f2f1c` (verb fix, child titles). Each topic became a stub first; on the operator's word ("poti sterge", 2026-12-14) the 12 stubs were then deleted (`ad1d02948`, 25 files with their sidecars; checked on disk, because `memory(action="delete")` answers `ok` also when it fails). The text lives in the entries, and git keeps the topics. The first line of each entry, `Moved from the topic ...`, now names a topic that is gone. 31 `research/` topics remain, then `*-state`, reference, stays and the one delete.

What the group showed, for the next groups:
- **`codescout anchors` does not take a box entry.** The verb prints `codescout box knowledge/reference reaffirm <key> --anchor <p> …` instead; run on `cs-verified-product-path`, it stored the hash of the path. A topic write also re-hashes the sidecar of the stub (`…anchors.toml` shows as modified); it is committed with the stub.
- **`memory` is not callable through `codescout call`,** so a stub is one MCP `memory(action="write", force=true)` call per topic. Eleven calls ran in one turn; there is no batch.
- **A body over the cap makes entries whose titles are bare headings** (`Done`, `Traps paid for`). `hint-channel-slices-20261105` gave 6 children. Their titles were prefixed by hand (`Hint channel slices 1-2: …`); the verb now prefixes every heading when the body is over 8192 B (`test_a_body_over_the_cap_gets_a_prefix_on_every_heading`).
- **Fidelity check.** For the 11: the topic body (from `HEAD` before the stub commit) is in one entry whole, or, for the split topic, every non-heading line is in some entry (0 missing). A check run after the stub commit compares the stub: do it before the stub is committed.
- **`box check` notes** a path outside the repository that the old topic cited (a gone scratchpad); the text moved as it was.

**Group 1 done 2026-12-14** (`441ff811a` stubs, `5a6ea7f22` verb and anchors): the other 31 `research/` topics (187 KB; 9 over the cap, 10 with a sidecar), all stubs; none deleted, because each has a read or a citer. `research/` now holds 32 stubs and one live state topic (`python-script-runner-state-20261117`).

What it showed:
- **Eight topics were refused at first,** all over the cap: a child key is the title cut at about 58 characters, so a long prefix `<whole title>: <heading>` gave each child the key of the index entry. The prefix is now the short title (up to the first ` — `, `:` or ` (`, at most 30 characters).
- **One section was over the cap on its own** (8,252 B, in `session-bridge-git-hooks-generalization-20261117`). The verb now cuts such a section at blank lines, or at line boundaries in a long list, into parts `(1 of N)`; a code fence is never cut. Five tests cover it (31 in all).
- **An anchor must be UTF-8 text and the file must exist.** `rtk-evaluation` had a PDF anchor: left out, the `.rs` anchor kept. `session-bridge-git-hooks…` had an issue file that moved to `docs/issues/archive/`: anchored there.
- **The batch script lost its last line** (the list had no final newline). The count `== ` lines against the list length caught it; count before you trust a loop.
- **Fidelity:** before the stubs were written, every non-heading line of each of the 31 topics was found in the entries (0 missing), and each stub's key was checked to exist.
- **`box check`** lists four entries that cite a path outside the repository (scratchpads, `/tmp`); the text moved as it was.

**Group 2 done 2026-12-14** (`10ea9932d` stubs; entries committed by `add`): the four `*-state` topics (92 KB) are `stream` entries in `runtime/work-streams`, all `open`, and their topics are stubs.

What it showed:
- **The destination was already there.** `runtime/work-streams` has `exit_when: no memory topic named *-state is left`, and `box-pattern-for-trackers` (24 KB) is the precedent. The plan's "each needs a live stream box" was answered by one shared collection; `knowledge/reference` would have cut a state at 8 KB. The collection has no `entry_cap`, so each topic is one entry, with no split.
- **Anchors cannot follow.** `add --anchor` is refused for kind `stream` (only `decision` is anchored here). The entries carry a section `## Code it rests on` with the paths as text. `artifact-identity-state` lists 24 paths, `albert-feedback-state` 6; the other two had no sidecar.
- **Fidelity:** every non-heading line of the four topics is in its entry (0 missing).
- **Entry keys read `2026-12-13-…`** although the day is 2026-12-14 (the key date is UTC).
- **`exit_when` does not hold yet:** the four stubs still carry `*-state` names. They go when the operator says to delete them.
- **Whether a stream is still alive is not decided.** All four are `open`; the operator may set `done` per entry.

**Triage before the reference group, 2026-12-14** (the operator: many topics are old and outdated; look first, and archive many of those already moved). Method: dates and cited paths are a weak signal (nearly every cited path still exists); the content is the signal, so each topic was read and the bugs it names were looked up on disk.

- **Archived at the operator's word (`2b14fa415`):** `fable-tuning` (a self-declared closed record), `kotlin-lsp-rogue-investigation` (bug `fixed`), `language-patterns` (generic advice, 0 reads), `bug-triage-2026-10-27` and `bug-triage-2026-11-09` (snapshots; of 18 slugs in the second: 8 wontfix, 1 fixed, 5 without a file, 4 still open in their own files). Each is an entry in `knowledge/reference` closed `dropped` (text stays, off the lists, found with `--all`) and a stub in its topic.
- **Judged and done (2026-12-14), 13 topics read one by one:**
  - Archived (entry closed `dropped`, stub left): `tracker-lifecycle-parked-items` (its unfiled defects went to `runtime/residuals`), `codex-hook-content-trust-20261107`, `headroom-trial-and-langfuse` (its "Shakeout - LIVE" section was false: checked `.env`, `systemctl`, `ss`), `reconnaissance` (two of its rules kept as one entry).
  - Kept as `in-force` entries: `catalog-sql-hazards`, `cargo-test-lib-skips-integration`, `bug-wave-lessons-20261126`, `rust-analyzer-watcher-symlink-fanout`, `wine-windows-test-suite`.
  - Split by section: `claude-code-mcp-env` (lifecycle and env override kept, with a dated correction; three sections archived; two open questions filed in `runtime/residuals`).
  - **The last three, read and split by section (2026-12-14):**
    - `test-design-discipline` (`75e945d46`): two sections kept ("EXECUTED is not TESTED", "indeterminate is a third verdict"; 0% text overlap with `docs/conventions/testing-discipline.md`), five archived. The import verb now puts the part marker first (`## (1 of N) Heading`), because keys are cut at 58 characters.
    - `eval-design` (`29bb7541d`): 70 KB in 44 sections. Sections 37 to 44 (the seven classes of the rule-tell review catches, quoted by name by 34 entries of `quality/review-catches`) stay as 8 entries; rules 1 to 36 (August 2026, 0 or 1 historical quotes each) are packed in 9 archived entries. The verb `import` refused it (45 parts: 9.9 KB index over the 8 KB cap), so the entries were made by a script with the same fidelity check (0 lines missing).
    - `friction-measurement` (`8711bc7da`): a live register (a design document cites it). Kept: Instrument health (anchors set), Signal availability, Detector validation, and the index (its "two instruments still wrong" was corrected). Archived: the TU-7 story (its text is in `T-25` of `codescout/tool-usage-patterns`), the before/after section (the probe now has Compare mode), and the pointer list (all six bugs fixed).
- **A zero-read count is a sign, not a verdict.** `cargo-test-lib-skips-integration` had 0 reads, yet its rule is real and written nowhere else; the text decided. Likewise a true fact can be unused: ask whether anyone needs it, not only whether it holds.
- **The 47 entries already moved** get the same triage (title, date, whether the work it records is closed), then `close dropped`.

What it showed:
- **A stub in the topic root is an instruction surface.** `prompts::tests::instruction_surfaces_share_no_unlisted_passage` reads the top-level memories (not `research/`) and refuses a passage of eight words that two share. The three `*-state` stubs of group 2 broke the shared gate, and so did a stale `SHARED` entry that existed for one of them (fixed in `2153aabc7`). Every root stub now carries wording of its own; run `cargo test --lib -- prompts::tests` after writing root stubs.
- **A reason written into a closing entry is a claim.** One reason said the bugs of `bug-triage-2026-10-27` were now in `quality/bugs`; the check had mapped only 1 slug and found no file. It was corrected to "not verified" before commit.
- **`language-patterns.md` had an uncommitted edit by a peer** (1.2 KB committed, 2.1 KB in the tree). The import read the working tree, so the peer's text is in the entry (0 lines missing), but the topic is now a stub. Tell the peer.
- **A closed entry over the cap** (`bug-triage-2026-10-27`, 8,250 B with its reason) is accepted; `edit` allows it when the edit shrinks it.

**Triage of the moved entries, 2026-12-14 (done).** The operator asked to look at the moved entries and archive the outdated ones. `knowledge/reference` went from about 145 live entries to 74 (188 in all; the closed ones stay on disk and are found with `--all`). Each closing carries a written reason, and a reason is a claim: three were corrected before commit (a count of 41 citers that was 34, a residual key, and a topic count).

What decided each entry, in order of weight: (1) a result that the code now carries (a comment in `scripts/gate.sh`, a `filter.rs` prompt, a pinned toolchain) makes the note history; (2) a measurement of a third-party product ages with its version; (3) an experiment with a before and no after is a debt, so it stays (`promoting-the-background-job-*`); (4) an index with live parts stays, or its parts become orphans.

What the triage found that was not an archive: the `structural_edit` row of `which-cs-hint-classes-…` is stale (`edit_file` applies a structural edit now; correction written, entry still `SUSPECT` until a peer commits `src/tools/edit_file/mod.rs`); four open items went to `runtime/residuals` (the four classifiers of `box` calls, the guide-ledger GC cost, the session-bridge hook questions, MCP v2). The verb `import` cannot make an index of more than about 35 parts (cap 8 KB); `eval-design` was built by a script.

**`zz-probe-shared` deleted** (`2103c4bdc`): no code or probe used it.

**The 53 stubs deleted, 2026-12-14**, on the operator's word ("da", after the plan said that `memory list` would fall from about 60 topics to 7). Three commits: `39daa4a8c` (32 `research/` topics; the directory is gone), `3e0ac4b69` (2 of `infra/`, 19 of the root) and `2103c4bdc` (`zz-probe-shared`, the one fixture that no code used). `memory list` names 7 topics now: `architecture`, `conventions`, `development-commands`, `domain-glossary`, `gotchas`, `onboarding`, `project-overview`. The `.history/` backups are untracked and stayed.

What the delete left behind: 33 of the 53 names are quoted as a memory name in about 100 places outside the boxes. Most are archived issues and plans, which describe history and are not edited. Six were comments in live code, scripts and tests; they now name the box entry (`057158dd2` for `src/server.rs`, `75695d737` for the other five). The gate on that change was green except one test (`companion_surfaces_reference_only_real_tools`) that a peer fixed in `171c66b20` after the gate had started; the test alone passes on the final tree, and the full gate was not run again. Lesson for the next delete: search for the topic names in code and scripts first, and write the box key in a comment, not a memory name.

**Stays group done 2026-12-14, in a form the scout changed** (recon `2026-12-14-repo-memories-p2-the-stays-group-is-not-a-move-that-the-map`; the operator chose variant A). There is no code change in `src/map/`: the topics are product surface for every project, and only three were over the 8 KB cap. Each of the three moved its one big section to a `knowledge/reference` entry, after the section was checked against the tree, and kept a pointer:

| Topic | Moved | Entry | Topic size | Commit |
|-|-|-|-|-|
| `development-commands` | the pre-commit gate | `the-pre-commit-gate-how-gate-sh-runs-and-why-the-order-of` | 11,612 → 4,974 B | `882c5645d` |
| `architecture` | Module Structure | `module-structure-of-src-which-concern-owns-which-subtree` | 12,637 → 6,767 B | `679e57ffb` |
| `conventions` | Environment-Agnostic Tuning; Testing Patterns | `environment-agnostic-tuning-never-ship-a-measured-constant`, `testing-patterns-the-cache-invalidation-sandwich-no-env` | 13,311 → 7,652 B | `c2de3482f` |

The other four stay untouched: `gotchas` is a stub that points to the box `laws`, `onboarding` is a flow file, `domain-glossary` (4.1 KB) and `project-overview` (2.6 KB) are under the cap. The checks found wrong text in each moved section (for example four paths in `architecture` that no longer resolve), and the entries carry the corrected text with the check date. `topic_cap_bytes = 8192` in `.codescout/project.toml` stops regrowth after the next `./scripts/rb.sh` and `/mcp`.

Left in Task 4: nothing. Groups 0 to 2, the `reference` triage, the delete of `zz-probe-shared` (`2103c4bdc`) and the delete of the 53 stubs are recorded above; the stays group was the last.

## Task 5: Stop growth, keep the tool (S5 as far as it is safe)

**Done 2026-12-14 as `afbed0822`, in a form the scout changed.** The recon entry `2026-12-14-repo-memories-p2-task-5-puts-a-rule-of-this-repo-into` records why: the refusal is product code that every project runs, `knowledge/reference` is a box of this repository, three of the seven kept topics are over 8 KB already, and the growth that motivated the task stopped on 2026-11-19. The operator chose an opt-in cap (variant A).

- `[memory] topic_cap_bytes` in `.codescout/project.toml`, off by default (`src/config/project.rs`).
- `guarded_write` and `guarded_section_write` take `cap: Option<usize>` and refuse as `GuardedWriteError::OverCap` a write that leaves the topic over the cap and larger than it was. A topic over the cap may shrink or stay. `force` does not lift it. The tool, the section verbs (`add`, `edit`, `drop`) and the dashboard (409) all reach it.
- The private store and a `project_id` topic have no cap. `write_onboarding_memories` still calls `store.write` and is not capped: its text is small and generated.
- Steps 3 (prompt text) and the 8 KB default of the first plan are dropped: an opt-in cap changes no prompt. This repository does not set the key yet: `.codescout/project.toml` is ignored by git, so the setting would be local to one machine.

## Not in this plan

- Removing `memory(topic=…)`, `SemanticMemoryStore` and the sidecars. They stay while private topics, member topics and other repositories (the external consumer) use them. This is a P2b that waits for the local box (horizon) and a notice to those repositories.
- The hook line (ruling B) and the five plugin profiles.
- P3 to P5.

## Open questions for the operator

1. One collection `reference` and one `research`, or one for both? (Task 1.)
2. Rule-like topics: `laws` or `reference`? (Task 4, group 3.)
3. A stub or a deletion for a topic with reads? The plan stubs when the inventory shows a read in 30 days.
4. Box v2 (accepted 2026-12-08) will name a core type set; its types are not built. This plan uses collection readmes, which work today. If the type set ships first, the readmes become one-line type names; no entry changes.

## Self-review

- Spec coverage: S3 (state topics, research) is Task 4 groups 1–2; S5 as far as it is safe is Task 5; the move of the six map names is the last group.
- Confidence: medium for Tasks 1–3 (the verbs exist); low for the order of groups 3–5 and for the claim that no other repository depends on a topic (only the external consumer was looked at).
- Not verified: how a new collection is created; whether `promote` and `add` accept `--anchor` for a path in a moved topic's sidecar; whether each `*-state` topic has a live stream box.

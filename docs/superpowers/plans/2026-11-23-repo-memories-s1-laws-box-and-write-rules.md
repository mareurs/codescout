# Repo memories S1 and S1.5 (laws box, entry cap, anchors, duplicate check) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make box entries a usable home for repo memory: a readme can cap the size of an entry and declare which kinds hold anchors, a write states its contract and catches near-duplicates, and the topic `gotchas` becomes a `laws` box of anchored entries.

**Architecture:** Every rule goes into the one implementation that both routes (CLI `codescout box` and MCP `memory(box=…)`) already share: `file_entry` and `rewrite_entry` in `src/memory/intent/boxes.rs`, the readme parser in `src/librarian/lifecycle/schema.rs`, and the anchor writer in `src/librarian/tools/lifecycle_anchors.rs`. The layering cycle between `src/memory/intent/boxes.rs` and `src/cli/boxes/read.rs` is closed first in phase B, because the new rules add reads in that module.

**Tech Stack:** Rust (tokio, serde_json), the librarian catalog and `doc` door, Python 3 (`-I`) for the measurement scripts.

**Spec:** the proposal `docs/trackers/ledgers/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a.md` (steps S1 and S1.5, and its `## Amendments`). Evidence and code facts: `docs/trackers/memory-architecture-session-log.md` (F-1 to F-5). Read both before Task A1.

**Out of scope:** S2 (delivery at the edit), S3 to S5 (moving other topics), and box writes from a linked worktree, which E6 ruling R7 decides and E6a Task 5 implements (`memory-architecture-session-log:F-5`). Run every write task in the main checkout.

## Order relative to E6a and the batched slice

Three lines of work change the same box write path on 2026-11-23. The order below was proposed by session `codescout-07` (notices of 2026-11-23, 12:49 and 13:01 UTC) and is the one with the fewest merge conflicts.

| # | Line | Where | Files it shares with this plan |
|---|---|---|---|
| 1 | **E6a** (derived writes; Task 5 = R7, box writes in a worktree) | branch `feat/e6a-derived-writes-20261123`, plan `docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md` | `src/memory/intent/boxes.rs` (+557 −33), `src/cli/boxes/write.rs` (+610 −21), `src/librarian/tools/lifecycle_anchors.rs` (+535 −14), `src/librarian/tools/find.rs` (+422 −67), `src/tools/memory/intent.rs` (+52 −15), `src/memory/intent/decisions.rs` (+13 −5), `src/cli/boxes/read.rs` (+4 −4) |
| 2 | **This plan, phase B** | `experiments`, after E6a is on it | — |
| 3 | **Batched boxes in a worktree** (session `codescout-07`) | horizon `2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records` | `src/memory/intent/boxes.rs`, `src/tools/memory/intent.rs` (the worktree refusal), plus `run_verb.rs`, `flush.rs`, `pending.rs` and the companion Stop hook |

The line counts are `git diff --numstat $(git merge-base experiments feat/e6a-derived-writes-20261123) feat/e6a-derived-writes-20261123`, measured 2026-11-23. E6a does **not** touch `src/librarian/lifecycle/schema.rs`, `src/librarian/lifecycle/mod.rs`, `src/cli/boxes/open.rs`, `src/cli/boxes/core.rs`, `src/cli/boxes/mod.rs` or `src/librarian/tools/readme_extra_key_tests.rs`.

**Phase A runs now, on `experiments`.** Its tasks touch only files that E6a does not change.

**Phase B starts when E6a is on `experiments`.** Before Task B1:
1. Check: `git merge-base --is-ancestor 5c91e69a2 experiments` exits 0 (or the E6a tip that replaced it).
2. Scout again the symbols each phase-B task names (`symbols(name=…, include_body=true)`): E6a moved them. Known moves on the E6a branch: the three `crate::cli::boxes::read::` calls in `boxes.rs` are at about lines 482, 517 and 958; `write_anchors` gained about 100 lines; the folder filter of `live_entries` is repository-relative (`docs/trackers/ledgers/<key>/`), not absolute.
3. Send one addressed message to session `codescout-07` (`post_notice(to="ef7129b4-315f-48f6-a643-7d5ac9b2c3e3")`, or that session's successor named in `docs/trackers/ledgers/horizon/2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records.md`): phase B starts, with the task list and the files.

**Phase C is not this plan.** The batched slice goes after phase B. When phase B ends, post one notice that names its last commit.

## Global Constraints

- Every text of the repository is in English (CLAUDE.md).
- An expected failure is a `RecoverableError` (here through `refuse(message, hint)` in `boxes.rs`); a bug is `anyhow::bail!`.
- A refusal writes nothing. A refusal names what the box declares and the route that works.
- The cap counts UTF-8 **bytes** of the entry body (frontmatter excluded), not characters.
- A readme without `entry_cap` has no cap. A readme without `anchored_kinds` anchors `decision` only. Existing boxes keep their behaviour.
- No new parameter in the `memory` tool schema: every schema byte counts against `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`, test `tool_surface_under_budget`). So `distinct_from` travels inside `fields` on the MCP route and as a top-level JSON key on the CLI route, and `file_entry` removes it before `doc(create)`.
- The `laws` box is `commit: new-entries`, never `batched`: under R7 an unbatched box can be written from a linked worktree after E6a, and it commits on that worktree's branch.
- Targeted tests: `scripts/with-slot.sh cargo test --lib -- <filter>`. Before the final commit: `./scripts/gate.sh`.
- Commit by pathspec, as `docs/conventions/shared-checkout-commit-sequence.md` step 4 says: `git add <paths>`, `git diff --cached --name-only`, `git commit -m "…" -- <paths>`.

## Surface costs (CLAUDE.md IRON LAW "build for the agent")

| Surface | Costs | Why it is worth it |
|---|---|---|
| readme keys `entry_cap`, `anchored_kinds` | Simplicity: 2 more keys (16 in all) | S1 and S2 cannot work without a cap and without anchors on a law; both are opt-in, so no existing box changes |
| one `write:` line in the open view, `schema.write` in JSON, `contract` in `memory(box, list)` | Token economy: one line | Printed only in a box whose readme sets a key. It saves the call an agent would spend to learn the cap after a refusal |
| `distinct_from` on `add` | Simplicity: one optional input | The only exit from a false refusal. It rides inside `fields` on the MCP route, so the tool schema does not grow |
| the split of an `add` over the cap | Natural for an agent: an `add` can file 1 + n entries | The tool does the split, so the agent needs no second call. The answer says what it filed |
| a refusal of `edit` or `now` that grows past the cap | Few turns: one refused call | The refusal names the route (add a part entry and link it), so the retry is one call |

## Review Focus

1. An entry already over its cap gets a small edit that does not grow it: the edit must pass (a cap blocks growth, not repair). Test in Task B3.
2. A split on `add` whose child title equals a live entry's title, or whose one section alone is over the cap: nothing is written, and the refusal names the section. Tests in Task B3.
3. No embedder: the meaning layer is skipped, the write goes through, and the answer says why the layer was skipped. Test in Task B6.
4. `distinct_from` names a key that is not among the high matches: the write is still refused for the high match it does not name. Test in Task B6.
5. A body of multi-byte text near the cap: the cap counts bytes. Test in Task B3.

---

## Phase A — now, on `experiments`

### Task A1: Readme keys `entry_cap` and `anchored_kinds`, and the write contract — DONE `8eb670617`

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (constants near `:176-189`, `SCHEMA_KEYS` at `:192`, `CollectionSchema` at `:93-117`, `parse_schema` at `:461`, parsers beside `parse_hot_cap` at `:400`)
- Test: `src/librarian/lifecycle/schema.rs` tests; `src/librarian/tools/readme_extra_key_tests.rs`

**Interfaces:**
- Produces: `pub const KEY_ENTRY_CAP: &str = "entry_cap";`, `pub const KEY_ANCHORED_KINDS: &str = "anchored_kinds";`, `SCHEMA_KEYS: [&str; 16]` (the two new keys last), `CollectionSchema.entry_cap: Option<u32>` (bytes), `CollectionSchema.anchored_kinds: Vec<String>` (empty when the key is absent), and on `impl CollectionSchema`:
  - `pub fn holds_anchors(&self, kind: &str) -> bool`: true for `decision` when `anchored_kinds` is empty, else true when the list holds `kind`.
  - `pub fn write_contract(&self) -> Option<String>`: `None` when the readme sets neither key, else one line with only what is set, parts joined by `; `. Example: `write: entry_cap 8192 B; anchors on law, gotcha`. (Changed from the first draft, which printed every kind and its class: the open view already prints `kinds:` and "a new entry starts as …", so repeating them would grow every box's view.)

- [ ] **Step 1: Write the failing tests** in `schema.rs` tests, in the style of `hot_view_keys_parse` (`:583`):
  - `entry_cap_parses_as_bytes`: `{LEDGER}entry_cap: 8192\n` gives `Some(8192)`; no key gives `None`.
  - `a_bad_entry_cap_is_malformed_naming_the_key`: `entry_cap: 0`, `entry_cap: 8KB`, `entry_cap: -1` each give an error whose text contains `entry_cap`.
  - `anchored_kinds_must_be_declared_kinds`: `entry_kinds: [law, gotcha]` with `anchored_kinds: [law, gotcha]` parses; `anchored_kinds: [rule]` is an error naming `rule` and the declared kinds.
  - `holds_anchors_defaults_to_decision`: no key → `holds_anchors("decision")` true, `holds_anchors("law")` false; `anchored_kinds: [law]` → `holds_anchors("law")` true, `holds_anchors("decision")` false.
  - `the_write_contract_is_absent_for_a_box_that_sets_neither_key` and `the_write_contract_names_only_what_the_readme_sets` (the example above, a cap alone, anchors alone).
  - `a_readme_with_the_new_keys_keeps_them` in `readme_extra_key_tests.rs`: `doc(create)` of a collection with `extra: {"entry_cap": 8192, "anchored_kinds": ["law"]}` writes both keys, and `parse_schema` of the written readme returns them (guards the silent drop of an unknown key, design note of 2026-11-15 § Decision 1).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::schema readme_extra_key`. Expected: FAIL (unknown constants and fields).
- [ ] **Step 3: Implement** the constants, the two `SCHEMA_KEYS` entries, the fields, `parse_entry_cap` (through `parse_count`, as `parse_hot_cap`), `parse_anchored_kinds` (a list of strings, each one of `entry_kinds`), `holds_anchors` and `write_contract`. Fix every `CollectionSchema { … }` literal the compiler names (check that none of them is in a file E6a changes; if one is, note it for the phase-B rebase).
- [ ] **Step 4: Run** the same filter. Expected: PASS.
- [ ] **Step 5: Commit** `feat(lifecycle): readme keys entry_cap (bytes) and anchored_kinds, and the write contract of a schema; absent, a box keeps no cap and anchors decisions only`.

### Task A2: The contract line in the open view — DONE `3bbbdc4f3`

Built: one `write:` line right after the `statuses:` line, in the text form and as `schema.write` in the `--json` form; a box that sets neither key prints nothing new.

**Files:**
- Modify: `src/cli/boxes/open.rs:200-215` (after the `kinds:` line)
- Test: `src/cli/boxes/mod.rs` tests (the open-view test near `:1805`)

**Interfaces:**
- Consumes: `CollectionSchema::write_contract` (Task A1).

- [ ] **Step 1: Write the failing tests:** `the_open_view_prints_what_the_readme_limits_on_the_line_after_the_statuses`, `a_box_that_sets_neither_limit_prints_no_write_line_in_text_or_json`, `the_json_open_view_carries_the_write_line_in_its_schema` (as built).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::tests`. Expected: FAIL.
- [ ] **Step 3: Implement** one `writeln!` of `schema.write_contract()`.
- [ ] **Step 4: Run** the same filter. Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): the open view prints the write contract: kinds, their class, which hold anchors, and the entry cap`.

### Task A3: Calibrate the duplicate thresholds — ON HOLD (`memory-architecture-session-log:F-6`)

**On hold:** Step 1 below asks the semantic index, and the index lacks every entry filed since its last refresh (F-6), so the likeliest duplicates are invisible to it. The operator decides first whether layer 3 of Task B6 becomes a check by words over the folder (the change F-6 proposes). If it does, this task changes: collect the pairs by reading the folders and compare the normalised title tokens (no index, no embedder), and the two numbers become a token-overlap threshold and a related threshold, not distances.

**Files:**
- Create: `docs/trackers/ledgers/debug/<key>.md` (recipe, through `codescout box debug add`)
- Create (scratch, not committed): the pair list for the operator

**Interfaces:**
- Produces: two numbers, `DUPLICATE_MAX_DISTANCE` and `RELATED_MAX_DISTANCE`, the `distance` values of `doc(find, semantic=…)` (`src/librarian/tools/find.rs:1142` on `experiments`, `:1402` on the E6a branch; lower is nearer), recorded in the recipe and in the session log.

- [ ] **Step 1: Collect pairs.** A Python script calls `codescout box <key> find --meaning "<title>" --json` for every live entry of every box (340 on 2026-11-23) and keeps, per entry, the nearest other entry and its `distance`. Output: a TSV `distance, key_a, title_a, key_b, title_b`, sorted by distance.
- [ ] **Step 2: Sample.** Take the 30 nearest pairs and 10 pairs around the median. **The operator labels each pair `same` or `distinct`.** Stop here and ask; do not label.
- [ ] **Step 3: Fix the thresholds** from the labels: `DUPLICATE_MAX_DISTANCE` = the largest distance below which every labelled pair is `same`, minus 0.01; if a `distinct` pair lies below every `same` pair, the meaning layer is not reliable enough to refuse, so set it to 0.0 (no refusal) and keep only the related list. `RELATED_MAX_DISTANCE` = the median distance of the sample.
- [ ] **Step 4: Record** the recipe (question, run, blind spot: "titles only; a body that repeats another body under a new title is not seen"; and: "E6a changes `find.rs` (+422 −67); run Step 1 again after E6a lands and compare the 40 sampled distances before Task B6 uses the numbers") and one session-log entry with the two numbers and the labels. Commit by pathspec.

---

## Phase B — after E6a is on `experiments` (see the order section first)

### Task B1: Close the cycle between the box domain module and the CLI — DONE `b6a756136`

**Files:**
- Create: `src/librarian/lifecycle/listing.rs`
- Modify: `src/librarian/lifecycle/mod.rs` (add `pub mod listing;`)
- Modify: `src/cli/boxes/read.rs` (remove `Row`, `rows`, `unparsed_only`, `unread_json`; import them from `listing`)
- Modify: `src/memory/intent/boxes.rs` (the three `crate::cli::boxes::read::…` calls)
- Test: `src/librarian/lifecycle/listing.rs` (moved tests)

**Interfaces:**
- Produces: `pub struct Row<'a> { pub node: &'a <entry node type>, pub live: bool }` (the fields of today's `read::Row`), `pub fn rows(loaded: &LoadedCollection) -> Vec<Row<'_>>`, `pub fn unparsed_only(loaded: &LoadedCollection) -> Vec<&String>`, `pub fn unread_json(unread: &[Unread]) -> Vec<serde_json::Value>`. Bodies move unchanged.

- [ ] **Step 1: Write the failing guard test** `memory_intent_imports_nothing_from_the_cli` in `src/memory/intent/boxes.rs` tests: read every `*.rs` under `src/memory/` (walk with `walkdir`, already a dependency) and assert no file contains `crate::cli::`. The assertion message names the file and says "move the shared piece into `librarian::lifecycle`".
- [ ] **Step 2: Run it:** `scripts/with-slot.sh cargo test --lib -- memory_intent_imports_nothing_from_the_cli`. Expected: FAIL naming `src/memory/intent/boxes.rs`.
- [ ] **Step 3: Move** the four items and the test `rows_run_newest_created_first_and_key_breaks_a_tie` into `listing.rs`; point the three call sites and `read.rs` at it.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib -- listing:: boxes:: memory::intent`. Expected: PASS, the guard included.
- [ ] **Step 5: Close the residual.** First file points 2 and 3 of the residual (`linked_worktree` re-derives `CurrentProject`; `DocDoor.root()` differs between routes; check first whether E6a's `box_root` change closed point 3) as one new residual with `codescout box residuals add --kind residual`. Then `codescout box residuals close box-domain-module-memory-intent done --text reason -` with one paragraph: point 1 is fixed by this commit; the rest moved to the new residual (name its key). Commit the code and the residual files: `refactor(box): rows and the liveness rule move to librarian::lifecycle::listing, so memory::intent no longer imports the CLI`.

### Task B2: Anchors on every kind a box declares in `anchored_kinds` — DONE `642463daf`

**Files:**
- Modify: `src/librarian/tools/lifecycle_anchors.rs` (`write_anchors`, as E6a left it: replace the `meta.entry_kind != DECISION` gate with the schema's `holds_anchors`; load the schema of the entry's collection with the loader `places_as_entry` already uses)
- Modify: `src/memory/intent/decisions.rs` (`file_decision`: the same gate, from `open_box`'s schema; the refusal names the kinds the box anchors)
- Modify: `src/cli/boxes/core.rs:34` (card text: "for a kind the box anchors (`anchored_kinds`, else decision)")
- Test: `src/librarian/tools/lifecycle_anchors.rs` tests, `src/cli/boxes/write.rs` tests

**Interfaces:**
- Consumes: `CollectionSchema::holds_anchors` (Task A1).
- Produces: `file_decision` keeps its signature; its refusal text becomes "`--anchor` is only for a kind this box anchors (<list>), and this entry is of kind `<kind>`".

- [ ] **Step 1: Write the failing tests:**
  - `write_anchors_sets_the_list_on_a_kind_the_box_anchors`: a box with `entry_kinds: [law]`, `anchored_kinds: [law]`; `write_anchors` on a `law` entry returns `{"anchors": 1}` and the file holds the anchor.
  - Keep `write_anchors_sets_the_list_on_a_decision_and_refuses_another_kind` passing: unchanged behaviour for a box without the key.
  - Update `add_with_an_anchor_is_refused_for_a_kind_other_than_decision_and_writes_nothing` (`src/cli/boxes/write.rs`): the stdout now starts with "NOT DONE — `--anchor` is only for a kind this box anchors (decision)".
  - `add_with_an_anchor_on_an_anchored_law_files_and_anchors_it` (`write.rs` tests, the `FakeDoor` fixture): one `set_anchors` call with the rendered anchor.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle_anchors cli::boxes::write`. Expected: the new tests FAIL, the updated one FAILS on its text.
- [ ] **Step 3: Implement** the two gates and the card text.
- [ ] **Step 4: Run** the same filter. Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): an entry of any kind the readme lists in anchored_kinds takes anchors; decision stays the default`.

### Task B3: The entry cap: split on add, refuse growth on edit and now, report bytes — DONE `638af9741`

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`file_entry`, `rewrite_entry`, `written`, `BoxInfo`)
- Test: `src/memory/intent/boxes.rs` tests (the `fixture()`, `make_box`, `add` helpers)

**Interfaces:**
- Consumes: `CollectionSchema.entry_cap` (Task A1), read where `open_box` builds `BoxInfo`.
- Produces: `BoxInfo.entry_cap: Option<u32>`; `fn split_by_sections(body: &str) -> Option<(String, Vec<(String, String)>)>` (the text before the first `## ` heading, then `(heading text, section body)` for each `## ` section; `None` when the body has fewer than two `## ` headings); every write answer (`file_entry`'s and `written`'s) gains `"bytes": <body bytes>` and, when the box has a cap, `"entry_cap": <cap>`; a split `add` answers `{"index": <doc(create) answer of the index entry>, "children": [<answers>], "split": "<n> sections over the cap of <cap> B became child entries"}`.

The split on `add` (only when `body.len() > cap`):
1. `split_by_sections` gives `None` → refuse: message "the body is <n> B and box `<key>` caps an entry at <cap> B", hint "split it: file each part with add and link them from one index entry, or add `## ` headings so add splits it".
2. Any section over the cap, or any section heading whose normalised title equals a live entry's title or another section's → refuse before any write, naming the section.
3. Else create each child (title = heading text, body = section body, same kind, status and fields as the request), then the index entry: the original title, body = the intro text, then `## Parts`, then one line `- [[<child key>]] <child title>` per child, in order. Each child gets a `**Part of:** [[<index key>]]` line through one `rewrite_entry` after the index exists.
4. A failure after the first write names every key written so far.

The cap on `edit` and `now`: in `rewrite_entry`, when `status` is `None` (so not `close`) and the box has a cap, refuse when `new_body.len() > cap && new_body.len() > body.len()`. Hint: "move a section to a new entry with add, and link it from this one".

- [ ] **Step 1: Write the failing tests:**
  - `an_add_over_the_cap_with_sections_files_an_index_and_one_child_per_section`: cap 200, body of intro + 3 sections of 120 B → 4 files; the index body holds `## Parts` and 3 `[[…]]` lines in order; each child holds `**Part of:** [[<index key>]]`.
  - `an_add_over_the_cap_without_sections_is_refused_and_writes_nothing`.
  - `a_split_with_one_section_over_the_cap_is_refused_naming_it_and_writes_nothing`.
  - `a_split_whose_section_title_a_live_entry_has_is_refused_and_writes_nothing`.
  - `an_edit_that_grows_an_entry_past_the_cap_is_refused`, `an_edit_of_an_entry_over_the_cap_that_does_not_grow_it_passes` (Review Focus 1), `close_of_an_entry_over_the_cap_passes`.
  - `the_cap_counts_bytes_not_chars`: cap 10, body `"ééééé\n"` (11 B, 6 chars) is over the cap.
  - `a_write_answer_names_its_bytes_and_the_cap`: `add` under the cap answers `bytes` equal to the body length and `entry_cap` 200; a box without the key answers `bytes` and no `entry_cap`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- memory::intent::boxes`. Expected: the new tests FAIL.
- [ ] **Step 3: Implement** `BoxInfo.entry_cap`, `split_by_sections`, the split branch in `file_entry`, the growth check in `rewrite_entry`, and the two answer fields.
- [ ] **Step 4: Run** the same filter, then `scripts/with-slot.sh cargo test --lib -- cli::boxes`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): entry_cap splits an add by its sections into an index and child entries, refuses an edit or now that grows past it, and every write answer names its bytes`.

### Task B4: The contract in `memory(box=…, action="list")` — DONE `7d1181fd1`

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`listing`; carry the schema's contract into `BoxInfo` when `open_box` builds it)
- Test: `src/memory/intent/boxes.rs` tests

**Interfaces:**
- Consumes: `CollectionSchema::write_contract` (Task A1).
- Produces: `listing` gains `"contract": "<write_contract()>"`, only when it is `Some`, as the CLI open view does.

- [ ] **Step 1: Write the failing test** `box_list_carries_the_write_contract`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- memory::intent::boxes::tests::box_list`. Expected: FAIL.
- [ ] **Step 3: Implement** the field.
- [ ] **Step 4: Run** the same filter. Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): memory(box=…, list) carries the write contract`.

### Task B5: S1 — the `laws` box and the split of `gotchas` — DONE `62b4853f9`, `46fb958d3`

**Files:**
- Create: `docs/trackers/ledgers/laws/readme.md` (through `doc(create)`, collection mode)
- Create: 19 entries under `docs/trackers/ledgers/laws/` (one per `##` section of `.codescout/memories/gotchas.md`)
- Modify: `.codescout/memories/gotchas.md` (becomes a stub)
- Create: `docs/trackers/ledgers/debug/<key>.md` (the measurement recipe, through `codescout box debug add`)

**Interfaces:**
- Consumes: Tasks A1, B2, B3.
- Produces: the box `laws`; its entry keys are what S2 delivers.

- [ ] **Step 1: Make the box.** `codescout call doc '{"action":"create","kind":"collection","collection":"laws","rel_path":"docs/trackers/ledgers/laws/readme.md","title":"Laws","extra":{"entry_kinds":["law","gotcha"],"statuses":{"new":"open","in-force":"deferred","superseded":"terminal","dropped":"terminal"},"initial_status":"new","key_style":"name","commit":"new-entries","hot_cap":12,"entry_cap":8192,"anchored_kinds":["law","gotcha"],"owner":"every session"}}' --text body -` with a readme body that says: what the box takes (repo-wide rules and traps that apply whatever the work stream); a new entry is `new` (hot) until someone confirms it `in-force` with a `revisit_by` date, about 90 days out; anchor each entry at the files it is about; an entry over 8192 B is split; an entry written in a linked worktree commits on that worktree's branch and is in force elsewhere after the merge (R7). If `doc(create)` refuses a key, fix the JSON from its message; do not hand-write the readme. Check: `codescout box laws` prints the contract line of Task A2.
- [ ] **Step 2: File one entry per section.** For each of the 19 `##` sections of `gotchas.md` (`grep '^## ' .codescout/memories/gotchas.md`): `codescout box laws add --kind gotcha --status in-force --title "<heading>" --anchor <path>… --text body - '{"fields":{"revisit_by":"2027-02-21"}}'`, with each anchor a path the section names that `.codescout/memories/gotchas.anchors.toml` also lists (26 paths). A section with no such path gets no anchor. Keep the section text as it is; fix only a path that no longer exists (`git ls-files <path>`).
- [ ] **Step 3: Stub the topic.** Replace `.codescout/memories/gotchas.md` with `memory(action="write", topic="gotchas", force=true)`: a title, one paragraph "The gotchas moved to the box `laws` on <date>: `codescout box laws` lists them, `codescout box laws show <key>` reads one, `memory(action="read", box="laws", query=…)` searches them.", and the list of the 19 keys. Repoint nothing yet (S3 does that).
- [ ] **Step 4: Measure the pass rule of S1.** Write a recipe in the `debug` box (`codescout box debug add --kind recipe`, fields `question`, `run`, `blind_spot`) with a Python script that reuses the anchor join of `memory-architecture-session-log:F-3` and, for each anchor path of the 44 missed `(pair, gotchas)` combinations, counts the `laws` entries whose `anchors` hold that path (parse the frontmatter list; an anchor renders as `path[#symbol] sha256:…`). Pass: no path maps to more than 3 entries.
- [ ] **Step 5: Record** the result as an entry of `memory-architecture-session-log` (`codescout call doc '{"action":"append_entry","id":"b16df8e5e53a7a60","id_prefix":"F" or "W",…}'`, the shape of F-3), and a dated paragraph under `## Amendments` of the proposal: "S1 ran on <date>: <result>". Commit the box, the stub, the recipe and the log by pathspec.

### Task B6: The duplicate check by anchor and by meaning, with `distinct_from` — DONE `71c08608e` (the words layer only; see the ADR amendment of 2026-11-23)

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`NewBoxEntry`, `file_entry`, `Entry`, `live_entries`, two constants)
- Modify: `src/memory/intent/decisions.rs` and `src/cli/boxes/write.rs` (every `NewBoxEntry { … }` literal the compiler names; the CLI reads a top-level `distinct_from` array from the JSON argument)
- Modify: `src/tools/memory/intent.rs` (`box_add` route: move `fields.distinct_from` into `NewBoxEntry.distinct_from` and out of `fields`)
- Test: `src/memory/intent/boxes.rs` tests, `src/cli/boxes/write.rs` tests

**Interfaces:**
- Consumes: Task A3's numbers (re-checked after E6a, Task A3 Step 4); `Entry` anchors from the entry frontmatter (the list Task B2 writes).
- Produces: `NewBoxEntry.distinct_from: &'a [String]` and `NewBoxEntry.anchors: &'a [String]` (paths only, used for the check); `Entry.distance: Option<f64>` (filled from `item["distance"]` in `live_entries`); `const DUPLICATE_MAX_DISTANCE: f64` and `const RELATED_MAX_DISTANCE: f64`; a refusal type `NearDuplicate { matches: Vec<(String /*key*/, String /*title*/, &'static str /*"anchor" | "meaning"*/)> }`, worded by each route as `LiveDuplicate` is; on success, the answer gains `"related": [{"key", "title", "why"}]` when any related match exists, and `"meaning_check": "skipped: <reason>"` when the semantic call failed.

The check, in `file_entry`, after the exact-title check and before `doc(create)`:
1. **Anchor:** live entries whose anchor paths share a path with `entry.anchors` → `why: "anchor"`.
2. **Meaning:** `live_entries(door, &bx, Some((entry.title, 3)))`; an entry with `distance <= DUPLICATE_MAX_DISTANCE` is a high match (`why: "meaning"`), one with `distance <= RELATED_MAX_DISTANCE` is related. An error of the semantic call skips this layer and sets `meaning_check`.
3. Anchor matches and high meaning matches whose key is not in `distinct_from` → refuse with `NearDuplicate`; hint: "`edit <key>` to add to it, or send the add again with distinct_from: [<keys>]". Otherwise write and list the rest as `related`.

- [ ] **Step 1: Write the failing tests** (the `fixture()` with `embed_all`):
  - `an_add_whose_title_is_near_a_live_entry_is_refused_naming_it`.
  - `an_add_that_names_the_near_entry_in_distinct_from_is_filed_and_lists_it_as_related`.
  - `distinct_from_that_misses_a_high_match_still_refuses_for_it` (Review Focus 4).
  - `an_add_anchored_at_a_path_a_live_entry_anchors_is_refused_naming_the_path` (no embedder needed).
  - `without_an_embedder_the_meaning_layer_is_skipped_and_the_add_is_filed` (Review Focus 3): the answer has `meaning_check` starting with `skipped:`.
  - `memory_box_add_takes_distinct_from_inside_fields_and_writes_no_such_frontmatter_key` (through `crate::tools::memory::Memory.call`).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- memory::intent cli::boxes::write`. Expected: FAIL.
- [ ] **Step 3: Implement** the fields, the distance, the two constants from Task A3, the check and the two route changes.
- [ ] **Step 4: Run** the same filter. Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): add refuses a near-duplicate by anchor or by meaning, names it, and takes distinct_from; related entries come back with the answer`.

### Task B7: Gate, record and hand over to phase C — DONE `2fc35a965`

- [ ] **Step 1:** `./scripts/gate.sh` with `run_in_background=true`; wait for the wake. Expected: green. A red that is not this plan's goes to `codescout box bugs` (search first).
- [ ] **Step 2:** Add a dated paragraph under `## Amendments` of the proposal: what S1 and S1.5 built and the commits (SHA and patch-id). Do **not** run `reaffirm`: the entry is a proposal, and it stays `proposed` until S2 decides it.
- [ ] **Step 3:** Post one notice to the session that owns the batched slice (see the order section): phase B is done, with its last commit, so phase C can rebase onto it.

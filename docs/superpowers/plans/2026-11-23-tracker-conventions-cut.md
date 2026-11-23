---
id: d23a3bceca1e57e2
kind: plan
status: draft
title: 'tracker-conventions cut: one small undeclared guide, every surface that cites a deleted section repointed (implementation plan)'
---

# tracker-conventions cut: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `get_guide("tracker-conventions")` becomes one guide of at most 1,024 bytes with no `serves:` sections, and no surface cites a section that no longer exists.

**Architecture:** A topic with no `serves:` declaration is delivered whole, once per session, by `whole_topic_blocks` (`src/tools/core/guide_emit.rs:196`); routing (`librarian_content_topic`, `src/librarian/adapter.rs:725`) does not change. The per-shape section machinery for this topic (waivers, byte ceilings, section tests) is deleted with the sections. Every runtime string and prompt surface that names a deleted section states its rule inline or points at the box.

**Tech Stack:** Rust (`src/prompts`, `src/librarian`, `src/server.rs` tests), Python (`scripts/probe_guide_section_use.py` and its tests), markdown guides.

**Spec:** `docs/superpowers/specs/2026-11-23-one-tracker-model-design.md`. The `CLAUDE.md` IRON LAW governs every choice left open here.

## Global Constraints

- Guide gates in `src/prompts/mod.rs` stay green, including `no_guide_names_a_path_or_field_only_this_repo_has` and `tracker_conventions_names_no_repo_specific_artifact_kind`.
- Agent-facing prompt text states the current situation only: no "was removed", "formerly", "legacy" (`CLAUDE.md` § Prompt Surface Consistency).
- `CLAUDE.md` stays within `CLAUDE_MD_BYTE_BUDGET` (7,600).
- Operator defaults, 2026-11-23: the citation grammar and the `**Valid:**` / `**Rests on:**` lines stay in the guide; closed ledger entries stay in place; box writes from worktrees wait for E6a.
- The `PREFIX-N` sections are deleted now, while 52 flat ledgers still use `append_entry`. Accepted cost: those appends lose their guide text. The tool allocates the id and writes the heading itself, and every `doctor` remedy states its rule inline after Task 2.
- Work in a worktree made with `superpowers:using-git-worktrees` from `experiments`. Run targeted tests per commit there and `./scripts/gate.sh` once before integration (`CLAUDE.md` § Development Commands).

## Review Focus

1. The first `doc.create` or `doc.get` on a box entry (`docs/trackers/ledgers/<key>/<entry>.md`) now ships the whole small guide and not `librarian` § Artifact Model; the librarian section must still arrive on the next such call. Test in Task 1.
2. A `doc.move` of a flat tracker: the pre-call hold still serves `librarian` § Archiving / Moving Trackers, and the executed move ships at most the small guide. Test in Task 1.
3. A `doctor` finding `entry_defined_twice` or `cited_prefix_with_no_definer` on a flat ledger: its text must be usable with no guide. Test in Task 2.
4. The grammar lines must parse in the resolver on `experiments` as it is. Verification step in Task 1.
5. A session that already received the old guide's sections: ledger keys like `tracker-conventions#Entry ids` must not stop the new whole-topic delivery. Test in Task 1.

---

### Task 1: The guide becomes one small undeclared topic

**Files:**
- Modify: `src/prompts/guides/tracker-conventions.md` (whole file)
- Modify: `src/prompts/guide_index.rs` (tests at about 1058–1480; constants 289–304)
- Modify: `src/prompts/mod.rs` (`SECTION_WAIVERS` rows 672–712; constants 725–881; tests about 2577–2589)
- Modify: `src/server.rs` tests (about 8585–9172, 14139–14175, 17842–19270)
- Modify: `src/librarian/tools/mv.rs` test at about 2695–2790
- Modify: `src/tools/guide.rs:73` (topic description)

**Interfaces:**
- Produces: `tracker-conventions` is a non-declaring topic: `GUIDE_INDEX.declares("tracker-conventions") == false`. Later tasks rely only on this and on the headings below.

- [ ] **Step 1: Verify the grammar forms.** In the `link_scan` resolver tests (`src/librarian/tools/link_scan/resolve.rs`) find a passing test for each of `[[key]]`, `[[key:TOKEN]]`, `[[repo/key]]`, `[[repo/key:TOKEN]]`. Drop from the guide text below any form with no such test, and note it in the commit message.

- [ ] **Step 2: Write the failing test** in `src/prompts/guide_index.rs`, replacing `tracker_conventions_ships_sections_to_each_shape_that_routes_to_it`, `tracker_write_shapes_ship_their_sections_and_only_theirs` and `no_tracker_conventions_section_is_reachable_without_a_result`:

```rust
#[test]
fn tracker_conventions_is_one_small_undeclared_topic() {
    let idx = GuideIndex::try_build().unwrap();
    assert!(!idx.declares("tracker-conventions"));
    let body = crate::prompts::topic_body("tracker-conventions").unwrap();
    assert!(body.len() <= 1024, "{} B", body.len());
    for must in ["codescout box", "[[key:TOKEN]]", "**Valid:**", "**Rests on:**"] {
        assert!(body.contains(must), "missing {must}");
    }
    for gone in ["entry_prefix", "append_entry", "high-water", "<!-- serves:", "<!-- requires:"] {
        assert!(!body.contains(gone), "still names {gone}");
    }
}
```

- [ ] **Step 3: Run it.** `scripts/with-slot.sh cargo test --lib tracker_conventions_is_one_small_undeclared_topic`. Expected: FAIL (`declares` is true).

- [ ] **Step 4: Replace the guide** with this text (exact copy; trim only forms Step 1 dropped):

```markdown
# Tracker Conventions

A tracker is a box: a folder under `docs/trackers/ledgers/`, `streams/` or `temp/` with a `readme.md` and one file per entry. `codescout box` lists the boxes; `codescout box <key>` prints one box's rules, fields and statuses; `codescout box help` prints the verbs.

## Citing

- `[[key]]` cites a document, `[[key:TOKEN]]` an entry token in it; `[[repo/key]]` and `[[repo/key:TOKEN]]` cite across repositories.
- A key is a file stem in lowercase; a `readme.md` takes its folder's name.
- Cite another document's entry in the `[[key:TOKEN]]` form: a bare token can be ambiguous.

## Two entry lines the server reads

- `**Valid:**` says how a claim decays: `invariant`, `dated YYYY-MM-DD` or `conditional — <event>`. Another value is refused; no line means `dated <its last commit>`.
- `**Rests on:**` names the proof: an ADR, a decision or a principle, not a `path:line`.

Both are read at line start only; a line inside a fenced block is not read.
```

- [ ] **Step 5: Delete the section machinery for this topic.** In `guide_index.rs`: the three tests named in Step 2 and `WRITE_CEILING_APPEND_ENTRY`, `WRITE_CEILING_UPDATE_ENTRY`, `WRITE_CEILING_AUGMENT`, `WRITE_CEILING_LINK`. In `mod.rs`: every `SECTION_WAIVERS` row whose topic is `tracker-conventions`, and each reason constant (`TRACKER_SECTION_NEEDS_A_WRITE`, `TRACKER_SECTION_IS_A_DOCTOR_REMEDY`, `TRACKER_SECTION_NEEDS_A_STATUS_UPDATE`, `TRACKER_SECTION_DESCRIBES_A_MOVE_RESPONSE`, `TRACKER_SECTION_INFORMS_BODY_EDITS`, `TRACKER_LIBRARIAN_SHAPES_UNSERVED`, `TRACKER_DOC_SHAPES_UNSERVED`) that no remaining row uses; the `shape_is_waived("tracker-conventions", …)` asserts. Keep `tracker_conventions_names_no_repo_specific_artifact_kind`.

- [ ] **Step 6: Re-pin the end-to-end delivery tests in `src/server.rs`.** Delete the tests that pin a deleted section or a per-section byte count: the `§ Resume` claim on `get` (about 18158), the `append_entry` entry-law delivery and its second call (18212–18266), the first `augment` (18299–18313), the move-section tests (18796–18930), the bug-archive move budget (18984–19095), the `tracker-conventions#Tracker artifacts (docs/trackers/)` ledger-key test (19186–19269). Replace `the_first_call_of_each_routed_shape_ships_a_tracker_conventions_section` with `the_first_tracker_path_call_ships_the_whole_small_guide_once`: real `doc` calls on a fresh server: the first `doc.create` of a box entry carries `<!-- auto-injected get_guide('tracker-conventions')` and the whole body; a second `doc.get` of it carries no `tracker-conventions` text and carries `librarian` § Artifact Model (Review Focus 1). Add to it: a ledger pre-seeded with `tracker-conventions#Entry ids` still delivers the whole topic (Review Focus 5). In the move test that keeps the pre-call hold assertion, assert the executed move ships no more than the whole guide (Review Focus 2). Keep `a_bug_file_is_not_routed_to_tracker_conventions` and the status-update tests; fix only their assertions that name a deleted section. Gate tests at 8585–9172 that iterate declaring topics: `tracker-conventions` leaves their lists.

- [ ] **Step 7: Fix the `mv.rs` surface test** (`the_archive_confirmation_names_staged_ness_and_content_on_every_surface`): drop its `tracker-conventions guide` slice; the `librarian` slice keeps the staging rule.

- [ ] **Step 8: Topic description.** `src/tools/guide.rs:73` becomes `"tracker-conventions": "trackers are boxes; citation grammar; Valid and Rests on"`.

- [ ] **Step 9: Run.** `scripts/with-slot.sh cargo test --lib prompts::` then `scripts/with-slot.sh cargo test --lib server::guide_hint_tests` then `scripts/with-slot.sh cargo test --lib librarian::tools::mv` then `scripts/with-slot.sh cargo test --lib tools::guide`. Expected: PASS.

- [ ] **Step 10: Commit** the files above, one commit.

### Task 2: Every surface that cites a deleted section

**Files:**
- Modify: `src/librarian/tools/doctor.rs` (remedy strings at about 5795, 5882, 5899, 5919, 8317, and their tests)
- Modify: `src/prompts/guides/librarian.md` (lines 420–421, 441; § docs/trackers/ — Backing Store, Not a Docs Folder)
- Modify: `src/prompts/source.md:31` and `tests/fixtures/prompt_surfaces/server_instructions.md:30`
- Modify: `src/prompts/guides/project-activation-bootstrap.md`, `iron-laws-detail.md`, `librarian-runtime.md` (each mention)
- Modify: `CLAUDE.md` § Session Intelligence Trackers; `docs/TAXONOMY.md`
- Modify: Rust doc comments that cite a deleted `tracker-conventions` section

**Interfaces:**
- Consumes: Task 1's guide headings `Citing` and `Two entry lines the server reads`.

- [ ] **Step 1: Write the failing test** in `doctor.rs` tests: `doctor_remedies_cite_no_guide_section`: run the checks that emit the five strings on fixtures that trigger them; assert no message contains `tracker-conventions") §` and each `entry_defined_twice` / `cited_prefix_with_no_definer` / heading message contains `## <ID> — <title>` or its own remedy inline (Review Focus 3). Run it; expected FAIL.

- [ ] **Step 2: Rewrite the five strings** to state the rule inline: the heading shape `## <ID> — <title>` (token, whitespace, dash, whitespace, title); for compaction, "keep the entry's heading when you archive it". Run the doctor tests; expected PASS.

- [ ] **Step 3: Prompt surfaces.** `librarian.md` 420–421 and 441: drop the pointer to `tracker-conventions`; the staging rule there stands alone. § docs/trackers/ — Backing Store: a box is read with `codescout box <key>` and `codescout box show <entry>`; other files there are read through `doc(action="get")`. `source.md:31` and its fixture: `- "tracker-conventions" — trackers are boxes, citation grammar, Valid / Rests on`. Each other guide mention: point at the topic name only, never a deleted section. No `ONBOARDING_VERSION` bump (server-instructions slice).

- [ ] **Step 4: `CLAUDE.md` and `docs/TAXONOMY.md`.** In § Session Intelligence Trackers replace "Conventions (entry ids, archiving, params writes) → `get_guide("tracker-conventions")`" with "Trackers are boxes (`codescout box`); citation grammar → `get_guide("tracker-conventions")`". Same correction in `TAXONOMY.md` wherever it names a deleted section.

- [ ] **Step 5: Comment sweep.** `grep -rn 'tracker-conventions' src --include='*.rs'`: every comment that names a section heading that no longer exists either drops the `§ …` or cites the spec path. Leave comments that name only the topic.

- [ ] **Step 6: Run.** `scripts/with-slot.sh cargo test --lib prompts::` (surface and budget gates), `scripts/with-slot.sh cargo test --lib librarian::tools::doctor`, `scripts/with-slot.sh cargo test --test doc_tool_refs`. Expected: PASS.

- [ ] **Step 7: Commit.**

### Task 3: The section-use probe

**Files:**
- Modify: `scripts/probe_guide_section_use.py` (`SECTION_SIGNATURES["tracker-conventions"]`, line 370; the no-signature list at line 496)
- Modify: `tests/test_probe_mechanism_tools_registry.py:92-141`, `tests/test_probe_section_signatures.py:43-51,120,208-212`

- [ ] **Step 1:** Remove the `tracker-conventions` entry from `SECTION_SIGNATURES` and add it to the no-signature list with the reason "one undeclared topic of under 1 KB, delivered whole".
- [ ] **Step 2:** The tests that use `tracker-conventions` as their example topic with rules switch to `librarian` and one of its signature headings (`Filter Syntax` if it has rules). Assertions keep their meaning.
- [ ] **Step 3: Run.** `python3 scripts/python-tests.py` (light lane). Expected: PASS.
- [ ] **Step 4: Commit.**

### Task 4: Gate and integration

- [ ] **Step 1:** `./scripts/gate.sh` in the worktree, `run_in_background=true`; every lane exits 0.
- [ ] **Step 2:** Fast-forward onto `experiments` per `docs/RELEASE.md`; on the shared checkout follow `docs/conventions/shared-checkout-commit-sequence.md`.
- [ ] **Step 3:** `post_notice` to the sessions of this repository: the guide is one small topic, and the sections it lost are named in the spec.

The `../claude-plugins` handoff (reconnaissance, tracker-hygiene, and the hooks `agent-guide-snapshot.mjs`, `subagent-guidance.mjs` that name this topic) is a separate design document, written after these tasks, and committed there only on the operator's word.
